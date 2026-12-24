use std::{cmp::Ordering, time::Duration};

use anyhow::Context;
use rmcp::{
    ServiceExt,
    model::{CallToolRequestParams, GetPromptRequestParams, JsonObject, ReadResourceRequestParams},
    transport::TokioChildProcess,
};
use serde_json::{Map, Value};
use tiingo_mcp::{
    client::TiingoClient,
    config::{Config, MAX_RESPONSE_BYTES, RetryPolicy},
    mcp::INSTRUCTIONS,
};
use tokio::process::Command;
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path, query_param},
};

const V1_CONTRACT: &str = include_str!("contract/baseline/v1-mcp.json");
const CHILD_TIMEOUT: Duration = Duration::from_secs(5);
const V1_INITIALIZE_INSTRUCTIONS: &str = "Financial data server powered by Tiingo. Provides real-time and historical stock prices, forex rates, crypto data, news, fundamentals, and corporate actions. All date parameters use YYYY-MM-DD format.";

/// Resources rewritten after v1: the URI, a digest of the frozen v1 text and the approved text.
const RESOURCE_REWRITES: [(&str, u64, &str); 9] = [
    (
        "tiingo://capabilities",
        0xa9395a93d10021ed,
        include_str!("../src/mcp/data/capabilities.json"),
    ),
    (
        "tiingo://fundamentals/definitions",
        0xb7291c6080e37613,
        include_str!("../src/mcp/data/fundamentals-definitions.json"),
    ),
    (
        "tiingo://guide/corporate-actions",
        0x6af672d2b1a591ed,
        include_str!("../src/mcp/data/guides/corporate-actions.json"),
    ),
    (
        "tiingo://guide/crypto",
        0x16d287ec5f2117fb,
        include_str!("../src/mcp/data/guides/crypto.json"),
    ),
    (
        "tiingo://guide/date-formats",
        0x35b9d3e4c9ce7c10,
        include_str!("../src/mcp/data/date-formats.json"),
    ),
    (
        "tiingo://guide/forex",
        0x8427a01ebbba0c58,
        include_str!("../src/mcp/data/guides/forex.json"),
    ),
    (
        "tiingo://guide/fundamentals",
        0xcf2be388717e3540,
        include_str!("../src/mcp/data/guides/fundamentals.json"),
    ),
    (
        "tiingo://guide/news",
        0x45ca9a02e5d7f38a,
        include_str!("../src/mcp/data/guides/news.json"),
    ),
    (
        "tiingo://guide/stocks",
        0x78b9caef24ac1132,
        include_str!("../src/mcp/data/guides/stocks.json"),
    ),
];

/// Prompts rewritten after v1: the name, the frozen v1 description and a digest of the v1 text.
const PROMPT_REWRITES: [(&str, &str, u64); 5] = [
    (
        "analyze-stock",
        "Comprehensive single-stock analysis: metadata, prices, fundamentals, and news",
        0xbe01d8ad67d6a293,
    ),
    (
        "compare-stocks",
        "Side-by-side comparison of two stocks: prices, fundamentals, and performance",
        0x49daa287e2580120,
    ),
    (
        "crypto-market-overview",
        "Crypto market snapshot: current prices, 24h changes, and 7-day trends",
        0xcb9a9291e803568d,
    ),
    (
        "earnings-report-analysis",
        "Analyze a stock's earnings report: financials, price reaction, and news sentiment",
        0xe8b0acf890575515,
    ),
    (
        "forex-pair-analysis",
        "Currency pair analysis: current rate, historical trend, and volatility",
        0x8d34ce3c641bd231,
    ),
];

const ADDED_PROMPTS: [&str; 7] = [
    "compare-fund-fees",
    "crypto-yield-comparison",
    "dividend-income-review",
    "find-symbol",
    "monitor-live-prices",
    "news-briefing",
    "watchlist-snapshot",
];

/// FNV-1a, which is short and gives the same digest with every compiler version.
fn digest(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

fn child_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_tiingo-mcp"));
    command.env_remove("TIINGO_API_KEY");
    command
}

fn arguments(value: Value) -> JsonObject {
    value.as_object().unwrap().clone()
}

fn sort_by_string_field(items: &mut [Value], field: &str) {
    items.sort_by(|left, right| {
        left[field]
            .as_str()
            .partial_cmp(&right[field].as_str())
            .unwrap_or(Ordering::Equal)
    });
}

fn normalize_schema(value: Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.into_iter().map(normalize_schema).collect()),
        Value::Object(mut object) => {
            for value in object.values_mut() {
                *value = normalize_schema(value.take());
            }
            if let Some(branches) = object.get_mut("anyOf").and_then(Value::as_array_mut) {
                branches.sort_by_key(Value::to_string);
            }
            if let Some(branches) = object.get("anyOf").and_then(Value::as_array)
                && branches.iter().all(|branch| {
                    branch
                        .as_object()
                        .is_some_and(|branch| branch.len() == 1 && branch["type"].is_string())
                })
            {
                let mut types = branches
                    .iter()
                    .map(|branch| branch["type"].clone())
                    .collect::<Vec<_>>();
                types.sort_by_key(Value::to_string);
                object.remove("anyOf");
                object.insert("type".to_owned(), Value::Array(types));
            }
            for key in ["enum", "required", "type"] {
                if let Some(values) = object.get_mut(key).and_then(Value::as_array_mut) {
                    values.sort_by_key(Value::to_string);
                }
            }
            Value::Object(object)
        }
        value => value,
    }
}

fn remove_exact(object: &mut Map<String, Value>, key: &str, expected: Value) {
    let actual = object
        .remove(key)
        .unwrap_or_else(|| panic!("frozen contract lost {key}"));
    assert_eq!(actual, expected, "frozen contract changed {key}");
}

fn replace_exact(object: &mut Map<String, Value>, key: &str, expected: Value, replacement: Value) {
    remove_exact(object, key, expected);
    assert!(
        object.insert(key.to_owned(), replacement).is_none(),
        "{key} unexpectedly remained after exact removal"
    );
}

fn insert_delta(object: &mut Map<String, Value>, key: &str, value: Value) {
    assert!(
        !object.contains_key(key),
        "frozen contract unexpectedly already contains additive delta {key}"
    );
    object.insert(key.to_owned(), value);
}

fn replace_exact_once(text: &str, old: &str, new: &str) -> String {
    assert_eq!(
        text.matches(old).count(),
        1,
        "frozen contract changed approved text delta {old:?}"
    );
    text.replacen(old, new, 1)
}

fn normalize_protocol_metadata(result: &mut Map<String, Value>) {
    if let Some(result_type) = result.remove("resultType") {
        assert_eq!(result_type, "complete", "unexpected resultType shape");
    }
    if let Some(ttl_ms) = result.remove("ttlMs") {
        assert!(ttl_ms.as_u64().is_some(), "unexpected ttlMs shape");
    }
    if let Some(cache_scope) = result.remove("cacheScope") {
        assert!(
            matches!(cache_scope.as_str(), Some("public" | "private")),
            "unexpected cacheScope shape"
        );
    }
}

fn canonical_initialize(mut result: Value, expected: bool) -> Value {
    let object = result
        .as_object_mut()
        .expect("initialize result is an object");
    let server_info = object["serverInfo"]
        .as_object_mut()
        .expect("serverInfo is an object");
    assert!(
        server_info.get("version").is_some_and(Value::is_string),
        "implementation version must be a string"
    );
    server_info.insert("version".to_owned(), Value::String("<ignored>".to_owned()));
    if expected {
        replace_exact(
            object,
            "instructions",
            Value::String(V1_INITIALIZE_INSTRUCTIONS.to_owned()),
            Value::String(INSTRUCTIONS.to_owned()),
        );
        replace_exact(
            object,
            "capabilities",
            serde_json::json!({
                "experimental": {},
                "extensions": {"io.modelcontextprotocol/ui": {}},
                "logging": {},
                "prompts": {"listChanged": true},
                "resources": {"listChanged": true, "subscribe": false},
                "tools": {"listChanged": true}
            }),
            serde_json::json!({"completions": {}, "prompts": {}, "resources": {}, "tools": {}}),
        );
        let server_info = object["serverInfo"].as_object_mut().unwrap();
        for (key, value) in [
            ("title", "Tiingo Market Data"),
            (
                "description",
                "Stock, fund, forex, crypto, news and company fundamentals data from the Tiingo API",
            ),
            ("websiteUrl", "https://github.com/major7apps/tiingo-mcp"),
        ] {
            insert_delta(server_info, key, Value::String(value.to_owned()));
        }
    }
    result
}

fn structured_output_schema() -> Value {
    serde_json::json!({
        "additionalProperties": false,
        "properties": {
            "data": {},
            "error": {
                "properties": {
                    "appliedSymbols": {"items": {"type": "string"}, "type": "array"},
                    "kind": {"type": "string"},
                    "message": {"type": "string"},
                    "status_code": {"type": "integer"}
                },
                "required": ["kind", "message"],
                "type": "object"
            },
            "meta": {
                "additionalProperties": false,
                "properties": {"source": {"type": "string"}},
                "required": ["source"],
                "type": "object"
            }
        },
        "oneOf": [{"required": ["data", "meta"]}, {"required": ["error"]}],
        "type": "object"
    })
}

fn v1_output_schema() -> Value {
    serde_json::json!({
        "description": "Generic wrapper for non-object return types.",
        "properties": {"result": {"type": "string"}},
        "required": ["result"],
        "type": "object",
        "x-fastmcp-wrap-result": true
    })
}

fn canonical_tools(mut tools: Vec<Value>, expected: bool) -> Vec<Value> {
    for tool in &mut tools {
        if expected {
            if tool["name"] == "get_crypto_quote" {
                let old = tool["description"].as_str().unwrap();
                let description = replace_exact_once(
                    old,
                    "Get current top-of-book crypto prices.",
                    "Get current crypto prices.",
                );
                tool["description"] = Value::String(description);
            }
            replace_exact(
                tool.as_object_mut().unwrap(),
                "outputSchema",
                v1_output_schema(),
                structured_output_schema(),
            );
        }
        tool["inputSchema"] = normalize_schema(tool["inputSchema"].take());
        tool["outputSchema"] = normalize_schema(tool["outputSchema"].take());
    }
    sort_by_string_field(&mut tools, "name");
    tools
}

/// Exact discovery metadata corrections approved during PR review.
fn approved_rest_metadata(name: &str) -> &'static [(&'static str, &'static str)] {
    match name {
        "get_stock_prices" => &[
            (
                "columns",
                "Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.",
            ),
            (
                "sort",
                "Optional response field identifier, prefixed with - for descending order; omit to preserve Tiingo defaults.",
            ),
        ],
        "get_intraday_prices" => &[
            (
                "resample_freq",
                "Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour); day intervals are not supported. Omit to preserve Tiingo defaults.",
            ),
            (
                "columns",
                "Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.",
            ),
            (
                "after_hours",
                "Optional inclusion of after-hours prices; explicit false is forwarded, omission preserves Tiingo defaults.",
            ),
            (
                "force_fill",
                "Forward-fill missing intervals when true; explicit false is forwarded, omission preserves Tiingo defaults.",
            ),
        ],
        "get_forex_prices" => &[(
            "resample_freq",
            "Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour), or legacy 1day; other day multiples are not supported. Omit to preserve Tiingo defaults.",
        )],
        "get_crypto_quote" => &[
            (
                "resample_freq",
                "Canonical positive u32 integer followed by min, hour, or day (e.g. 45min, 4hour, 2day). Omit to preserve Tiingo defaults.",
            ),
            (
                "exchanges",
                "Optional 1–100 exchange identifiers; identifier case and order are preserved. Omit to use Tiingo defaults.",
            ),
        ],
        "get_crypto_prices" => &[
            (
                "resample_freq",
                "Canonical positive u32 integer followed by min, hour, or day (e.g. 45min, 4hour, 2day). Omit to preserve Tiingo defaults.",
            ),
            (
                "exchanges",
                "Optional 1–100 exchange identifiers; identifier case and order are preserved. Omit to use Tiingo defaults.",
            ),
        ],
        "get_financial_statements" => &[
            (
                "ticker",
                "Stock ticker symbol or Tiingo permaTicker for a delisted or recycled symbol.",
            ),
            (
                "as_reported",
                "When true, return statements as released using SEC filing publication dates; false uses latest revisions and fiscal-period dates. Omit to preserve Tiingo defaults.",
            ),
            (
                "sort",
                "Optional date or -date ordering; other field names are rejected. Omit to preserve Tiingo defaults.",
            ),
        ],
        "get_daily_fundamentals" => &[
            (
                "ticker",
                "Stock ticker symbol or Tiingo permaTicker for a delisted or recycled symbol.",
            ),
            (
                "columns",
                "Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.",
            ),
            (
                "sort",
                "Optional response field identifier, prefixed with - for descending order; omit to preserve Tiingo defaults.",
            ),
        ],
        "get_company_meta" => &[(
            "columns",
            "Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.",
        )],
        "get_dividend_yield" => &[(
            "columns",
            "Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.",
        )],
        _ => &[],
    }
}

/// Normalize only approved optional inputs and exact discovery metadata before comparing the frozen oracle.
fn legacy_tools(tools: Vec<Value>, baseline: &Value) -> Vec<Value> {
    let legacy_names = baseline["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect::<std::collections::BTreeSet<_>>();
    let mut legacy_tools = tools
        .into_iter()
        .filter(|tool| legacy_names.contains(tool["name"].as_str().unwrap()))
        .collect::<Vec<_>>();
    assert_eq!(
        legacy_tools.len(),
        legacy_names.len(),
        "legacy tools are missing"
    );
    for tool in &mut legacy_tools {
        let name = tool["name"].as_str().unwrap().to_owned();
        let metadata = approved_rest_metadata(&name);
        if !metadata.is_empty() {
            let baseline_tool = baseline["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|tool| tool["name"] == name)
                .unwrap();
            let mut legacy_description = baseline_tool["description"].as_str().unwrap().to_owned();
            if name == "get_crypto_quote" {
                legacy_description = replace_exact_once(
                    &legacy_description,
                    "Get current top-of-book crypto prices.",
                    "Get current crypto prices.",
                );
            }
            let mut expected_description = legacy_description.clone();
            for (field, description) in metadata {
                let property = tool["inputSchema"]["properties"][*field]
                    .as_object_mut()
                    .unwrap();
                remove_exact(
                    property,
                    "description",
                    Value::String((*description).to_owned()),
                );
                let line = format!("    {field}: {description}");
                if *field == "ticker" {
                    expected_description = replace_exact_once(
                        &expected_description,
                        "    ticker: Stock ticker symbol (e.g. AAPL).",
                        &line,
                    );
                } else if *field == "resample_freq" && name != "get_crypto_quote" {
                    let old = if name == "get_intraday_prices" {
                        "    resample_freq: Resample frequency — 1min, 5min, 15min, 30min, 1hour, etc."
                    } else {
                        "    resample_freq: Resample frequency — 1min, 5min, 15min, 30min, 1hour, 1day."
                    };
                    expected_description = replace_exact_once(&expected_description, old, &line);
                } else {
                    assert!(
                        !expected_description.contains(&format!("    {field}:")),
                        "frozen descriptor already contained {name}.{field}"
                    );
                    expected_description.push('\n');
                    expected_description.push_str(&line);
                }
            }
            replace_exact(
                tool.as_object_mut().unwrap(),
                "description",
                Value::String(expected_description),
                Value::String(legacy_description),
            );
        }
        let extensions: &[(&str, &str)] = match tool["name"].as_str().unwrap() {
            "get_stock_prices" => &[("columns", "array"), ("sort", "string")],
            "get_intraday_prices" => &[
                ("columns", "array"),
                ("after_hours", "boolean"),
                ("force_fill", "boolean"),
            ],
            "get_daily_fundamentals" => &[("columns", "array"), ("sort", "string")],
            "get_company_meta" | "get_dividend_yield" => &[("columns", "array")],
            "get_financial_statements" => &[("as_reported", "boolean"), ("sort", "string")],
            "get_crypto_quote" => &[("exchanges", "array"), ("resample_freq", "string")],
            "get_crypto_prices" => &[("exchanges", "array")],
            _ => &[],
        };
        for (name, kind) in extensions {
            assert!(
                !tool["inputSchema"]["required"]
                    .as_array()
                    .is_some_and(|fields| fields.contains(&serde_json::json!(name))),
                "extension must remain optional"
            );
            let extension = tool["inputSchema"]["properties"]
                .as_object_mut()
                .unwrap()
                .remove(*name)
                .expect("approved optional extension is present");
            let mut expected = serde_json::json!({"default":null,"type":[kind,"null"]});
            if *kind == "array" {
                expected["items"] = serde_json::json!({"type":"string"});
            }
            assert_eq!(
                normalize_schema(extension),
                normalize_schema(expected),
                "{name} extension drifted"
            );
        }
    }
    legacy_tools
}

fn canonical_list(mut items: Vec<Value>, field: &str) -> Vec<Value> {
    sort_by_string_field(&mut items, field);
    items
}

/// Replace the v1 MIME type and description, and add the title.
fn describe_resource(resource: &mut Value, old: &str, title: &str, description: &str) {
    let resource = resource.as_object_mut().unwrap();
    replace_exact(
        resource,
        "mimeType",
        Value::String("text/plain".to_owned()),
        Value::String("application/json".to_owned()),
    );
    replace_exact(
        resource,
        "description",
        Value::String(old.to_owned()),
        Value::String(description.to_owned()),
    );
    insert_delta(resource, "title", Value::String(title.to_owned()));
}

fn canonical_resources(mut resources: Vec<Value>, expected: bool) -> Vec<Value> {
    if expected {
        for resource in &mut resources {
            let (old, title, description) = match resource["uri"].as_str().unwrap() {
                "tiingo://capabilities" => (
                    "Server capabilities, supported asset classes, rate limits, and plan restrictions",
                    "Datasets and access",
                    "The datasets this server covers, what each one needs from a Tiingo plan, and what each error means",
                ),
                "tiingo://fundamentals/definitions" => (
                    "Curated reference of common fundamental metrics with descriptions and statement types",
                    "Common fundamental metrics",
                    "Names and meanings of the most used metrics in financial statements and daily fundamentals",
                ),
                "tiingo://guide/date-formats" => (
                    "Date format, resample frequencies, sort options, and parameter reference for all endpoints",
                    "Dates and intervals",
                    "Date format, bar intervals, history limits and sort options for every group of tools",
                ),
                uri => panic!("unexpected frozen resource {uri}"),
            };
            describe_resource(resource, old, title, description);
        }
    }
    canonical_list(resources, "uri")
}

fn canonical_resource_templates(mut templates: Vec<Value>, expected: bool) -> Vec<Value> {
    if expected {
        for template in &mut templates {
            describe_resource(
                template,
                "Usage guide for a specific asset class: tools, workflows, ticker formats, and pitfalls",
                "Dataset guide",
                "Which tool to use, symbol formats, workflows and common mistakes for one dataset. asset_class is one of: corporate-actions, crypto, crypto-yield, forex, fundamentals, funds, market-data, news, search, stocks",
            );
        }
    }
    canonical_list(templates, "uriTemplate")
}

/// Exchange the frozen v1 text for the approved rewrite, which must keep every v1 section and tool.
fn rewritten_resource_body(uri: &str, frozen: &str) -> Value {
    let (_, frozen_digest, approved) = RESOURCE_REWRITES
        .iter()
        .find(|(rewritten, _, _)| *rewritten == uri)
        .unwrap_or_else(|| panic!("{uri} has no approved rewrite"));
    assert_eq!(digest(frozen), *frozen_digest, "frozen {uri} text changed");
    let frozen: Value = serde_json::from_str(frozen).unwrap();
    let approved: Value = serde_json::from_str(approved).unwrap();
    for key in frozen.as_object().unwrap().keys() {
        // Plan claims went stale, and the server fills in the version and the tool count.
        let removed = [
            "plan_restrictions",
            "rate_limits",
            "server_version",
            "tool_count",
        ];
        assert_eq!(
            approved.get(key).is_some(),
            !removed.contains(&key.as_str()),
            "{uri} {key} does not match the approved removals"
        );
    }
    for tool in frozen["tools"].as_array().into_iter().flatten() {
        assert!(
            approved["tools"].as_array().unwrap().contains(tool),
            "{uri} no longer names {tool}"
        );
    }
    approved
}

/// Normalize approved resource metadata while retaining unrelated contract fields.
fn canonical_resource_result(uri: &str, mut result: Value, expected: bool) -> Value {
    normalize_protocol_metadata(result.as_object_mut().unwrap());
    for content in result["contents"].as_array_mut().unwrap() {
        let text = content["text"].as_str().unwrap();
        let body = if expected {
            let body = rewritten_resource_body(uri, text);
            replace_exact(
                content.as_object_mut().unwrap(),
                "mimeType",
                Value::String("text/plain".to_owned()),
                Value::String("application/json".to_owned()),
            );
            body
        } else {
            let mut body: Value = serde_json::from_str(text).unwrap();
            if uri == "tiingo://capabilities" {
                let body = body.as_object_mut().unwrap();
                assert!(
                    body.remove("server_version")
                        .is_some_and(|version| version.is_string()),
                    "capabilities must report the server version"
                );
                assert!(
                    body.remove("tool_count")
                        .is_some_and(|count| count.is_u64()),
                    "capabilities must report the tool count"
                );
            }
            body
        };
        content["text"] = body;
    }
    result
}

/// Remove the metadata that was rewritten after v1. `tests/mcp_prompts.rs` checks the new text.
fn canonical_prompts(prompts: Vec<Value>, expected: bool) -> Vec<Value> {
    let (mut prompts, added): (Vec<_>, Vec<_>) = prompts.into_iter().partition(|prompt| {
        PROMPT_REWRITES
            .iter()
            .any(|(name, _, _)| prompt["name"] == *name)
    });
    let mut added = added
        .iter()
        .map(|prompt| prompt["name"].as_str().unwrap())
        .collect::<Vec<_>>();
    added.sort_unstable();
    let approved: &[&str] = if expected { &[] } else { &ADDED_PROMPTS };
    assert_eq!(added, approved, "prompts were added without approval");
    for prompt in &mut prompts {
        let (_, frozen_description, _) = PROMPT_REWRITES
            .iter()
            .find(|(name, _, _)| prompt["name"] == *name)
            .unwrap();
        let prompt = prompt.as_object_mut().unwrap();
        let description = prompt.remove("description").unwrap();
        assert_eq!(
            description == *frozen_description,
            expected,
            "unexpected prompt description {description}"
        );
        assert_eq!(prompt.remove("title").is_none(), expected);
        for argument in prompt["arguments"].as_array_mut().unwrap() {
            let description = argument.as_object_mut().unwrap().remove("description");
            let description = description.as_ref().and_then(Value::as_str).unwrap();
            assert_eq!(
                description.starts_with("Provide as a JSON string matching the following schema: "),
                expected,
                "unexpected argument description {description}"
            );
        }
    }
    canonical_list(prompts, "name")
}

/// List the tools that a prompt names.
fn tools_in(text: &str) -> std::collections::BTreeSet<&str> {
    text.split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .filter(|word| word.starts_with("get_"))
        .collect()
}

/// Compare everything but the rewritten text, which must still name every tool of the v1 text.
fn assert_prompt_result(name: &str, mut actual: Value, mut frozen: Value) {
    let (_, frozen_description, frozen_digest) = PROMPT_REWRITES
        .iter()
        .find(|(rewritten, _, _)| *rewritten == name)
        .unwrap_or_else(|| panic!("{name} has no approved rewrite"));
    normalize_protocol_metadata(actual.as_object_mut().unwrap());
    remove_exact(
        frozen.as_object_mut().unwrap(),
        "description",
        Value::String((*frozen_description).to_owned()),
    );
    actual.as_object_mut().unwrap().remove("description");
    let actual_text = actual["messages"][0]["content"]["text"].take();
    let frozen_text = frozen["messages"][0]["content"]["text"].take();
    let frozen_text = frozen_text.as_str().unwrap();
    assert_eq!(
        digest(frozen_text),
        *frozen_digest,
        "frozen {name} text changed"
    );
    assert!(
        tools_in(actual_text.as_str().unwrap()).is_superset(&tools_in(frozen_text)),
        "{name} no longer names every v1 tool"
    );
    assert_eq!(actual, frozen, "{name} result drifted");
}

fn prompt_requests() -> [(String, Map<String, Value>); 5] {
    [
        (
            "analyze-stock".to_owned(),
            arguments(serde_json::json!({"ticker": "AAPL"})),
        ),
        (
            "compare-stocks".to_owned(),
            arguments(serde_json::json!({"ticker1": "AAPL", "ticker2": "MSFT"})),
        ),
        ("crypto-market-overview".to_owned(), JsonObject::new()),
        (
            "earnings-report-analysis".to_owned(),
            arguments(serde_json::json!({
                "ticker": "NVDA",
                "earnings_date": "2024-02-21"
            })),
        ),
        (
            "forex-pair-analysis".to_owned(),
            arguments(serde_json::json!({"pair": "eurusd"})),
        ),
    ]
}

async fn child_process_contract() -> anyhow::Result<()> {
    let baseline: Value = serde_json::from_str(V1_CONTRACT)?;
    let client = ().serve(TokioChildProcess::new(child_command())?).await?;

    assert_eq!(client.list_all_tools().await?.len(), 38);
    assert_eq!(client.list_all_resources().await?.len(), 3);
    assert_eq!(client.list_all_resource_templates().await?.len(), 1);
    assert_eq!(client.list_all_prompts().await?.len(), 12);

    let expected_initialize = canonical_initialize(baseline["initialize"].clone(), true);
    let actual_initialize =
        canonical_initialize(serde_json::to_value(client.peer_info().unwrap())?, false);
    assert_eq!(actual_initialize, expected_initialize, "initialize drifted");

    let actual_tools = serde_json::to_value(client.list_all_tools().await?)?
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(
        canonical_tools(legacy_tools(actual_tools, &baseline), false),
        canonical_tools(baseline["tools"].as_array().unwrap().clone(), true),
        "tool discovery drifted"
    );

    let actual_resources = serde_json::to_value(client.list_all_resources().await?)?
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(
        canonical_resources(actual_resources, false),
        canonical_resources(baseline["resources"].as_array().unwrap().clone(), true),
        "resource discovery drifted"
    );
    let actual_templates = serde_json::to_value(client.list_all_resource_templates().await?)?
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(
        canonical_resource_templates(actual_templates, false),
        canonical_resource_templates(
            baseline["resource_templates"].as_array().unwrap().clone(),
            true
        ),
        "resource-template discovery drifted"
    );
    let actual_prompts = serde_json::to_value(client.list_all_prompts().await?)?
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(
        canonical_prompts(actual_prompts, false),
        canonical_prompts(baseline["prompts"].as_array().unwrap().clone(), true),
        "prompt discovery drifted"
    );

    for (uri, expected) in baseline["resource_contents"].as_object().unwrap() {
        let actual = serde_json::to_value(
            client
                .read_resource(ReadResourceRequestParams::new(uri))
                .await?,
        )?;
        assert_eq!(
            canonical_resource_result(uri, actual, false),
            canonical_resource_result(uri, serde_json::json!({"contents": expected.clone()}), true),
            "{uri} content drifted"
        );
    }

    for (name, request_arguments) in prompt_requests() {
        let actual = serde_json::to_value(
            client
                .get_prompt(GetPromptRequestParams::new(&name).with_arguments(request_arguments))
                .await?,
        )?;
        assert_prompt_result(&name, actual, baseline["prompt_results"][&name].clone());
    }

    let missing_key = client
        .call_tool(
            CallToolRequestParams::new("get_stock_metadata")
                .with_arguments(arguments(serde_json::json!({"ticker": "AAPL"}))),
        )
        .await?;
    assert_eq!(missing_key.is_error, Some(true));
    assert_eq!(
        missing_key.structured_content.as_ref().unwrap()["error"]["kind"],
        "configuration"
    );
    let text = serde_json::to_value(&missing_key.content[0])?;
    let payload: Value = serde_json::from_str(text["text"].as_str().unwrap())?;
    assert_eq!(payload["kind"], "configuration");
    assert!(!payload.to_string().contains("TIINGO_API_KEY="));

    client.cancel().await?;
    Ok(())
}

#[tokio::test]
async fn child_process_matches_the_frozen_contract_plus_exact_approved_deltas() -> anyhow::Result<()>
{
    tokio::time::timeout(CHILD_TIMEOUT, child_process_contract())
        .await
        .context("compiled child contract timed out")??;
    Ok(())
}

#[test]
fn frozen_v1_rejected_current_discover_with_the_exact_legacy_error() -> anyhow::Result<()> {
    let baseline: Value = serde_json::from_str(V1_CONTRACT)?;
    assert_eq!(
        baseline["server_discover"],
        serde_json::json!({
            "error": {
                "code": -32602,
                "data": "",
                "message": "Invalid request parameters"
            }
        })
    );
    Ok(())
}

#[tokio::test]
async fn approved_crypto_route_and_bounded_retry_delta_are_explicit() -> anyhow::Result<()> {
    let baseline: Value = serde_json::from_str(V1_CONTRACT)?;
    assert!(
        baseline["http_requests"]
            .as_array()
            .unwrap()
            .iter()
            .any(|request| request["path"] == "/tiingo/crypto/top")
    );

    let upstream = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tiingo/crypto/prices"))
        .and(query_param("tickers", "btcusd"))
        .respond_with(ResponseTemplate::new(503).set_body_string("busy"))
        .up_to_n_times(2)
        .mount(&upstream)
        .await;
    Mock::given(method("GET"))
        .and(path("/tiingo/crypto/prices"))
        .and(query_param("tickers", "btcusd"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .expect(1)
        .mount(&upstream)
        .await;

    let client = TiingoClient::new(Config {
        api_key: Some("contract-key".to_owned()),
        base_url: Url::parse(&upstream.uri())?,
        request_timeout: Duration::from_secs(1),
        retry: RetryPolicy::test(),
        max_response_bytes: MAX_RESPONSE_BYTES,
    })?;
    assert_eq!(
        client.get_crypto_quote(Some("btcusd")).await?,
        serde_json::json!({"ok": true})
    );
    Ok(())
}

#[test]
fn canonicalization_preserves_unapproved_metadata() {
    let items = vec![serde_json::json!({
        "name": "example",
        "_meta": {"future-extension": {"enabled": true}}
    })];

    assert_eq!(canonical_list(items.clone(), "name"), items);
}

#[test]
fn approved_resource_discovery_delta_rejects_mutated_frozen_source() {
    let baseline: Value = serde_json::from_str(V1_CONTRACT).unwrap();
    let mut resources = baseline["resources"].as_array().unwrap().clone();
    resources[0]["mimeType"] = Value::String("application/json".to_owned());
    assert_transform_rejects("resource MIME type", move || {
        canonical_resources(resources, true);
    });

    let mut resources = baseline["resources"].as_array().unwrap().clone();
    resources[0]["description"] = Value::String("mutated".to_owned());
    assert_transform_rejects("capabilities description", move || {
        canonical_resources(resources, true);
    });

    let mut templates = baseline["resource_templates"].as_array().unwrap().clone();
    templates[0]["mimeType"] = Value::String("application/json".to_owned());
    assert_transform_rejects("resource template MIME type", move || {
        canonical_resource_templates(templates, true);
    });

    let mut contents = serde_json::json!({
        "contents": baseline["resource_contents"]["tiingo://capabilities"].clone()
    });
    contents["contents"][0]["mimeType"] = Value::String("application/json".to_owned());
    assert_transform_rejects("resource content MIME type", move || {
        canonical_resource_result("tiingo://capabilities", contents, true);
    });
}

#[test]
fn approved_output_schema_delta_rejects_a_mutated_frozen_source() {
    let baseline: Value = serde_json::from_str(V1_CONTRACT).unwrap();
    let mut tools = baseline["tools"].as_array().unwrap().clone();
    tools[0]["outputSchema"]["properties"]["result"]["type"] = Value::String("number".into());

    assert!(
        std::panic::catch_unwind(|| canonical_tools(tools, true)).is_err(),
        "canonicalization overwrote a mutated frozen output schema"
    );
}

fn assert_transform_rejects(label: &str, transform: impl FnOnce() + std::panic::UnwindSafe) {
    assert!(
        std::panic::catch_unwind(transform).is_err(),
        "canonicalization accepted mutated frozen {label}"
    );
}

#[test]
fn every_approved_delta_rejects_mutated_frozen_values() {
    let baseline: Value = serde_json::from_str(V1_CONTRACT).unwrap();

    for (key, value) in [
        ("instructions", Value::String(INSTRUCTIONS.to_owned())),
        ("capabilities", serde_json::json!({"tools": {}})),
    ] {
        let mut initialize = baseline["initialize"].clone();
        initialize[key] = value;
        assert_transform_rejects(key, move || {
            canonical_initialize(initialize, true);
        });
    }

    let mut tools = baseline["tools"].as_array().unwrap().clone();
    let crypto = tools
        .iter_mut()
        .find(|tool| tool["name"] == "get_crypto_quote")
        .unwrap();
    crypto["description"] = Value::String(
        crypto["description"]
            .as_str()
            .unwrap()
            .replace("top-of-book crypto", "crypto"),
    );
    assert_transform_rejects("crypto description", move || {
        canonical_tools(tools, true);
    });

    for (uri, _, _) in RESOURCE_REWRITES {
        let mut contents =
            serde_json::json!({"contents": baseline["resource_contents"][uri].clone()});
        let text = contents["contents"][0]["text"].as_str().unwrap();
        contents["contents"][0]["text"] = Value::String(format!("{text} "));
        assert_transform_rejects(uri, move || {
            canonical_resource_result(uri, contents, true);
        });
    }

    let mut prompts = baseline["prompts"].as_array().unwrap().clone();
    prompts[0]["arguments"][0]["description"] = Value::String("mutated".to_owned());
    assert_transform_rejects("prompt argument", move || {
        canonical_prompts(prompts, true);
    });

    for (name, _, _) in PROMPT_REWRITES {
        let frozen = baseline["prompt_results"][name].clone();
        let mut mutated = frozen.clone();
        let text = mutated["messages"][0]["content"]["text"].as_str().unwrap();
        mutated["messages"][0]["content"]["text"] = Value::String(format!("{text} "));
        assert_transform_rejects(name, move || {
            assert_prompt_result(name, frozen, mutated);
        });
    }
}
