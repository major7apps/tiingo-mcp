#[path = "support/supported_tickers.rs"]
mod supported_tickers;

use std::time::Duration;

use chrono::NaiveDate;
use tiingo_mcp::{
    client::{
        TiingoClient,
        query::{
            DateRange, EodResample, IexResample, IntradayResample, NewsSort, SupportedTickersQuery,
        },
    },
    config::{Config, MAX_RESPONSE_BYTES, RetryPolicy, SUPPORTED_TICKERS_URL},
    error::TiingoError,
};
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path, query_param},
};

fn test_config(base_url: Url) -> Config {
    Config {
        api_key: Some("test-key".to_owned()),
        base_url,
        request_timeout: Duration::from_secs(1),
        retry: RetryPolicy::test(),
        max_response_bytes: MAX_RESPONSE_BYTES,
    }
}

fn populated_range() -> DateRange {
    DateRange {
        start_date: Some(NaiveDate::from_ymd_opt(2024, 1, 1).unwrap()),
        end_date: Some(NaiveDate::from_ymd_opt(2024, 1, 31).unwrap()),
    }
}

#[test]
fn query_enums_match_every_supported_tiingo_wire_value() {
    assert_eq!(
        [
            EodResample::Daily.as_str(),
            EodResample::Weekly.as_str(),
            EodResample::Monthly.as_str(),
            EodResample::Annually.as_str(),
        ],
        ["daily", "weekly", "monthly", "annually"]
    );
    assert_eq!(
        [
            IntradayResample::OneMinute.as_str(),
            IntradayResample::FiveMinutes.as_str(),
            IntradayResample::FifteenMinutes.as_str(),
            IntradayResample::ThirtyMinutes.as_str(),
            IntradayResample::OneHour.as_str(),
            IntradayResample::OneDay.as_str(),
        ],
        ["1min", "5min", "15min", "30min", "1hour", "1day"]
    );
    assert_eq!(
        [
            IexResample::OneMinute.as_str(),
            IexResample::FiveMinutes.as_str(),
            IexResample::FifteenMinutes.as_str(),
            IexResample::ThirtyMinutes.as_str(),
            IexResample::OneHour.as_str(),
        ],
        ["1min", "5min", "15min", "30min", "1hour"]
    );
    assert_eq!(
        [
            NewsSort::CrawlDate.as_str(),
            NewsSort::PublishedDate.as_str()
        ],
        ["crawlDate", "publishedDate"]
    );
}

/// Require literal IEX batch paths, preserve the all-market default, and reject malformed lists before HTTP.
#[tokio::test]
async fn iex_snapshot_batches_use_documented_paths_without_query_filters() {
    let server = MockServer::start().await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();
    let cases = [
        (None, "/iex"),
        (Some(vec![" AAPL ".to_owned()]), "/iex/aapl"),
        (
            Some(vec![" AAPL ".to_owned(), "SPY".to_owned()]),
            "/iex/aapl,spy",
        ),
    ];
    for (tickers, route) in &cases {
        let payload = serde_json::json!({"route":route});
        Mock::given(method("GET"))
            .and(path(*route))
            .respond_with(ResponseTemplate::new(200).set_body_json(payload.clone()))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            client
                .get_iex_market_snapshot_with_options(tickers.as_deref(), None)
                .await
                .unwrap(),
            payload
        );
    }
    for invalid in [vec![], vec!["AAPL,SPY".into()], vec!["../SPY".into()]] {
        assert!(matches!(
            client
                .get_iex_market_snapshot_with_options(Some(&invalid), None)
                .await,
            Err(TiingoError::Validation(_))
        ));
    }
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), cases.len());
    assert!(requests.iter().all(|request| request.url.query().is_none()));
}

#[tokio::test]
async fn market_client_methods_use_the_exact_tiingo_routes_and_queries() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tiingo/daily/AAPL"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"route": "metadata"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/tiingo/daily/AAPL/prices"))
        .and(query_param("startDate", "2024-01-01"))
        .and(query_param("endDate", "2024-01-31"))
        .and(query_param("resampleFreq", "weekly"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"route": "eod"})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/iex/AAPL"))
        .and(query_param("afterHours", "true"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"route": "realtime"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/iex/AAPL/prices"))
        .and(query_param("startDate", "2024-01-01"))
        .and(query_param("endDate", "2024-01-31"))
        .and(query_param("resampleFreq", "5min"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"route": "intraday"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/tiingo/fx/eurusd/top"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"route": "quote"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/tiingo/fx/eurusd/prices"))
        .and(query_param("startDate", "2024-01-01"))
        .and(query_param("endDate", "2024-01-31"))
        .and(query_param("resampleFreq", "1day"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"route": "forex"})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    assert_eq!(
        client.get_stock_metadata("AAPL").await.unwrap(),
        serde_json::json!({"route": "metadata"})
    );
    assert_eq!(
        client
            .get_stock_prices("AAPL", populated_range(), Some(EodResample::Weekly))
            .await
            .unwrap(),
        serde_json::json!({"route": "eod"})
    );
    assert_eq!(
        client.get_realtime_price("AAPL", Some(true)).await.unwrap(),
        serde_json::json!({"route": "realtime"})
    );
    assert_eq!(
        client
            .get_intraday_prices(
                "AAPL",
                populated_range(),
                Some(IexResample::FiveMinutes),
                None,
            )
            .await
            .unwrap(),
        serde_json::json!({"route": "intraday"})
    );
    assert_eq!(
        client.get_forex_quote("eurusd").await.unwrap(),
        serde_json::json!({"route": "quote"})
    );
    assert_eq!(
        client
            .get_forex_prices("eurusd", populated_range(), Some(IntradayResample::OneDay))
            .await
            .unwrap(),
        serde_json::json!({"route": "forex"})
    );

    let mut routes = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .map(|request| {
            let mut query = request
                .url
                .query_pairs()
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect::<Vec<_>>();
            query.sort_unstable();
            (request.url.path().to_owned(), query)
        })
        .collect::<Vec<_>>();
    routes.sort_unstable();

    assert_eq!(
        routes,
        vec![
            (
                "/iex/AAPL".to_owned(),
                vec![("afterHours".to_owned(), "true".to_owned())]
            ),
            (
                "/iex/AAPL/prices".to_owned(),
                vec![
                    ("endDate".to_owned(), "2024-01-31".to_owned()),
                    ("resampleFreq".to_owned(), "5min".to_owned()),
                    ("startDate".to_owned(), "2024-01-01".to_owned()),
                ],
            ),
            ("/tiingo/daily/AAPL".to_owned(), vec![]),
            (
                "/tiingo/daily/AAPL/prices".to_owned(),
                vec![
                    ("endDate".to_owned(), "2024-01-31".to_owned()),
                    ("resampleFreq".to_owned(), "weekly".to_owned()),
                    ("startDate".to_owned(), "2024-01-01".to_owned()),
                ],
            ),
            (
                "/tiingo/fx/eurusd/prices".to_owned(),
                vec![
                    ("endDate".to_owned(), "2024-01-31".to_owned()),
                    ("resampleFreq".to_owned(), "1day".to_owned()),
                    ("startDate".to_owned(), "2024-01-01".to_owned()),
                ],
            ),
            ("/tiingo/fx/eurusd/top".to_owned(), vec![]),
        ]
    );
}

#[tokio::test]
async fn iex_snapshot_intraday_columns_and_forex_batch_use_exact_routes_and_queries() {
    let server = MockServer::start().await;
    let response = ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true}));

    for route in ["/iex", "/iex/AAPL/prices", "/tiingo/fx/top"] {
        Mock::given(method("GET"))
            .and(path(route))
            .respond_with(response.clone())
            .expect(1)
            .mount(&server)
            .await;
    }

    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();
    client.get_iex_market_snapshot().await.unwrap();
    client
        .get_intraday_prices(
            "AAPL",
            populated_range(),
            Some(IexResample::FiveMinutes),
            Some(&["ticker".to_owned(), "close".to_owned()]),
        )
        .await
        .unwrap();
    client
        .get_forex_quotes(&[" EURUSD ".to_owned(), "GBPUSD".to_owned()])
        .await
        .unwrap();

    let mut routes = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .map(|request| {
            let mut query = request
                .url
                .query_pairs()
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect::<Vec<_>>();
            query.sort_unstable();
            (request.url.path().to_owned(), query)
        })
        .collect::<Vec<_>>();
    routes.sort_unstable();

    assert_eq!(
        routes,
        vec![
            ("/iex".to_owned(), vec![]),
            (
                "/iex/AAPL/prices".to_owned(),
                vec![
                    ("columns".to_owned(), "ticker,close".to_owned()),
                    ("endDate".to_owned(), "2024-01-31".to_owned()),
                    ("resampleFreq".to_owned(), "5min".to_owned()),
                    ("startDate".to_owned(), "2024-01-01".to_owned()),
                ],
            ),
            (
                "/tiingo/fx/top".to_owned(),
                vec![("tickers".to_owned(), "eurusd,gbpusd".to_owned())],
            ),
        ]
    );
}

#[tokio::test]
async fn equity_and_boats_clients_use_exact_routes_queries_and_omit_absent_values() {
    let server = MockServer::start().await;
    let response = ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true}));

    for route in [
        "/tiingo/equity/intraday",
        "/tiingo/equity/intraday/AAPL",
        "/tiingo/equity/intraday/AAPL/prices",
        "/tiingo/equity/intraday/MSFT/prices",
        "/boats",
        "/boats/AAPL",
        "/boats/AAPL/prices",
        "/boats/MSFT/prices",
    ] {
        Mock::given(method("GET"))
            .and(path(route))
            .respond_with(response.clone())
            .expect(1)
            .mount(&server)
            .await;
    }

    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();
    client.get_equity_realtime_snapshot(None).await.unwrap();
    client
        .get_equity_realtime_snapshot(Some("AAPL"))
        .await
        .unwrap();
    client
        .get_equity_intraday_prices(
            "AAPL",
            populated_range(),
            Some(IntradayResample::FiveMinutes),
            Some(true),
            Some(true),
            Some(&["date".to_owned(), "close".to_owned()]),
        )
        .await
        .unwrap();
    client
        .get_equity_intraday_prices("MSFT", DateRange::default(), None, None, None, None)
        .await
        .unwrap();
    client.get_boats_snapshot(None).await.unwrap();
    client.get_boats_snapshot(Some("AAPL")).await.unwrap();
    client
        .get_boats_prices(
            "AAPL",
            populated_range(),
            Some(IntradayResample::OneHour),
            Some(false),
            Some(&["ticker".to_owned(), "close".to_owned()]),
        )
        .await
        .unwrap();
    client
        .get_boats_prices("MSFT", DateRange::default(), None, None, None)
        .await
        .unwrap();

    let mut routes = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .map(|request| {
            let mut query = request
                .url
                .query_pairs()
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect::<Vec<_>>();
            query.sort_unstable();
            (request.url.path().to_owned(), query)
        })
        .collect::<Vec<_>>();
    routes.sort_unstable();

    assert_eq!(
        routes,
        vec![
            ("/boats".to_owned(), vec![]),
            ("/boats/AAPL".to_owned(), vec![]),
            (
                "/boats/AAPL/prices".to_owned(),
                vec![
                    ("afterHours".to_owned(), "false".to_owned()),
                    ("columns".to_owned(), "ticker,close".to_owned()),
                    ("endDate".to_owned(), "2024-01-31".to_owned()),
                    ("resampleFreq".to_owned(), "1hour".to_owned()),
                    ("startDate".to_owned(), "2024-01-01".to_owned()),
                ],
            ),
            ("/boats/MSFT/prices".to_owned(), vec![]),
            ("/tiingo/equity/intraday".to_owned(), vec![]),
            ("/tiingo/equity/intraday/AAPL".to_owned(), vec![]),
            (
                "/tiingo/equity/intraday/AAPL/prices".to_owned(),
                vec![
                    ("afterHours".to_owned(), "true".to_owned()),
                    ("columns".to_owned(), "date,close".to_owned()),
                    ("endDate".to_owned(), "2024-01-31".to_owned()),
                    ("forceFill".to_owned(), "true".to_owned()),
                    ("resampleFreq".to_owned(), "5min".to_owned()),
                    ("startDate".to_owned(), "2024-01-01".to_owned()),
                ],
            ),
            ("/tiingo/equity/intraday/MSFT/prices".to_owned(), vec![]),
        ]
    );
}

#[tokio::test]
async fn market_column_and_forex_pair_lists_reject_invalid_values_before_requesting_tiingo() {
    let server = MockServer::start().await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    for columns in [
        vec![],
        vec!["".to_owned()],
        vec!["1invalid".to_owned()],
        vec!["close".to_owned(); 33],
    ] {
        let error = client
            .get_intraday_prices("AAPL", DateRange::default(), None, Some(&columns))
            .await
            .unwrap_err();
        assert!(matches!(error, TiingoError::Validation(_)));
    }

    for pairs in [
        vec![],
        vec!["".to_owned()],
        vec!["eur/usd".to_owned()],
        vec!["eurusd".to_owned(); 101],
    ] {
        let error = client.get_forex_quotes(&pairs).await.unwrap_err();
        assert!(matches!(error, TiingoError::Validation(_)));
    }

    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn absent_intraday_columns_omit_the_query_parameter() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/iex/AAPL/prices"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .expect(1)
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    client
        .get_intraday_prices("AAPL", DateRange::default(), None, None)
        .await
        .unwrap();

    assert!(
        server.received_requests().await.unwrap()[0]
            .url
            .query()
            .is_none()
    );
}

#[tokio::test]
async fn rejects_unsafe_path_symbols_before_requesting_tiingo() {
    let server = MockServer::start().await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    for ticker in [".", "..", "A/APL", "A?APL", "A#APL", "A%APL"] {
        let error = client.get_stock_metadata(ticker).await.unwrap_err();
        assert!(matches!(error, TiingoError::Validation(_)));

        let error = client
            .get_equity_realtime_snapshot(Some(ticker))
            .await
            .unwrap_err();
        assert!(matches!(error, TiingoError::Validation(_)));

        let error = client.get_boats_snapshot(Some(ticker)).await.unwrap_err();
        assert!(matches!(error, TiingoError::Validation(_)));
    }

    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn bulk_eod_prices_use_the_csv_route_and_preserve_raw_adjusted_fields() {
    let server = MockServer::start().await;
    let csv = concat!(
        "date,ticker,open,high,low,close,volume,adjOpen,adjHigh,adjLow,adjClose,adjVolume,divCash,splitFactor\n",
        "2024-01-02,AAPL,100,105,99,104,1000,50,52.5,49.5,52,2000,0,2\n",
        "2024-01-02,MSFT,200,205,199,204,3000,200,205,199,204,3000,1.25,1\n",
        "2024-01-02,\"BRK,\"\"B\",300,305,299,304,4000,300,305,299,304,4000,0,1\n"
    );
    Mock::given(method("GET"))
        .and(path("/tiingo/daily/prices"))
        .and(query_param("format", "csv"))
        .respond_with(ResponseTemplate::new(200).set_body_string(csv))
        .expect(1)
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    assert_eq!(
        client.get_bulk_eod_prices().await.unwrap(),
        serde_json::json!({
            "prices": [
                {
                    "date": "2024-01-02",
                    "ticker": "AAPL",
                    "open": 100.0,
                    "high": 105.0,
                    "low": 99.0,
                    "close": 104.0,
                    "volume": 1000.0,
                    "adjOpen": 50.0,
                    "adjHigh": 52.5,
                    "adjLow": 49.5,
                    "adjClose": 52.0,
                    "adjVolume": 2000.0,
                    "divCash": 0.0,
                    "splitFactor": 2.0
                },
                {
                    "date": "2024-01-02",
                    "ticker": "MSFT",
                    "open": 200.0,
                    "high": 205.0,
                    "low": 199.0,
                    "close": 204.0,
                    "volume": 3000.0,
                    "adjOpen": 200.0,
                    "adjHigh": 205.0,
                    "adjLow": 199.0,
                    "adjClose": 204.0,
                    "adjVolume": 3000.0,
                    "divCash": 1.25,
                    "splitFactor": 1.0
                },
                {
                    "date": "2024-01-02",
                    "ticker": "BRK,\"B",
                    "open": 300.0,
                    "high": 305.0,
                    "low": 299.0,
                    "close": 304.0,
                    "volume": 4000.0,
                    "adjOpen": 300.0,
                    "adjHigh": 305.0,
                    "adjLow": 299.0,
                    "adjClose": 304.0,
                    "adjVolume": 4000.0,
                    "divCash": 0.0,
                    "splitFactor": 1.0
                }
            ],
            "historyRefreshTickers": ["AAPL", "MSFT"],
            "totalRows": 3
        })
    );
}

#[tokio::test]
async fn bulk_eod_prices_page_and_trim_rows_but_always_list_every_refresh_ticker() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tiingo/daily/prices"))
        .respond_with(ResponseTemplate::new(200).set_body_string(concat!(
            "date,ticker,open,high,low,close,volume,adjOpen,adjHigh,adjLow,adjClose,adjVolume,divCash,splitFactor\n",
            "2024-01-02,AAPL,100,105,99,104,1000,50,52.5,49.5,52,2000,0,2\n",
            "2024-01-02,IBM,1,2,1,2,3,1,2,1,2,3,0,1\n",
            "2024-01-02,MSFT,200,205,199,204,3000,200,205,199,204,3000,1.25,1\n"
        )))
        .expect(1)
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    assert_eq!(
        client
            .get_bulk_eod_prices_with_options(
                Some(&["ticker".into(), "close".into()]),
                Some(1),
                Some(1),
            )
            .await
            .unwrap(),
        serde_json::json!({
            "prices": [{"ticker": "IBM", "close": 2.0}],
            "historyRefreshTickers": ["AAPL", "MSFT"],
            "totalRows": 3
        })
    );
    for (columns, limit) in [
        (vec![], None),
        (vec!["price".to_owned()], None),
        (vec!["close".to_owned()], Some(0)),
    ] {
        let error = client
            .get_bulk_eod_prices_with_options(Some(&columns), limit, None)
            .await
            .unwrap_err();
        assert!(matches!(error, TiingoError::Validation(_)), "{error}");
    }
}

#[tokio::test]
async fn bulk_eod_prices_read_named_csv_headers_when_tiingo_reorders_columns() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tiingo/daily/prices"))
        .and(query_param("format", "csv"))
        .respond_with(ResponseTemplate::new(200).set_body_string(concat!(
            "ticker,splitFactor,adjClose,date,open,high,low,close,volume,adjOpen,adjHigh,adjLow,adjVolume,divCash\n",
            "AAPL,1,99,2024-01-02,100,105,98,101,1000,98,103,96,1000,0\n"
        )))
        .expect(1)
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    let result = client.get_bulk_eod_prices().await.unwrap();

    assert_eq!(result["prices"][0]["date"], "2024-01-02");
    assert_eq!(result["prices"][0]["ticker"], "AAPL");
    assert_eq!(result["prices"][0]["close"], 101.0);
    assert_eq!(result["prices"][0]["adjClose"], 99.0);
}

#[tokio::test]
async fn bulk_eod_prices_reject_malformed_numeric_csv_fields() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string(concat!(
            "date,ticker,open,high,low,close,volume,adjOpen,adjHigh,adjLow,adjClose,adjVolume,divCash,splitFactor\n",
            "2024-01-02,AAPL,not-a-number,105,99,104,1000,100,105,99,104,1000,0,1\n"
        )))
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    let error = client.get_bulk_eod_prices().await.unwrap_err();

    assert!(matches!(error, TiingoError::Decode { .. }));
}

#[tokio::test]
async fn bulk_eod_prices_reject_blank_identity_fields() {
    for (date, ticker) in [
        ("", "AAPL"),
        ("   ", "AAPL"),
        ("2024-01-02", ""),
        ("2024-01-02", "   "),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(format!(
                "date,ticker,open,high,low,close,volume,adjOpen,adjHigh,adjLow,adjClose,adjVolume,divCash,splitFactor\n{date},{ticker},100,105,99,104,1000,100,105,99,104,1000,0,1\n"
            )))
            .expect(1)
            .mount(&server)
            .await;
        let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

        let error = client.get_bulk_eod_prices().await.unwrap_err();

        assert!(
            matches!(error, TiingoError::Decode { .. }),
            "date={date:?}, ticker={ticker:?} was accepted"
        );
    }
}

#[tokio::test]
async fn bulk_eod_prices_reject_every_non_finite_financial_field() {
    let headers = [
        "date",
        "ticker",
        "open",
        "high",
        "low",
        "close",
        "volume",
        "adjOpen",
        "adjHigh",
        "adjLow",
        "adjClose",
        "adjVolume",
        "divCash",
        "splitFactor",
    ];
    for (field, value) in [
        ("open", "NaN"),
        ("high", "inf"),
        ("low", "-inf"),
        ("close", "1e9999"),
        ("volume", "NaN"),
        ("adjOpen", "inf"),
        ("adjHigh", "-inf"),
        ("adjLow", "1e9999"),
        ("adjClose", "NaN"),
        ("adjVolume", "inf"),
        ("divCash", "-inf"),
        ("splitFactor", "1e9999"),
    ] {
        let server = MockServer::start().await;
        let mut row = vec!["1"; headers.len()];
        row[0] = "2024-01-02";
        row[1] = "AAPL";
        row[12] = "0";
        row[13] = "1";
        row[headers.iter().position(|header| *header == field).unwrap()] = value;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string(format!(
                "{}\n{}\n",
                headers.join(","),
                row.join(",")
            )))
            .expect(1)
            .mount(&server)
            .await;
        let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

        let error = client.get_bulk_eod_prices().await.unwrap_err();

        assert!(
            matches!(error, TiingoError::Decode { .. }),
            "{field}={value} was accepted"
        );
    }
}

#[tokio::test]
async fn bulk_eod_prices_reject_csv_without_the_required_headers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string(""))
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    let error = client.get_bulk_eod_prices().await.unwrap_err();

    assert!(matches!(error, TiingoError::Decode { .. }));
}

#[tokio::test]
async fn bulk_eod_prices_reject_oversized_csv_responses() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string("x".repeat(MAX_RESPONSE_BYTES + 1)),
        )
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    let error = client.get_bulk_eod_prices().await.unwrap_err();

    assert!(matches!(error, TiingoError::ResponseTooLarge { .. }));
}

#[tokio::test]
async fn ticker_metadata_rejects_missing_empty_oversized_and_invalid_columns_locally() {
    let server = MockServer::start().await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    for columns in [
        vec![],
        vec!["".to_owned()],
        vec!["ticker".to_owned(); 33],
        vec!["not-a-ticker-metadata-column".to_owned()],
    ] {
        let error = client.get_ticker_metadata(&columns).await.unwrap_err();
        assert!(matches!(error, TiingoError::Validation(_)));
    }

    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn ticker_metadata_serializes_valid_columns_once_in_caller_order() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tiingo/daily/meta"))
        .and(query_param("columns", "ticker,permaTicker,openfigi"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!([{
                "ticker": "AAPL",
                "permaTicker": "AAPL",
                "openfigi": "BBG000B9XRY4"
            }])),
        )
        .expect(1)
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    assert_eq!(
        client
            .get_ticker_metadata(&[
                "ticker".to_owned(),
                "permaTicker".to_owned(),
                "openfigi".to_owned(),
            ])
            .await
            .unwrap(),
        serde_json::json!([{
            "ticker": "AAPL",
            "permaTicker": "AAPL",
            "openfigi": "BBG000B9XRY4"
        }])
    );
    let request = server.received_requests().await.unwrap().pop().unwrap();
    assert_eq!(
        request
            .url
            .query_pairs()
            .filter(|(name, _)| name == "columns")
            .collect::<Vec<_>>(),
        vec![("columns".into(), "ticker,permaTicker,openfigi".into())]
    );
}

#[tokio::test]
async fn ticker_metadata_preserves_vendor_supplied_route_not_found_results() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/tiingo/daily/meta"))
        .and(query_param("columns", "ticker"))
        .respond_with(ResponseTemplate::new(404).set_body_string("not available"))
        .expect(1)
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    let error = client
        .get_ticker_metadata(&["ticker".to_owned()])
        .await
        .unwrap_err();

    assert!(matches!(error, TiingoError::NotFound { .. }));
}

/// Return every request as its path and sorted query pairs, in arrival order.
async fn recorded_requests(server: &MockServer) -> Vec<(String, Vec<(String, String)>)> {
    server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .map(|request| {
            let mut query = request
                .url
                .query_pairs()
                .map(|(name, value)| (name.into_owned(), value.into_owned()))
                .collect::<Vec<_>>();
            query.sort_unstable();
            (request.url.path().to_owned(), query)
        })
        .collect()
}

fn pairs(values: &[(&str, &str)]) -> Vec<(String, String)> {
    values
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[tokio::test]
async fn forex_feed_choice_is_sent_only_when_supplied() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();
    let tickers = ["EURUSD".to_owned(), "gbpusd".to_owned()];

    let mut expected = Vec::new();
    for legacy in [None, Some(false), Some(true)] {
        client
            .get_forex_quote_with_options("eurusd", legacy)
            .await
            .unwrap();
        client
            .get_forex_quotes_with_options(&tickers, legacy)
            .await
            .unwrap();
        client
            .get_forex_prices_with_options("eurusd", DateRange::default(), None, legacy)
            .await
            .unwrap();
        let text = legacy.map(|value| value.to_string());
        let mut quote = Vec::new();
        let mut quotes = vec![("tickers", "eurusd,gbpusd")];
        if let Some(text) = &text {
            quote.push(("legacy", text.as_str()));
            quotes.insert(0, ("legacy", text.as_str()));
        }
        expected.extend([
            ("/tiingo/fx/eurusd/top".to_owned(), pairs(&quote)),
            ("/tiingo/fx/top".to_owned(), pairs(&quotes)),
            ("/tiingo/fx/eurusd/prices".to_owned(), pairs(&quote)),
        ]);
    }

    assert_eq!(recorded_requests(&server).await, expected);
}

#[tokio::test]
async fn forex_metadata_filters_the_catalog_locally() {
    let server = MockServer::start().await;
    let catalog = serde_json::json!([
        {"ticker":"eurusd","baseCurrency":"eur","quoteCurrency":"usd","name":"EUR/USD","description":"EUR/USD"},
        {"ticker":"usdzmw","baseCurrency":"usd","quoteCurrency":"zmw","name":"USD/ZMW","description":"USD/ZMW"},
        {"ticker":"xauusd","baseCurrency":"xau","quoteCurrency":"usd","name":"XAU/USD","description":"XAU/USD"}
    ]);
    Mock::given(method("GET"))
        .and(path("/tiingo/fx"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&catalog))
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    assert_eq!(client.get_forex_metadata(None).await.unwrap(), catalog);
    let wanted = [
        " XAUUSD ".to_owned(),
        "eurusd".to_owned(),
        "zzzzzz".to_owned(),
    ];
    assert_eq!(
        client.get_forex_metadata(Some(&wanted)).await.unwrap(),
        serde_json::json!([catalog[0], catalog[2]])
    );
    for invalid in [vec![], vec!["eur/usd".to_owned()]] {
        assert!(matches!(
            client.get_forex_metadata(Some(&invalid)).await,
            Err(TiingoError::Validation(_))
        ));
    }

    assert_eq!(
        recorded_requests(&server).await,
        vec![("/tiingo/fx".to_owned(), vec![]); 2],
        "the ticker filter must stay local"
    );
}

#[tokio::test]
async fn forex_metadata_reports_an_unexpected_catalog_shape() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();

    assert!(matches!(
        client
            .get_forex_metadata(Some(&["eurusd".to_owned()]))
            .await,
        Err(TiingoError::Decode { .. })
    ));
}

#[tokio::test]
async fn iex_snapshot_columns_apply_to_both_routes_and_reject_invalid_lists() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
        .mount(&server)
        .await;
    let client = TiingoClient::new(test_config(Url::parse(&server.uri()).unwrap())).unwrap();
    let columns = ["ticker".to_owned(), "tngoLast".to_owned()];

    for tickers in [None, Some(["AAPL".to_owned()].as_slice())] {
        client
            .get_iex_market_snapshot_with_options(tickers, Some(&columns))
            .await
            .unwrap();
    }
    for invalid in [
        vec![],
        vec!["ticker,tngoLast".to_owned()],
        vec!["ticker".to_owned(); 33],
    ] {
        assert!(matches!(
            client
                .get_iex_market_snapshot_with_options(None, Some(&invalid))
                .await,
            Err(TiingoError::Validation(_))
        ));
    }

    let query = pairs(&[("columns", "ticker,tngoLast")]);
    assert_eq!(
        recorded_requests(&server).await,
        vec![
            ("/iex".to_owned(), query.clone()),
            ("/iex/aapl".to_owned(), query)
        ]
    );
}

fn supported_tickers_client(server: &MockServer, max_response_bytes: usize) -> TiingoClient {
    let mut config = test_config(Url::parse("http://127.0.0.1:1").unwrap());
    config.max_response_bytes = max_response_bytes;
    TiingoClient::new(config)
        .unwrap()
        .with_supported_tickers_url(
            Url::parse(&format!("{}/supported_tickers.zip", server.uri())).unwrap(),
        )
}

async fn mount_supported_tickers(server: &MockServer, archive: Vec<u8>) {
    Mock::given(method("GET"))
        .and(path("/supported_tickers.zip"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(archive))
        .mount(server)
        .await;
}

#[test]
fn supported_tickers_use_the_one_fixed_public_address() {
    assert_eq!(
        SUPPORTED_TICKERS_URL,
        "https://apimedia.tiingo.com/docs/tiingo/daily/supported_tickers.zip"
    );
}

#[tokio::test]
async fn supported_tickers_filter_and_page_without_sending_the_api_key() {
    let server = MockServer::start().await;
    mount_supported_tickers(
        &server,
        supported_tickers::archive("supported_tickers.csv", supported_tickers::CSV.as_bytes()),
    )
    .await;
    let client = supported_tickers_client(&server, MAX_RESPONSE_BYTES);
    let text = |value: &str| Some(value.to_owned());

    for (query, total, tickers) in [
        (
            SupportedTickersQuery::default(),
            5,
            vec!["000001", "AAPL", "AAPLX", "AAPU", "MSFT"],
        ),
        (
            SupportedTickersQuery {
                exchange: text("nasdaq"),
                asset_type: text("stock"),
                price_currency: text("usd"),
                ..Default::default()
            },
            2,
            vec!["AAPL", "MSFT"],
        ),
        (
            SupportedTickersQuery {
                asset_type: text("Mutual Fund"),
                ..Default::default()
            },
            1,
            vec!["AAPLX"],
        ),
        (
            SupportedTickersQuery {
                ticker_prefix: text(" aap "),
                limit: Some(1),
                offset: Some(2),
                ..Default::default()
            },
            3,
            vec!["AAPU"],
        ),
        (
            SupportedTickersQuery {
                exchange: text("NAS"),
                ..Default::default()
            },
            0,
            vec![],
        ),
        (
            SupportedTickersQuery {
                offset: Some(5),
                ..Default::default()
            },
            5,
            vec![],
        ),
    ] {
        let limit = query.limit.unwrap_or(100);
        let offset = query.offset.unwrap_or(0);
        let result = client.get_supported_tickers(&query).await.unwrap();
        assert_eq!(result["totalMatches"], total, "{query:?}");
        assert_eq!(result["limit"], limit, "{query:?}");
        assert_eq!(result["offset"], offset, "{query:?}");
        assert_eq!(
            result["tickers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["ticker"].as_str().unwrap())
                .collect::<Vec<_>>(),
            tickers,
            "{query:?}"
        );
    }

    let fund = client
        .get_supported_tickers(&SupportedTickersQuery {
            ticker_prefix: text("AAPLX"),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        fund["tickers"][0],
        serde_json::json!({
            "ticker": "AAPLX",
            "exchange": "NMFQS",
            "assetType": "Mutual Fund",
            "priceCurrency": "USD",
            "startDate": null,
            "endDate": null
        })
    );

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 7);
    for request in requests {
        assert!(request.url.query().is_none());
        assert!(!request.headers.contains_key("authorization"));
        assert!(!format!("{request:?}").contains("test-key"));
    }
}

#[tokio::test]
async fn supported_tickers_work_without_an_api_key() {
    let server = MockServer::start().await;
    mount_supported_tickers(
        &server,
        supported_tickers::archive("supported_tickers.csv", supported_tickers::CSV.as_bytes()),
    )
    .await;
    let mut config = test_config(Url::parse("http://127.0.0.1:1").unwrap());
    config.api_key = None;
    let client = TiingoClient::new(config)
        .unwrap()
        .with_supported_tickers_url(
            Url::parse(&format!("{}/supported_tickers.zip", server.uri())).unwrap(),
        );

    let result = client
        .get_supported_tickers(&SupportedTickersQuery::default())
        .await
        .unwrap();
    assert_eq!(result["totalMatches"], 5);
}

#[tokio::test]
async fn supported_tickers_reject_blank_filters_and_bad_limits_locally() {
    let server = MockServer::start().await;
    let client = supported_tickers_client(&server, MAX_RESPONSE_BYTES);
    let blank = Some(" ".to_owned());
    for query in [
        SupportedTickersQuery {
            exchange: blank.clone(),
            ..Default::default()
        },
        SupportedTickersQuery {
            asset_type: blank.clone(),
            ..Default::default()
        },
        SupportedTickersQuery {
            price_currency: blank.clone(),
            ..Default::default()
        },
        SupportedTickersQuery {
            ticker_prefix: blank,
            ..Default::default()
        },
        SupportedTickersQuery {
            limit: Some(0),
            ..Default::default()
        },
        SupportedTickersQuery {
            limit: Some(1001),
            ..Default::default()
        },
    ] {
        assert!(
            matches!(
                client.get_supported_tickers(&query).await,
                Err(TiingoError::Validation(_))
            ),
            "{query:?}"
        );
    }
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn supported_tickers_bound_the_download_and_the_unpacked_file() {
    const LIMIT: usize = 4096;
    let csv = format!("{}{}", supported_tickers::CSV, "\n".repeat(LIMIT));
    let small_archive = supported_tickers::archive("supported_tickers.csv", csv.as_bytes());
    assert!(small_archive.len() < LIMIT && csv.len() > LIMIT);

    for body in [vec![b'x'; LIMIT + 1], small_archive] {
        let server = MockServer::start().await;
        mount_supported_tickers(&server, body).await;
        let error = supported_tickers_client(&server, LIMIT)
            .get_supported_tickers(&SupportedTickersQuery::default())
            .await
            .unwrap_err();
        assert!(
            matches!(error, TiingoError::ResponseTooLarge { limit: LIMIT, .. }),
            "{error:?}"
        );
    }
}

#[tokio::test]
async fn supported_tickers_report_an_unreadable_archive() {
    let valid = supported_tickers::CSV.as_bytes();
    let mut damaged = supported_tickers::archive("supported_tickers.csv", valid);
    let middle = 60;
    damaged[middle] ^= 0xff;
    for body in [
        b"not a zip archive".to_vec(),
        supported_tickers::archive("another.csv", valid),
        supported_tickers::archive("supported_tickers.csv", b"ticker,exchange\nAAPL,NASDAQ\n"),
        supported_tickers::archive("supported_tickers.csv", &[valid, b"BAD,ROW\n"].concat()),
        damaged,
    ] {
        let server = MockServer::start().await;
        mount_supported_tickers(&server, body).await;
        let error = supported_tickers_client(&server, MAX_RESPONSE_BYTES)
            .get_supported_tickers(&SupportedTickersQuery::default())
            .await
            .unwrap_err();
        assert!(matches!(error, TiingoError::Decode { .. }), "{error:?}");
    }
}

#[tokio::test]
async fn supported_tickers_never_follow_a_redirect_and_keep_error_text_readable() {
    let elsewhere = MockServer::start().await;
    for (status, body) in [(302, ""), (418, "short and stout")] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(status)
                    .insert_header("location", elsewhere.uri().as_str())
                    .set_body_string(body),
            )
            .expect(1)
            .mount(&server)
            .await;
        let error = supported_tickers_client(&server, MAX_RESPONSE_BYTES)
            .get_supported_tickers(&SupportedTickersQuery::default())
            .await
            .unwrap_err();
        let TiingoError::Upstream {
            status: actual,
            detail,
            ..
        } = error
        else {
            panic!("expected an upstream error, got {error:?}");
        };
        assert_eq!((actual, detail.as_str()), (status, body));
    }
    assert!(elsewhere.received_requests().await.unwrap().is_empty());
}
