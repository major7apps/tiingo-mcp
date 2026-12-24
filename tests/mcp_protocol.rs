//! Checks the bytes that the compiled server writes to stdout for both supported protocol eras.

use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

use serde_json::{Value, json};
use wait_timeout::ChildExt;

const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
const SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";
const GUIDE_TEMPLATE: &str = "tiingo://guide/{asset_class}";
const GUIDES: [&str; 10] = [
    "corporate-actions",
    "crypto",
    "crypto-yield",
    "forex",
    "fundamentals",
    "funds",
    "market-data",
    "news",
    "search",
    "stocks",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Era {
    /// The 2025-11-25 protocol, which starts with an `initialize` handshake.
    Legacy,
    /// The 2026-07-28 protocol, where every request carries its own metadata.
    Modern,
}

const ERAS: [Era; 2] = [Era::Legacy, Era::Modern];

fn request_meta() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "protocol-test", "version": "1.0.0"},
        "io.modelcontextprotocol/clientCapabilities": {}
    })
}

/// Send newline-delimited messages to a new server process and return its responses by request ID.
fn exchange(messages: &[Value]) -> BTreeMap<u64, Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_tiingo-mcp"))
        .env_remove("TIINGO_API_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for message in messages {
        writeln!(stdin, "{message}").unwrap();
    }
    stdin.flush().unwrap();

    let stdout = BufReader::new(child.stdout.take().unwrap());
    let (sender, receiver) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in stdout.lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let expected = messages
        .iter()
        .filter(|message| message.get("id").is_some())
        .count();
    let mut responses = BTreeMap::new();
    while responses.len() < expected {
        let line = receiver
            .recv_timeout(RESPONSE_TIMEOUT)
            .expect("the server answers every request");
        let message: Value = serde_json::from_str(&line).expect("stdout carries only JSON-RPC");
        responses.insert(message["id"].as_u64().unwrap(), message);
    }
    drop(stdin);
    if child.wait_timeout(RESPONSE_TIMEOUT).unwrap().is_none() {
        child.kill().unwrap();
        panic!("the server did not exit when stdin closed");
    }
    reader.join().unwrap();
    responses
}

/// Run requests in one session and return the handshake response followed by each response in order.
fn session(era: Era, requests: &[(&str, Value)]) -> Vec<Value> {
    let mut messages = match era {
        Era::Legacy => vec![
            json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "protocol-test", "version": "1.0.0"}
            }}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        ],
        Era::Modern => vec![json!({
            "jsonrpc": "2.0", "id": 0, "method": "server/discover",
            "params": {"_meta": request_meta()}
        })],
    };
    for (index, (method, params)) in requests.iter().enumerate() {
        let mut params = params.clone();
        if era == Era::Modern {
            params["_meta"] = request_meta();
        }
        messages
            .push(json!({"jsonrpc": "2.0", "id": index + 1, "method": method, "params": params}));
    }
    exchange(&messages).into_values().collect()
}

fn call(name: &str, arguments: Value) -> (&'static str, Value) {
    ("tools/call", json!({"name": name, "arguments": arguments}))
}

fn complete_prompt(prompt: &str, argument: &str, value: &str) -> (&'static str, Value) {
    (
        "completion/complete",
        json!({
            "ref": {"type": "ref/prompt", "name": prompt},
            "argument": {"name": argument, "value": value}
        }),
    )
}

fn complete_guide(value: &str) -> (&'static str, Value) {
    (
        "completion/complete",
        json!({
            "ref": {"type": "ref/resource", "uri": GUIDE_TEMPLATE},
            "argument": {"name": "asset_class", "value": value}
        }),
    )
}

fn assert_server_info(info: &Value) {
    assert_eq!(info["name"], "Tiingo MCP Server");
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(info["title"], "Tiingo Market Data");
    assert!(
        info["description"]
            .as_str()
            .is_some_and(|text| text.len() > 20)
    );
    assert_eq!(
        info["websiteUrl"],
        "https://github.com/major7apps/tiingo-mcp"
    );
}

#[test]
fn both_handshakes_advertise_only_implemented_capabilities() {
    for era in ERAS {
        let result = session(era, &[]).remove(0)["result"].take();
        assert_eq!(
            result["capabilities"],
            json!({"completions": {}, "prompts": {}, "resources": {}, "tools": {}}),
            "{era:?}"
        );
        let instructions = result["instructions"].as_str().unwrap();
        assert!(
            instructions.chars().count() < 1_800,
            "clients shorten long instructions; found {} characters",
            instructions.chars().count()
        );
        match era {
            Era::Legacy => {
                assert_eq!(result["protocolVersion"], "2025-11-25");
                assert_server_info(&result["serverInfo"]);
            }
            Era::Modern => {
                assert_eq!(
                    result["supportedVersions"],
                    json!([
                        "2024-11-05",
                        "2025-03-26",
                        "2025-06-18",
                        "2025-11-25",
                        "2026-07-28"
                    ])
                );
                assert_eq!(result["resultType"], "complete");
                assert!(result["ttlMs"].as_u64().unwrap() > 0);
                assert_eq!(result["cacheScope"], "public");
                assert_server_info(&result["_meta"][SERVER_INFO]);
            }
        }
    }
}

#[test]
fn unadvertised_features_are_not_available() {
    let requests = [
        ("logging/setLevel", json!({"level": "info"})),
        (
            "resources/subscribe",
            json!({"uri": "tiingo://capabilities"}),
        ),
    ];
    for era in ERAS {
        for response in &session(era, &requests)[1..] {
            assert_eq!(response["error"]["code"], -32601, "{era:?} {response}");
        }
    }
}

#[test]
fn list_and_read_results_carry_cache_hints_and_identity_in_the_current_protocol() {
    let requests = [
        ("tools/list", json!({})),
        ("prompts/list", json!({})),
        ("resources/list", json!({})),
        ("resources/templates/list", json!({})),
        ("resources/read", json!({"uri": "tiingo://capabilities"})),
        ("resources/read", json!({"uri": "tiingo://guide/stocks"})),
    ];
    for response in &session(Era::Modern, &requests)[1..] {
        let result = &response["result"];
        assert_eq!(result["resultType"], "complete");
        assert!(result["ttlMs"].as_u64().unwrap() > 0, "{result}");
        assert_eq!(result["cacheScope"], "public");
        assert_server_info(&result["_meta"][SERVER_INFO]);
    }
    for response in &session(Era::Legacy, &requests)[1..] {
        let result = response["result"].as_object().unwrap();
        for field in ["resultType", "ttlMs", "cacheScope", "_meta"] {
            assert!(!result.contains_key(field), "2025-11-25 has no {field}");
        }
    }
}

#[test]
fn call_results_carry_identity_without_cache_hints() {
    let requests = [
        (
            "prompts/get",
            json!({"name": "analyze-stock", "arguments": {"ticker": "AAPL"}}),
        ),
        call("get_stock_metadata", json!({"ticker": "AAPL"})),
        call("get_stock_metadata", json!({})),
        complete_guide(""),
    ];
    for response in &session(Era::Modern, &requests)[1..] {
        let result = response["result"].as_object().unwrap();
        assert_eq!(result["resultType"], "complete");
        assert_server_info(&result["_meta"][SERVER_INFO]);
        assert!(!result.contains_key("ttlMs"));
        assert!(!result.contains_key("cacheScope"));
    }
    for response in &session(Era::Legacy, &requests)[1..] {
        let result = response["result"].as_object().unwrap();
        assert!(!result.contains_key("resultType"));
        assert!(!result.contains_key("_meta"));
    }
}

#[test]
fn tools_are_listed_in_a_stable_order() {
    let responses = session(
        Era::Modern,
        &[("tools/list", json!({})), ("tools/list", json!({}))],
    );
    assert_eq!(responses[1]["result"], responses[2]["result"]);
    let names = responses[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert!(names.is_sorted(), "tools are sorted by name: {names:?}");
}

#[test]
fn lists_reject_cursors_that_the_server_never_issued() {
    let requests = [
        ("tools/list", json!({"cursor": "next"})),
        ("prompts/list", json!({"cursor": "next"})),
        ("resources/list", json!({"cursor": "next"})),
        ("resources/templates/list", json!({"cursor": "next"})),
    ];
    for era in ERAS {
        for response in &session(era, &requests)[1..] {
            assert_eq!(response["error"]["code"], -32602, "{era:?} {response}");
        }
    }
}

#[test]
fn missing_resources_return_the_error_code_of_each_protocol() {
    let requests = [
        ("resources/read", json!({"uri": "tiingo://unknown"})),
        ("resources/read", json!({"uri": "tiingo://guide/bonds"})),
    ];
    for (era, code) in [(Era::Legacy, -32002), (Era::Modern, -32602)] {
        let responses = session(era, &requests);
        for (response, (_, params)) in responses[1..].iter().zip(&requests) {
            assert_eq!(response["error"]["code"], code, "{era:?}");
            assert_eq!(response["error"]["data"]["uri"], params["uri"]);
        }
        let message = responses[2]["error"]["message"].as_str().unwrap();
        for guide in GUIDES {
            assert!(
                message.contains(guide),
                "the error lists {guide}: {message}"
            );
        }
    }
}

#[test]
fn invalid_tool_arguments_return_errors_that_a_model_can_correct() {
    let cases = [
        (
            call("get_stock_prices", json!({})),
            &["missing field `ticker`"][..],
        ),
        (
            call(
                "get_stock_prices",
                json!({"ticker": "AAPL", "start_date": "2026-1"}),
            ),
            &["start_date", "YYYY-MM-DD"],
        ),
        (
            call(
                "get_stock_prices",
                json!({"ticker": "AAPL", "from": "2026-01-01"}),
            ),
            &["unknown field `from`", "start_date"],
        ),
        (
            call("get_stock_prices", json!({"ticker": 7})),
            &["ticker must be a string"],
        ),
        (
            call("get_forex_quotes", json!({"tickers": "eurusd,gbpusd"})),
            &["tickers must be an array"],
        ),
        (
            call("get_news", json!({"limit": -1})),
            &["limit must be a whole number"],
        ),
    ];
    let requests = cases.clone().map(|(request, _)| request);
    for era in ERAS {
        for (response, (_, fragments)) in session(era, &requests)[1..].iter().zip(&cases) {
            let result = &response["result"];
            assert_eq!(result["isError"], true, "{era:?} {response}");
            let error = &result["structuredContent"]["error"];
            assert_eq!(error["kind"], "validation");
            let message = error["message"].as_str().unwrap();
            for fragment in *fragments {
                assert!(message.contains(fragment), "{fragment:?} in {message:?}");
            }
            assert!(!message.contains("deserialize"), "{message}");
            let text = result["content"][0]["text"].as_str().unwrap();
            assert_eq!(serde_json::from_str::<Value>(text).unwrap(), *error);
        }
    }
}

#[test]
fn unknown_tools_and_malformed_calls_are_protocol_errors() {
    let requests = [
        call("get_bond_prices", json!({})),
        call("get_stock_prices", json!("AAPL")),
    ];
    for era in ERAS {
        for response in &session(era, &requests)[1..] {
            assert_eq!(response["error"]["code"], -32602, "{era:?} {response}");
        }
    }
}

#[test]
fn output_schemas_describe_success_and_error_results() {
    let responses = session(
        Era::Modern,
        &[
            ("tools/list", json!({})),
            call("get_stock_metadata", json!({"ticker": "AAPL"})),
        ],
    );
    let error = &responses[2]["result"]["structuredContent"];
    assert_eq!(error["error"]["kind"], "configuration");
    for tool in responses[1]["result"]["tools"].as_array().unwrap() {
        let schema = &tool["outputSchema"];
        assert_eq!(schema["type"], "object");
        assert_eq!(
            schema["oneOf"],
            json!([{"required": ["data", "meta"]}, {"required": ["error"]}]),
            "{}",
            tool["name"]
        );
        for field in error["error"].as_object().unwrap().keys() {
            assert!(schema["properties"]["error"]["properties"][field].is_object());
        }
    }
}

#[test]
fn unsupported_versions_and_missing_metadata_are_rejected() {
    let mut old_version = request_meta();
    old_version["io.modelcontextprotocol/protocolVersion"] = json!("1900-01-01");
    let list = |meta: Option<Value>| {
        let params = meta.map_or_else(|| json!({}), |meta| json!({"_meta": meta}));
        exchange(&[json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": params})])
            .remove(&1)
            .unwrap()
    };
    let unsupported = list(Some(old_version));
    assert_eq!(unsupported["error"]["code"], -32022);
    assert!(
        unsupported["error"]["data"]["supported"]
            .as_array()
            .unwrap()
            .contains(&json!("2026-07-28"))
    );
    assert_eq!(list(None)["error"]["code"], -32602);
}

#[test]
fn completion_suggests_known_values_for_guides_and_prompt_arguments() {
    let requests = [
        complete_guide(""),
        complete_guide("cr"),
        complete_guide("YIELD"),
        complete_guide("bonds"),
        complete_prompt("analyze-stock", "include_news", ""),
        complete_prompt("analyze-stock", "ticker", "AA"),
        complete_prompt("compare-stocks", "period", "1"),
        complete_prompt("monitor-live-prices", "service", "c"),
        complete_prompt("crypto-market-overview", "tickers", "btcusd,eth"),
        complete_prompt("forex-pair-analysis", "pair", "gbp"),
        complete_prompt("find-symbol", "asset_type", ""),
    ];
    let expected = [
        json!(GUIDES),
        json!(["crypto", "crypto-yield"]),
        json!(["crypto-yield"]),
        json!([]),
        json!(["true", "false"]),
        json!([]),
        json!(["1 week", "1 month", "1 year"]),
        json!(["consolidated", "crypto"]),
        json!(["btcusd,ethusd"]),
        json!(["gbpusd"]),
        json!(["stock", "fund", "crypto", "forex"]),
    ];
    for era in ERAS {
        for (response, expected) in session(era, &requests)[1..].iter().zip(&expected) {
            let completion = &response["result"]["completion"];
            assert_eq!(completion["values"], *expected, "{era:?}");
            assert_eq!(
                completion["total"],
                expected.as_array().unwrap().len(),
                "{era:?}"
            );
            assert_eq!(completion["hasMore"], false);
        }
    }
}

#[test]
fn completion_rejects_unknown_references_and_arguments() {
    let requests = [
        complete_prompt("analyze-bond", "ticker", ""),
        complete_prompt("analyze-stock", "exchange", ""),
        (
            "completion/complete",
            json!({
                "ref": {"type": "ref/resource", "uri": "tiingo://unknown/{name}"},
                "argument": {"name": "name", "value": ""}
            }),
        ),
        (
            "completion/complete",
            json!({
                "ref": {"type": "ref/resource", "uri": GUIDE_TEMPLATE},
                "argument": {"name": "name", "value": ""}
            }),
        ),
    ];
    for era in ERAS {
        for response in &session(era, &requests)[1..] {
            assert_eq!(response["error"]["code"], -32602, "{era:?} {response}");
        }
    }
}
