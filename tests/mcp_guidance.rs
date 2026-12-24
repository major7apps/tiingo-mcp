//! Checks that instructions, prompts and guides name only real tools and arguments.

use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

use rmcp::{
    ServiceExt,
    model::{GetPromptRequestParams, ReadResourceRequestParams, ResourceContents},
};
use serde_json::{Value, json};
use tiingo_mcp::{
    client::TiingoClient,
    config::{Config, RetryPolicy},
    mcp::{INSTRUCTIONS, TiingoServer},
};
use url::Url;

/// Tools that the guidance already describes and that a parallel branch adds.
const PLANNED_TOOLS: [&str; 5] = [
    "check_tiingo_connection",
    "get_crypto_top_of_book",
    "get_forex_metadata",
    "get_news_bulk_files",
    "get_supported_tickers",
];

/// New arguments of existing tools that the guidance already describes, from the same branch.
const PLANNED_ARGUMENTS: [(&str, &str); 6] = [
    ("get_crypto_prices", "include_raw_exchange_data"),
    ("get_crypto_quote", "include_raw_exchange_data"),
    ("get_forex_prices", "legacy"),
    ("get_forex_quote", "legacy"),
    ("get_forex_quotes", "legacy"),
    ("search_tiingo_assets", "isin"),
];

struct Surface {
    /// Every tool with its argument names.
    tools: BTreeMap<String, BTreeSet<String>>,
    /// Every text for the model, with a label.
    texts: Vec<(String, String)>,
    /// Tools that a guide lists or that the capabilities name.
    covered: BTreeSet<String>,
}

async fn surface() -> Surface {
    let client = TiingoClient::new(Config {
        api_key: None,
        base_url: Url::parse("http://127.0.0.1:1").unwrap(),
        request_timeout: Duration::from_secs(1),
        retry: RetryPolicy::test(),
        max_response_bytes: 8 * 1024 * 1024,
    })
    .unwrap();
    let (server_transport, client_transport) = tokio::io::duplex(16 * 1024);
    let server = tokio::spawn(async move {
        let server = TiingoServer::with_client(client)
            .serve(server_transport)
            .await
            .unwrap();
        server.waiting().await.unwrap();
    });
    let mut client = ().serve(client_transport).await.unwrap();

    let tools = client
        .list_all_tools()
        .await
        .unwrap()
        .into_iter()
        .map(|tool| {
            let arguments = tool.input_schema["properties"].as_object().unwrap();
            (tool.name.into_owned(), arguments.keys().cloned().collect())
        })
        .collect();

    let mut texts = vec![("instructions".to_owned(), INSTRUCTIONS.to_owned())];
    let mut covered = BTreeSet::new();
    let guides = [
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
        "date-formats",
    ]
    .map(|name| format!("tiingo://guide/{name}"));
    let fixed = ["tiingo://capabilities", "tiingo://fundamentals/definitions"].map(str::to_owned);
    for uri in guides.into_iter().chain(fixed) {
        let result = client
            .read_resource(ReadResourceRequestParams::new(&uri))
            .await
            .unwrap();
        let ResourceContents::TextResourceContents { text, .. } = &result.contents[0] else {
            panic!("{uri} must return text");
        };
        let body: Value = serde_json::from_str(text).unwrap();
        for tool in body["tools"].as_array().into_iter().flatten() {
            covered.insert(tool.as_str().unwrap().to_owned());
        }
        for utility in body["utilities"].as_object().into_iter().flatten() {
            covered.insert(utility.1["tool"].as_str().unwrap().to_owned());
        }
        collect_strings(&uri, &body, &mut texts);
    }

    for prompt in client.list_all_prompts().await.unwrap() {
        texts.push((prompt.name.clone(), prompt.description.unwrap()));
        for argument in prompt.arguments.unwrap() {
            texts.push((prompt.name.clone(), argument.description.unwrap()));
        }
    }
    for (name, arguments) in [
        ("analyze-stock", json!({"ticker": "AAPL"})),
        (
            "compare-stocks",
            json!({"ticker1": "AAPL", "ticker2": "MSFT", "period": "5 years"}),
        ),
        ("crypto-market-overview", json!({})),
        (
            "earnings-report-analysis",
            json!({"ticker": "NVDA", "earnings_date": "2026-11-18"}),
        ),
        ("forex-pair-analysis", json!({"pair": "eurusd"})),
        ("watchlist-snapshot", json!({"tickers": "AAPL,MSFT"})),
        ("monitor-live-prices", json!({"symbols": "AAPL"})),
        ("dividend-income-review", json!({"tickers": "KO"})),
        ("news-briefing", json!({"tickers": "AAPL"})),
        ("compare-fund-fees", json!({"tickers": "VFIAX,SPY"})),
        ("crypto-yield-comparison", json!({"platforms": "aavev2"})),
        ("find-symbol", json!({"query": "Apple"})),
        ("find-symbol", json!({"query": "US0378331005"})),
    ] {
        let request = GetPromptRequestParams::new(name)
            .with_arguments(arguments.as_object().unwrap().clone());
        let result = client.get_prompt(request).await.unwrap();
        let content = serde_json::to_value(&result.messages[0].content).unwrap();
        texts.push((
            name.to_owned(),
            content["text"].as_str().unwrap().to_owned(),
        ));
    }

    client.close().await.unwrap();
    server.await.unwrap();
    Surface {
        tools,
        texts,
        covered,
    }
}

fn collect_strings(label: &str, value: &Value, texts: &mut Vec<(String, String)>) {
    match value {
        Value::String(text) => texts.push((label.to_owned(), text.clone())),
        Value::Array(values) => values
            .iter()
            .for_each(|value| collect_strings(label, value, texts)),
        Value::Object(values) => values
            .values()
            .for_each(|value| collect_strings(label, value, texts)),
        _ => {}
    }
}

fn is_word(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

/// Whether a word has the shape of a tool name.
fn looks_like_a_tool(word: &str) -> bool {
    word.starts_with("get_")
        || ["search_tiingo_assets", "check_tiingo_connection"].contains(&word)
        || word.ends_with("_market_data_subscription")
}

#[tokio::test]
async fn guidance_names_only_tools_and_arguments_that_exist() {
    let Surface { tools, texts, .. } = surface().await;
    for tool in PLANNED_TOOLS {
        assert!(
            !tools.contains_key(tool),
            "remove {tool} from PLANNED_TOOLS"
        );
    }
    for (tool, argument) in PLANNED_ARGUMENTS {
        assert!(
            !tools[tool].contains(argument),
            "remove {tool}.{argument} from PLANNED_ARGUMENTS"
        );
    }

    let mut checked = 0;
    for (label, text) in texts {
        // An argument belongs to the last tool that the same sentence names before it.
        for sentence in text.split('\n').flat_map(|line| line.split(". ")) {
            let mut tool = None;
            for word in sentence.split_inclusive(|character| !is_word(character)) {
                let name = word.trim_end_matches(|character| !is_word(character));
                if looks_like_a_tool(name) {
                    assert!(
                        tools.contains_key(name) || PLANNED_TOOLS.contains(&name),
                        "{label} names the unknown tool {name}"
                    );
                    tool = Some(name);
                } else if let (true, Some(tool)) = (word.ends_with('='), tool)
                    && let Some(arguments) = tools.get(tool)
                {
                    assert!(
                        arguments.contains(name) || PLANNED_ARGUMENTS.contains(&(tool, name)),
                        "{label} passes the unknown argument {name} to {tool}"
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 40, "only {checked} arguments were checked");
}

#[tokio::test]
async fn every_tool_is_described_in_a_guide_or_in_the_capabilities() {
    let Surface { tools, covered, .. } = surface().await;
    let expected = tools
        .into_keys()
        .chain(PLANNED_TOOLS.map(str::to_owned))
        .collect::<BTreeSet<_>>();
    assert_eq!(covered, expected);
}

#[tokio::test]
async fn guidance_uses_plain_text() {
    for (label, text) in surface().await.texts {
        assert!(text.is_ascii(), "{label} has a special character: {text}");
        assert!(!text.contains(" -- "), "{label} has a dash: {text}");
    }
}
