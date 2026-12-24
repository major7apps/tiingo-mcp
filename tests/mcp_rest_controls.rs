#[path = "support/supported_tickers.rs"]
mod supported_tickers;

use rmcp::{ServiceExt, model::CallToolRequestParams, transport::async_rw::AsyncRwTransport};
use serde_json::{Value, json};
use tiingo_mcp::{
    client::TiingoClient,
    config::{Config, MAX_RESPONSE_BYTES, RetryPolicy},
    mcp::TiingoServer,
};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path, query_param},
};

/// Call the actual RMCP boundary against a credential-free mock upstream and await cleanup.
async fn call(name: &str, args: Value, upstream: &MockServer) -> rmcp::model::CallToolResult {
    let tiingo = TiingoClient::new(Config {
        api_key: Some("fixture-key".into()),
        base_url: upstream.uri().parse().unwrap(),
        request_timeout: std::time::Duration::from_secs(10),
        retry: RetryPolicy::test(),
        max_response_bytes: MAX_RESPONSE_BYTES,
    })
    .unwrap()
    .with_supported_tickers_url(
        format!("{}/supported_tickers.zip", upstream.uri())
            .parse()
            .unwrap(),
    );
    let (input, output) = tokio::io::duplex(16 * 1024);
    let server = tokio::spawn(async move {
        TiingoServer::with_client(tiingo)
            .serve(input)
            .await
            .unwrap()
            .waiting()
            .await
            .unwrap();
    });
    let (read, write) = tokio::io::split(output);
    // A result carries its data twice, so the largest ones pass rmcp's default 16 MiB client limit.
    let transport = AsyncRwTransport::new(read, write).with_max_line_length(4 * MAX_RESPONSE_BYTES);
    let mut client = ().serve(transport).await.unwrap();
    let result = client
        .call_tool(
            CallToolRequestParams::new(name.to_owned())
                .with_arguments(args.as_object().unwrap().clone()),
        )
        .await
        .unwrap();
    client.close().await.unwrap();
    server.await.unwrap();
    result
}

#[tokio::test]
async fn documented_rest_controls_reach_the_exact_upstream_queries() {
    let cases = [
        (
            "get_financial_statements",
            json!({"ticker":"US000000000038"}),
            "/tiingo/fundamentals/US000000000038/statements",
            vec![],
        ),
        (
            "get_daily_fundamentals",
            json!({"ticker":"US000000000038"}),
            "/tiingo/fundamentals/US000000000038/daily",
            vec![],
        ),
        (
            "get_equity_intraday_prices",
            json!({"ticker":"AAPL","columns":["open","high","low","close","volume"]}),
            "/tiingo/equity/intraday/AAPL/prices",
            vec![("columns", "open,high,low,close,volume")],
        ),
        (
            "get_stock_prices",
            json!({"ticker":"AAPL","sort":"-date","columns":["date","adjClose"]}),
            "/tiingo/daily/AAPL/prices",
            vec![("sort", "-date"), ("columns", "date,adjClose")],
        ),
        (
            "get_financial_statements",
            json!({"ticker":"AAPL","as_reported":true,"sort":"date"}),
            "/tiingo/fundamentals/AAPL/statements",
            vec![("asReported", "true"), ("sort", "date")],
        ),
        (
            "get_financial_statements",
            json!({"ticker":"AAPL","as_reported":false}),
            "/tiingo/fundamentals/AAPL/statements",
            vec![("asReported", "false")],
        ),
        (
            "get_daily_fundamentals",
            json!({"ticker":"AAPL","sort":"-date"}),
            "/tiingo/fundamentals/AAPL/daily",
            vec![("sort", "-date")],
        ),
        (
            "search_tiingo_assets",
            json!({"query":" AAPL ","exact_ticker_match":true,"include_delisted":false,"limit":100}),
            "/tiingo/utilities/search",
            vec![
                ("query", "AAPL"),
                ("exactTickerMatch", "true"),
                ("includeDelisted", "false"),
                ("limit", "100"),
            ],
        ),
        (
            "get_intraday_prices",
            json!({"ticker":"AAPL","resample_freq":"4hour","after_hours":true,"force_fill":false}),
            "/iex/AAPL/prices",
            vec![
                ("resampleFreq", "4hour"),
                ("afterHours", "true"),
                ("forceFill", "false"),
            ],
        ),
        (
            "get_boats_prices",
            json!({"ticker":"AAPL","resample_freq":"2hour","force_fill":true}),
            "/boats/AAPL/prices",
            vec![("resampleFreq", "2hour"), ("forceFill", "true")],
        ),
        (
            "get_equity_intraday_prices",
            json!({"ticker":"AAPL","resample_freq":"45min"}),
            "/tiingo/equity/intraday/AAPL/prices",
            vec![("resampleFreq", "45min")],
        ),
        (
            "get_forex_prices",
            json!({"ticker":"eurusd","resample_freq":"4hour"}),
            "/tiingo/fx/eurusd/prices",
            vec![("resampleFreq", "4hour")],
        ),
        (
            "get_crypto_prices",
            json!({"tickers":"btcusd","resample_freq":"2day","exchanges":["BINANCE","POLONIEX"]}),
            "/tiingo/crypto/prices",
            vec![
                ("tickers", "btcusd"),
                ("resampleFreq", "2day"),
                ("exchanges", "BINANCE,POLONIEX"),
            ],
        ),
        (
            "get_crypto_quote",
            json!({"tickers":"btcusd","resample_freq":"4hour","exchanges":["BINANCE"]}),
            "/tiingo/crypto/prices",
            vec![
                ("tickers", "btcusd"),
                ("resampleFreq", "4hour"),
                ("exchanges", "BINANCE"),
            ],
        ),
        (
            "get_crypto_yield_metrics",
            json!({"pool_code":"aavev2_usdc","resample_freq":"3day"}),
            "/tiingo/crypto-yield/aavev2_usdc/metrics",
            vec![("resampleFreq", "3day")],
        ),
        (
            "get_iex_market_snapshot",
            json!({"tickers":[" AAPL ","SPY"]}),
            "/iex/aapl,spy",
            vec![],
        ),
        (
            "get_iex_market_snapshot",
            json!({"columns":["ticker","tngoLast"]}),
            "/iex",
            vec![("columns", "ticker,tngoLast")],
        ),
        (
            "search_tiingo_assets",
            json!({"isin":"us0378331005"}),
            "/tiingo/utilities/search",
            vec![("isin", "US0378331005")],
        ),
        (
            "get_forex_quote",
            json!({"ticker":"eurusd","legacy":true}),
            "/tiingo/fx/eurusd/top",
            vec![("legacy", "true")],
        ),
        (
            "get_forex_quote",
            json!({"ticker":"eurusd"}),
            "/tiingo/fx/eurusd/top",
            vec![],
        ),
        (
            "get_forex_quotes",
            json!({"tickers":["EURUSD","xauusd"],"legacy":false}),
            "/tiingo/fx/top",
            vec![("tickers", "eurusd,xauusd"), ("legacy", "false")],
        ),
        (
            "get_forex_prices",
            json!({"ticker":"eurusd","legacy":true}),
            "/tiingo/fx/eurusd/prices",
            vec![("legacy", "true")],
        ),
        (
            "get_forex_metadata",
            json!({"tickers":["AAPL"]}),
            "/tiingo/fx",
            vec![],
        ),
        (
            "get_crypto_top_of_book",
            json!({"tickers":["BTCUSD"]}),
            "/tiingo/crypto/top",
            vec![("tickers", "btcusd")],
        ),
        (
            "get_crypto_top_of_book",
            json!({"tickers":["btcusd","ethusd"],"exchanges":["GDAX"],"include_raw_exchange_data":true}),
            "/tiingo/crypto/top",
            vec![
                ("tickers", "btcusd,ethusd"),
                ("exchanges", "GDAX"),
                ("includeRawExchangeData", "true"),
            ],
        ),
        (
            "get_crypto_quote",
            json!({"tickers":"btcusd","include_raw_exchange_data":true}),
            "/tiingo/crypto/prices",
            vec![("tickers", "btcusd"), ("includeRawExchangeData", "true")],
        ),
        (
            "get_crypto_prices",
            json!({"tickers":"btcusd","include_raw_exchange_data":false}),
            "/tiingo/crypto/prices",
            vec![("tickers", "btcusd"), ("includeRawExchangeData", "false")],
        ),
        (
            "get_equity_realtime_snapshot",
            json!({"tickers":["AAPL","SPY"]}),
            "/tiingo/equity/intraday",
            vec![("tickers", "aapl,spy")],
        ),
        (
            "get_boats_snapshot",
            json!({"tickers":["AAPL","SPY"]}),
            "/boats",
            vec![("tickers", "aapl,spy")],
        ),
    ];
    for (name, args, route, query) in cases {
        let upstream = MockServer::start().await;
        let payload = match name {
            "get_equity_realtime_snapshot" | "get_boats_snapshot" => json!([
                {"ticker":"AAPL","prevClose":185.64,"prevDate":"2026-08-03"},
                {"ticker":"SPY","prevClose":620.12,"prevDate":null}
            ]),
            "get_equity_intraday_prices" if args.get("columns").is_some() => json!([
                {"open":185,"high":187,"low":184,"close":186,"volume":10500}
            ]),
            _ => json!([{"ticker":"AAPL","date":"2024-01-02","close":185.64}]),
        };
        let mut mock = Mock::given(method("GET")).and(path(route));
        for (key, value) in &query {
            mock = mock.and(query_param(*key, *value));
        }
        mock.respond_with(ResponseTemplate::new(200).set_body_json(payload.clone()))
            .expect(1)
            .mount(&upstream)
            .await;
        let result = call(name, args, &upstream).await;
        assert_eq!(result.is_error, Some(false), "{name}: {result:?}");
        assert_eq!(
            result.structured_content.as_ref().unwrap()["data"],
            payload,
            "{name}"
        );
        assert_eq!(
            serde_json::from_str::<Value>(&result.content[0].as_text().unwrap().text).unwrap(),
            payload
        );
        let requests = upstream.received_requests().await.unwrap();
        assert_eq!(
            requests[0].url.query_pairs().count(),
            query.len(),
            "{name} added unexpected defaults"
        );
    }
}

#[tokio::test]
async fn invalid_rest_controls_fail_before_any_upstream_request() {
    let upstream = MockServer::start().await;
    let cases = [
        (
            "get_equity_realtime_snapshot",
            json!({"ticker":"AAPL","tickers":["SPY"]}),
        ),
        (
            "get_boats_snapshot",
            json!({"ticker":"AAPL","tickers":["SPY"]}),
        ),
        ("get_iex_market_snapshot", json!({"tickers":[]})),
        (
            "get_iex_market_snapshot",
            json!({"tickers":vec!["AAPL";101]}),
        ),
        ("search_tiingo_assets", json!({"query":"AAPL","limit":0})),
        ("search_tiingo_assets", json!({"query":"AAPL","limit":101})),
        (
            "get_crypto_quote",
            json!({"tickers":"btcusd","exchanges":[]}),
        ),
        (
            "get_crypto_quote",
            json!({"tickers":"btcusd","exchanges":["BINANCE,OTHER"]}),
        ),
        (
            "get_crypto_prices",
            json!({"tickers":"btcusd","exchanges":vec!["BINANCE";101]}),
        ),
        ("get_stock_prices", json!({"ticker":"AAPL","columns":[]})),
        ("get_iex_market_snapshot", json!({"columns":[]})),
        ("search_tiingo_assets", json!({})),
        (
            "search_tiingo_assets",
            json!({"query":"AAPL","isin":"US0378331005"}),
        ),
        (
            "search_tiingo_assets",
            json!({"isin":"US0378331005","limit":1}),
        ),
        ("search_tiingo_assets", json!({"isin":"AAPL"})),
        ("get_forex_metadata", json!({"tickers":[]})),
        ("get_crypto_top_of_book", json!({"tickers":[]})),
        (
            "get_crypto_top_of_book",
            json!({"tickers":["btcusd"],"exchanges":[]}),
        ),
        ("get_supported_tickers", json!({"exchange":""})),
        ("get_supported_tickers", json!({"limit":1001})),
    ];
    for (name, args) in [
        ("get_stock_prices", json!({"ticker":"AAPL","sort":""})),
        (
            "get_stock_prices",
            json!({"ticker":"AAPL","sort":"date,close"}),
        ),
        (
            "get_daily_fundamentals",
            json!({"ticker":"AAPL","sort":"--date"}),
        ),
        (
            "get_financial_statements",
            json!({"ticker":"AAPL","sort":"revenue"}),
        ),
        (
            "get_equity_realtime_snapshot",
            json!({"tickers":["../bad"]}),
        ),
        ("get_boats_snapshot", json!({"tickers":[]})),
        (
            "get_boats_prices",
            json!({"ticker":"AAPL","resample_freq":"2day"}),
        ),
        (
            "get_equity_intraday_prices",
            json!({"ticker":"AAPL","resample_freq":"2day"}),
        ),
        (
            "get_forex_prices",
            json!({"ticker":"eurusd","resample_freq":"2day"}),
        ),
    ]
    .into_iter()
    .chain(cases)
    {
        let result = call(name, args, &upstream).await;
        assert_eq!(result.is_error, Some(true), "{name}");
        assert!(
            result.content[0]
                .as_text()
                .unwrap()
                .text
                .contains("validation"),
            "{name}"
        );
    }
    assert!(upstream.received_requests().await.unwrap().is_empty());
}

#[test]
fn custom_frequencies_validate_positive_units_and_preserve_legacy_values() {
    use tiingo_mcp::client::query::{IexResample, IntradayResample};
    for frequency in [
        "1min", "5min", "15min", "30min", "1hour", "45min", "4hour", "720min",
    ] {
        let parsed: IexResample = serde_json::from_value(json!(frequency)).unwrap();
        assert_eq!(parsed.as_str(), frequency);
        assert_eq!(serde_json::to_value(parsed).unwrap(), json!(frequency));
    }
    for frequency in [
        "1min", "5min", "15min", "30min", "1hour", "1day", "3day", "4hour",
    ] {
        let parsed: IntradayResample = serde_json::from_value(json!(frequency)).unwrap();
        assert_eq!(parsed.as_str(), frequency);
        assert_eq!(serde_json::to_value(parsed).unwrap(), json!(frequency));
    }
    for frequency in [
        "0min",
        "-1hour",
        "1.5hour",
        "hour",
        " 4hour",
        "4HOUR",
        "01min",
        "999999999999999999999min",
    ] {
        assert!(
            serde_json::from_value::<IntradayResample>(json!(frequency)).is_err(),
            "{frequency}"
        );
    }
    assert!(serde_json::from_value::<IexResample>(json!("1day")).is_err());
}

#[tokio::test]
async fn representative_rest_failures_preserve_mcp_error_classification_and_redaction() {
    let cases = [
        (
            "get_stock_prices",
            json!({"ticker":"AAPL"}),
            401,
            "fixture-key",
            "authentication",
            1,
        ),
        (
            "get_financial_statements",
            json!({"ticker":"AAPL"}),
            403,
            "fixture-key",
            "entitlement",
            1,
        ),
        (
            "get_ticker_metadata",
            json!({"columns":["ticker"]}),
            404,
            "fixture-key",
            "not_found",
            1,
        ),
        (
            "search_tiingo_assets",
            json!({"query":"AAPL"}),
            429,
            "fixture-key",
            "rate_limit",
            3,
        ),
        (
            "get_crypto_quote",
            json!({"tickers":"btcusd"}),
            503,
            "fixture-key",
            "transient",
            3,
        ),
        (
            "get_forex_prices",
            json!({"ticker":"eurusd"}),
            418,
            "authorization: fixture-key",
            "upstream",
            1,
        ),
        (
            "get_crypto_yield_platforms",
            json!({}),
            200,
            "not json",
            "decode",
            1,
        ),
        (
            "get_bulk_eod_prices",
            json!({}),
            200,
            "date,ticker\n2024-01-02,AAPL\n",
            "decode",
            1,
        ),
    ];
    for (name, args, status, body, kind, attempts) in cases {
        let upstream = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .expect(attempts)
            .mount(&upstream)
            .await;
        let result = call(name, args, &upstream).await;
        assert_eq!(result.is_error, Some(true), "{name}");
        let text = &result.content[0].as_text().unwrap().text;
        assert!(!text.contains("fixture-key"));
        let payload: Value = serde_json::from_str(text).unwrap();
        assert_eq!(payload["kind"], kind, "{name}");
        assert_eq!(
            result.structured_content.unwrap()["error"],
            payload,
            "{name}"
        );
        if status != 200 {
            assert_eq!(payload["status_code"], status);
        }
    }
}

#[tokio::test]
async fn response_size_failure_survives_the_csv_mcp_boundary() {
    let upstream = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tiingo/daily/prices"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b'x'; MAX_RESPONSE_BYTES + 1]))
        .expect(1)
        .mount(&upstream)
        .await;
    let result = call("get_bulk_eod_prices", json!({}), &upstream).await;
    assert_eq!(result.is_error, Some(true));
    assert_eq!(
        result.structured_content.unwrap()["error"]["kind"],
        "response_too_large"
    );
}

/// Return everything a client can see in one result.
fn visible(result: &rmcp::model::CallToolResult) -> String {
    serde_json::to_string(result).unwrap()
}

#[tokio::test]
async fn supported_tickers_cross_the_mcp_boundary_as_one_filtered_page() {
    let upstream = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/supported_tickers.zip"))
        .respond_with(
            ResponseTemplate::new(200).set_body_bytes(supported_tickers::archive(
                "supported_tickers.csv",
                supported_tickers::CSV.as_bytes(),
            )),
        )
        .expect(1)
        .mount(&upstream)
        .await;

    let result = call(
        "get_supported_tickers",
        json!({"exchange":"NASDAQ","asset_type":"Stock","price_currency":"USD","ticker_prefix":"m","limit":10,"offset":0}),
        &upstream,
    )
    .await;

    assert_eq!(result.is_error, Some(false), "{result:?}");
    let expected = json!({
        "totalMatches": 1,
        "limit": 10,
        "offset": 0,
        "tickers": [{
            "ticker": "MSFT",
            "exchange": "NASDAQ",
            "assetType": "Stock",
            "priceCurrency": "USD",
            "startDate": "1986-03-13",
            "endDate": "2026-12-23"
        }]
    });
    assert_eq!(
        serde_json::from_str::<Value>(&result.content[0].as_text().unwrap().text).unwrap(),
        expected
    );
    assert_eq!(result.structured_content.unwrap()["data"], expected);
    let request = &upstream.received_requests().await.unwrap()[0];
    assert!(!request.headers.contains_key("authorization"));
}

#[tokio::test]
async fn connection_check_reports_a_rejected_key_that_tiingo_answers_with_http_200() {
    for (message, kind) in [
        ("You successfully sent a request", None),
        ("Auth Token was not correct", Some("authentication")),
        ("Unexpected fixture-key message", Some("decode")),
    ] {
        let upstream = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/test/"))
            .and(wiremock::matchers::header(
                "content-type",
                "application/json",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"message": message})))
            .expect(1)
            .mount(&upstream)
            .await;

        let result = call("check_tiingo_connection", json!({}), &upstream).await;

        assert!(!visible(&result).contains("fixture-key"), "{message}");
        assert_eq!(result.is_error, Some(kind.is_some()), "{message}");
        let content = result.structured_content.unwrap();
        match kind {
            Some(kind) => assert_eq!(content["error"]["kind"], kind, "{message}"),
            None => assert_eq!(content["data"]["message"], message),
        }
    }
}

/// Tiingo puts the caller's API key in every bulk news link, so no result or error may repeat it.
#[tokio::test]
async fn bulk_news_links_never_expose_the_api_key() {
    let link = "https://api.tiingo.com/tiingo/news/bulk_download/7?token=fixture-key";
    let row = json!({
        "id": 7,
        "url": link,
        "filename": "news.json.gz",
        "batchType": "base",
        "startDate": "2026-01-01",
        "endDate": "2026-02-01",
        "fileSizeCompressed": 10,
        "fileSizeUncompressed": 100
    });
    for (status, body, kind) in [
        (200, json!([row]).to_string(), None),
        (200, row.to_string(), Some("decode")),
        (200, json!([link]).to_string(), Some("decode")),
        (200, format!("[{{\"url\":\"{link}\""), Some("decode")),
        (403, row.to_string(), Some("entitlement")),
        (418, row.to_string(), Some("upstream")),
        (
            500,
            format!("{}{link}", "x".repeat(2_030)),
            Some("upstream"),
        ),
    ] {
        let upstream = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/tiingo/news/bulk_download"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .mount(&upstream)
            .await;

        let result = call("get_news_bulk_files", json!({}), &upstream).await;

        let seen = visible(&result);
        assert!(!seen.contains("fixture-key"), "{status}: {seen}");
        assert_eq!(result.is_error, Some(kind.is_some()), "{status}: {seen}");
        let content = result.structured_content.unwrap();
        match kind {
            Some(kind) => assert_eq!(content["error"]["kind"], kind, "{status}"),
            None => {
                let mut expected = row.clone();
                expected.as_object_mut().unwrap().remove("url");
                assert_eq!(content["data"], json!([expected]));
            }
        }
    }
}

/// The all-market IEX snapshot is about 11.2 MB, so the server has to accept and return that much.
#[tokio::test]
async fn an_all_market_iex_snapshot_fits_the_response_limit() {
    let snapshot = json!([{"ticker": "x".repeat(11_200_000)}]);
    let upstream = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/iex"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&snapshot))
        .mount(&upstream)
        .await;

    let result = call("get_iex_market_snapshot", json!({}), &upstream).await;

    assert_eq!(result.is_error, Some(false));
    assert!(result.structured_content.unwrap()["data"] == snapshot);
}
