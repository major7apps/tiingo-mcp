#[allow(dead_code)]
#[path = "support/live_cases.rs"]
mod live_cases;
use live_cases::{
    BULK_NEWS_FILE, FOREX_CATALOG_ROW, MarketPollOutcome, ResponseShape, classify_market_poll,
    classify_market_poll_for_service,
};

use std::{
    future::Future,
    time::{Duration, Instant},
};

use chrono::{Duration as ChronoDuration, NaiveDate, Utc};
use serde_json::Value;
use tiingo_mcp::{
    client::{
        TiingoClient,
        query::{DateRange, IntradayResample, NewsQuery, SupportedTickersQuery},
    },
    error::TiingoError,
    websocket::{
        protocol::Service,
        registry::{MarketDataRegistry, StartRequest, SubscriptionStatus},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LiveOutcome {
    Success,
    Entitlement,
    AcknowledgedNoData,
}

#[derive(Debug, Eq, PartialEq)]
struct LatencyDistribution {
    count: usize,
    min: Duration,
    p50: Duration,
    p95: Duration,
    max: Duration,
}

fn latency_distribution(samples: &[Duration]) -> LatencyDistribution {
    assert!(!samples.is_empty());
    let mut samples = samples.to_vec();
    samples.sort_unstable();
    let count = samples.len();
    LatencyDistribution {
        count,
        min: samples[0],
        p50: samples[count / 2],
        p95: samples[(count * 95).div_ceil(100) - 1],
        max: *samples.last().unwrap(),
    }
}

fn report_latency_distribution(capability: &str, operation: &str, samples: &[Duration]) {
    let summary = latency_distribution(samples);
    let LatencyDistribution {
        count,
        min,
        p50,
        p95,
        max,
    } = summary;
    println!(
        "LIVE {capability}: operation={operation}, latency count={count}, min={min:?}, p50={p50:?}, p95={p95:?}, max={max:?}"
    );
}

async fn classify(
    capability: &str,
    expected_shape: ResponseShape,
    request: impl Future<Output = Result<Value, TiingoError>>,
) -> anyhow::Result<LiveOutcome> {
    match request.await {
        Ok(value) => {
            anyhow::ensure!(
                expected_shape.matches(&value),
                "LIVE {capability}: success response was not a representative {expected_shape:?}"
            );
            println!("LIVE {capability}: success");
            Ok(LiveOutcome::Success)
        }
        Err(TiingoError::Entitlement { .. }) => {
            println!("LIVE {capability}: entitlement (HTTP 403)");
            Ok(LiveOutcome::Entitlement)
        }
        Err(error) => Err(anyhow::anyhow!("LIVE {capability}: {error}")),
    }
}

async fn classify_samples<F, Fut>(
    capability: &str,
    expected_shape: ResponseShape,
    mut request: F,
) -> anyhow::Result<LiveOutcome>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<Value, TiingoError>>,
{
    const SAMPLES: usize = 3;

    let mut latencies = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let started = Instant::now();
        let outcome = classify(capability, expected_shape, request()).await?;
        if outcome == LiveOutcome::Entitlement {
            return Ok(outcome);
        }
        latencies.push(started.elapsed());
    }
    report_latency_distribution(capability, "request", &latencies);
    Ok(LiveOutcome::Success)
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn short_range() -> DateRange {
    DateRange {
        start_date: Some(date(2024, 1, 2)),
        end_date: Some(date(2024, 1, 5)),
    }
}

fn corporate_action_range() -> DateRange {
    DateRange {
        start_date: Some(date(2023, 1, 1)),
        end_date: Some(date(2024, 12, 31)),
    }
}

fn recent_intraday_range() -> DateRange {
    let end_date = Utc::now().date_naive();
    DateRange {
        start_date: Some(end_date - ChronoDuration::days(7)),
        end_date: Some(end_date),
    }
}

fn require_live_api_key() -> anyhow::Result<()> {
    anyhow::ensure!(
        std::env::var("TIINGO_API_KEY")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .is_some(),
        "TIINGO_API_KEY must be set to a non-empty value when an ignored live smoke is selected"
    );
    Ok(())
}

/// Measure default-level acknowledgement, poll classification, and cleanup over three samples.
async fn live_market_data_lifecycle(
    capability: &str,
    service: Service,
    symbol: &str,
) -> anyhow::Result<LiveOutcome> {
    require_live_api_key()?;
    let api_key = std::env::var("TIINGO_API_KEY")?;
    let registry = MarketDataRegistry::new(Some(api_key));
    const SAMPLES: usize = 3;
    let mut start_latencies = Vec::with_capacity(SAMPLES);
    let mut poll_latencies = Vec::with_capacity(SAMPLES);
    let mut stop_latencies = Vec::with_capacity(SAMPLES);
    let mut delivery_samples = 0;

    for _ in 0..SAMPLES {
        let started_at = Instant::now();
        let start = tokio::time::timeout(
            Duration::from_secs(10),
            registry.start(StartRequest {
                service,
                symbols: vec![symbol.to_owned()],
                threshold_level: None,
                confirm_iex_market_data_agreement: false,
            }),
        )
        .await;
        start_latencies.push(started_at.elapsed());
        let subscription_id = match start {
            Ok(Ok(result)) => {
                if result.state != SubscriptionStatus::Active {
                    registry.shutdown().await;
                    anyhow::bail!("LIVE {capability}: start did not become active");
                }
                result.id
            }
            Ok(Err(TiingoError::Entitlement { .. })) => {
                registry.shutdown().await;
                println!("LIVE {capability}: entitlement (HTTP 403)");
                return Ok(LiveOutcome::Entitlement);
            }
            Ok(Err(error)) => {
                registry.shutdown().await;
                return Err(anyhow::anyhow!("LIVE {capability}: {error}"));
            }
            Err(error) => {
                registry.shutdown().await;
                return Err(anyhow::anyhow!(
                    "LIVE {capability}: initial acknowledgement exceeded the finite timeout: {error}"
                ));
            }
        };

        let poll_started_at = Instant::now();
        let poll = tokio::time::timeout(
            Duration::from_secs(6),
            registry.poll_with_bounds(&subscription_id, 0, 1, Duration::from_secs(5)),
        )
        .await;
        poll_latencies.push(poll_started_at.elapsed());

        let stop_started_at = Instant::now();
        let stop =
            tokio::time::timeout(Duration::from_secs(6), registry.stop(&subscription_id)).await;
        stop_latencies.push(stop_started_at.elapsed());

        let poll = match poll {
            Ok(Ok(poll)) => poll,
            Ok(Err(error)) => {
                registry.shutdown().await;
                return Err(anyhow::anyhow!("LIVE {capability}: {error}"));
            }
            Err(error) => {
                registry.shutdown().await;
                return Err(anyhow::anyhow!(
                    "LIVE {capability}: poll timed out: {error}"
                ));
            }
        };
        let poll_outcome = classify_market_poll_for_service(&poll, service, &[symbol]);
        match stop {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => {
                registry.shutdown().await;
                return Err(anyhow::anyhow!("LIVE {capability}: stop failed: {error}"));
            }
            Err(error) => {
                registry.shutdown().await;
                return Err(anyhow::anyhow!(
                    "LIVE {capability}: stop timed out: {error}"
                ));
            }
        }
        let poll_outcome = match poll_outcome {
            Ok(outcome) => outcome,
            Err(error) => {
                registry.shutdown().await;
                return Err(error);
            }
        };
        match poll_outcome {
            MarketPollOutcome::Entitlement => {
                registry.shutdown().await;
                println!(
                    "LIVE {capability}: entitlement after activation (HTTP 403); remaining samples skipped"
                );
                return Ok(LiveOutcome::Entitlement);
            }
            MarketPollOutcome::Delivery => delivery_samples += 1,
            MarketPollOutcome::AcknowledgedNoData => {
                println!(
                    "LIVE {capability}: acknowledged active subscription; no market data delivered in bounded poll"
                );
            }
        }
    }
    registry.shutdown().await;

    report_latency_distribution(capability, "start", &start_latencies);
    report_latency_distribution(capability, "poll", &poll_latencies);
    report_latency_distribution(capability, "stop", &stop_latencies);
    println!("LIVE {capability}: delivery_samples={delivery_samples}/{SAMPLES}");
    Ok(if delivery_samples == 0 {
        LiveOutcome::AcknowledgedNoData
    } else {
        LiveOutcome::Success
    })
}

/// Run the shared bounded IEX/AAPL lifecycle smoke with explicit live credentials.
async fn live_iex_level_six_single_ticker_websocket_run() -> anyhow::Result<()> {
    live_market_data_lifecycle("IEX level-6 WebSocket", Service::Iex, "AAPL").await?;
    Ok(())
}

/// Run the shared bounded consolidated/AAPL lifecycle smoke with explicit live credentials.
async fn live_consolidated_level_six_single_ticker_websocket_run() -> anyhow::Result<()> {
    live_market_data_lifecycle(
        "consolidated level-6 WebSocket",
        Service::Consolidated,
        "AAPL",
    )
    .await?;
    Ok(())
}

/// Run the shared bounded crypto trade lifecycle smoke with explicit live credentials.
async fn live_crypto_single_pair_websocket_run() -> anyhow::Result<()> {
    live_market_data_lifecycle("crypto level-5 WebSocket", Service::Crypto, "btcusd").await?;
    Ok(())
}

/// Run the shared bounded forex quote lifecycle smoke with explicit live credentials.
async fn live_forex_single_pair_websocket_run() -> anyhow::Result<()> {
    live_market_data_lifecycle("forex level-4 WebSocket", Service::Forex, "eurusd").await?;
    Ok(())
}

/// Validate one consolidated snapshot and its bounded historical bars.
async fn live_consolidated_equity_single_ticker_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;

    if classify(
        "consolidated equity snapshot",
        ResponseShape::EquitySnapshot {
            ticker: "AAPL",
            price_fields: &["tngoLast", "lqRefPrice", "prevClose", "open", "high", "low"],
        },
        client.get_equity_realtime_snapshot(Some("AAPL")),
    )
    .await?
        == LiveOutcome::Entitlement
    {
        println!("LIVE: history skipped because the snapshot returned HTTP 403");
        return Ok(());
    }
    let columns = [
        "date".to_owned(),
        "open".to_owned(),
        "high".to_owned(),
        "low".to_owned(),
        "close".to_owned(),
        "volume".to_owned(),
    ];
    classify(
        "consolidated equity intraday prices",
        ResponseShape::IntradayBar,
        client.get_equity_intraday_prices(
            "AAPL",
            recent_intraday_range(),
            Some(IntradayResample::OneHour),
            None,
            None,
            Some(&columns),
        ),
    )
    .await?;

    Ok(())
}

/// Validate one BOATS snapshot and history, recording a skipped dependency after entitlement denial.
async fn live_boats_single_ticker_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;

    if classify(
        "BOATS snapshot",
        ResponseShape::EquitySnapshot {
            ticker: "AAPL",
            price_fields: &[
                "last",
                "tngoLast",
                "mid",
                "bidPrice",
                "askPrice",
                "prevClose",
            ],
        },
        client.get_boats_snapshot(Some("AAPL")),
    )
    .await?
        == LiveOutcome::Entitlement
    {
        println!("LIVE: history skipped because the snapshot returned HTTP 403");
        return Ok(());
    }
    let columns = [
        "date".to_owned(),
        "open".to_owned(),
        "high".to_owned(),
        "low".to_owned(),
        "close".to_owned(),
        "volume".to_owned(),
    ];
    classify(
        "BOATS prices",
        ResponseShape::IntradayBar,
        client.get_boats_prices(
            "AAPL",
            recent_intraday_range(),
            Some(IntradayResample::OneHour),
            None,
            Some(&columns),
        ),
    )
    .await?;

    Ok(())
}

/// Validate fund metadata and fees, recording a skipped metrics call after entitlement denial.
async fn live_fund_fees_single_ticker_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;

    if classify_samples("fund metadata", ResponseShape::FundMetadata, || {
        client.get_fund_metadata("VFIAX")
    })
    .await?
        == LiveOutcome::Entitlement
    {
        println!("LIVE fund fee metrics: skipped because metadata returned HTTP 403");
        return Ok(());
    }
    classify_samples("fund fee metrics", ResponseShape::FundMetrics, || {
        client.get_fund_fee_metrics("VFIAX")
    })
    .await?;

    Ok(())
}

/// Validate three bounded search samples or an explicitly classified entitlement response.
async fn live_search_early_beta_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;

    classify_samples("Tiingo asset search", ResponseShape::SearchAsset, || {
        client.search_tiingo_assets("AAPL")
    })
    .await?;

    Ok(())
}

/// Validate a fixed yield-pool history with bounded repeat sampling.
async fn live_crypto_yield_metrics_single_pool_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;
    let range = DateRange {
        start_date: Some(date(2024, 1, 1)),
        end_date: Some(date(2024, 1, 2)),
    };

    classify_samples(
        "crypto yield pool metrics",
        ResponseShape::YieldMetric,
        || {
            client.get_crypto_yield_metrics(
                "aavev2_usdc",
                range,
                Some(IntradayResample::FiveMinutes),
            )
        },
    )
    .await?;

    Ok(())
}

/// Validate repeated quotes for one explicit currency pair.
async fn live_forex_quotes_single_pair_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;
    let pairs = vec!["eurusd".to_owned()];

    classify_samples(
        "batch forex quote",
        ResponseShape::ForexQuote { ticker: "eurusd" },
        || client.get_forex_quotes(&pairs),
    )
    .await?;

    Ok(())
}

/// Validate distribution samples for one exact ex-date without an unfiltered market call.
async fn live_distributions_by_ex_date_tiny_filter_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;

    classify_samples(
        "distributions by exact ex-date",
        ResponseShape::Dividend { ticker: "AAPL" },
        || client.get_distributions_by_ex_date(Some(date(2024, 2, 9))),
    )
    .await?;

    Ok(())
}

/// Validate split samples for one exact ex-date without an unfiltered market call.
async fn live_splits_by_ex_date_tiny_filter_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;

    classify_samples(
        "splits by exact ex-date",
        ResponseShape::Split { ticker: "NVDA" },
        || client.get_splits_by_ex_date(Some(date(2024, 6, 10))),
    )
    .await?;

    Ok(())
}

/// Validate the credential test route with the configured key.
async fn live_connection_check_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;

    classify_samples("connection check", ResponseShape::ConnectionCheck, || {
        client.check_tiingo_connection()
    })
    .await?;

    Ok(())
}

/// Download the public ticker list once and validate one exchange and prefix.
async fn live_supported_tickers_single_prefix_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;

    classify(
        "supported tickers",
        ResponseShape::SupportedTickers { ticker: "AAPL" },
        client.get_supported_tickers(&SupportedTickersQuery {
            exchange: Some("NASDAQ".to_owned()),
            ticker_prefix: Some("AAPL".to_owned()),
            ..SupportedTickersQuery::default()
        }),
    )
    .await?;

    Ok(())
}

/// Validate one locally filtered row of the forex and metals catalog.
async fn live_forex_metadata_single_pair_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;
    let pairs = ["eurusd".to_owned()];

    classify_samples("forex metadata", FOREX_CATALOG_ROW, || {
        client.get_forex_metadata(Some(&pairs))
    })
    .await?;

    Ok(())
}

/// Validate the deprecated crypto top-of-book route for one pair.
async fn live_crypto_top_of_book_single_pair_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;
    let pairs = ["btcusd".to_owned()];

    classify_samples(
        "crypto top of book",
        ResponseShape::CryptoQuote { ticker: "btcusd" },
        || client.get_crypto_top_of_book(&pairs, None, None),
    )
    .await?;

    Ok(())
}

/// Validate the bulk news file list, or record the entitlement response most plans get.
async fn live_news_bulk_files_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;

    classify(
        "bulk news files",
        BULK_NEWS_FILE,
        client.get_news_bulk_files(),
    )
    .await?;

    Ok(())
}

/// Validate each added optional input once, always with a filter.
async fn live_rest_parity_inputs_run() -> anyhow::Result<()> {
    require_live_api_key()?;
    let client = TiingoClient::from_env()?;
    let pairs = ["eurusd".to_owned()];
    let forex = ResponseShape::ForexQuote { ticker: "eurusd" };
    let by_exchange = ResponseShape::RequiredRows {
        identity: Some(("ticker", "btcusd")),
        strings: &[],
        numbers: &[],
        objects: &["exchangeData"],
    };
    let stocks = ["AAPL".to_owned()];
    let columns = ["ticker".to_owned(), "tngoLast".to_owned()];

    classify(
        "legacy forex quote",
        forex,
        client.get_forex_quote_with_options("eurusd", Some(true)),
    )
    .await?;
    classify(
        "legacy batch forex quote",
        forex,
        client.get_forex_quotes_with_options(&pairs, Some(true)),
    )
    .await?;
    classify(
        "legacy forex prices",
        ResponseShape::PriceBar,
        client.get_forex_prices_with_options(
            "eurusd",
            short_range(),
            Some(IntradayResample::OneHour),
            Some(true),
        ),
    )
    .await?;
    classify(
        "crypto quote by exchange",
        by_exchange,
        client.get_crypto_quote_with_options(Some("btcusd"), None, None, Some(true)),
    )
    .await?;
    classify(
        "crypto prices by exchange",
        by_exchange,
        client.get_crypto_prices_with_options(
            "btcusd",
            short_range(),
            Some(IntradayResample::OneHour),
            None,
            Some(true),
        ),
    )
    .await?;
    classify(
        "ISIN search",
        ResponseShape::SearchAsset,
        client.search_tiingo_assets_with_options(None, Some("US0378331005"), None, None, None),
    )
    .await?;
    classify(
        "IEX snapshot with two columns",
        ResponseShape::EquitySnapshot {
            ticker: "AAPL",
            price_fields: &["tngoLast"],
        },
        client.get_iex_market_snapshot_with_options(Some(&stocks), Some(&columns)),
    )
    .await?;

    Ok(())
}

/// Validate representative filtered REST families and classify entitlement responses.
async fn live_read_only_tiingo_capabilities_run() -> anyhow::Result<()> {
    anyhow::ensure!(
        std::env::var("TIINGO_API_KEY")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .is_some(),
        "TIINGO_API_KEY must be set to a non-empty value when the ignored live smoke is selected"
    );

    let client = TiingoClient::from_env()?;

    let metadata_outcome = classify(
        "stock metadata",
        ResponseShape::StockMetadata,
        client.get_stock_metadata("AAPL"),
    )
    .await?;
    anyhow::ensure!(
        metadata_outcome == LiveOutcome::Success,
        "stock metadata requires baseline access"
    );

    let eod_outcome = classify(
        "short stock EOD range",
        ResponseShape::IntradayBar,
        client.get_stock_prices("AAPL", short_range(), None),
    )
    .await?;
    anyhow::ensure!(
        eod_outcome == LiveOutcome::Success,
        "short stock EOD range requires baseline access"
    );

    classify(
        "forex pair",
        ResponseShape::ForexQuote { ticker: "eurusd" },
        client.get_forex_quote("eurusd"),
    )
    .await?;
    classify(
        "filtered crypto quote",
        ResponseShape::CryptoQuote { ticker: "btcusd" },
        client.get_crypto_quote(Some("btcusd")),
    )
    .await?;
    classify(
        "filtered news",
        ResponseShape::NewsArticle,
        client.get_news(NewsQuery {
            tickers: Some("AAPL".to_owned()),
            limit: Some(1),
            ..NewsQuery::default()
        }),
    )
    .await?;
    classify(
        "fundamentals definitions",
        ResponseShape::FundamentalsDefinition,
        client.get_fundamentals_definitions(),
    )
    .await?;
    classify(
        "corporate-action dividends",
        ResponseShape::Dividend { ticker: "AAPL" },
        client.get_dividends("AAPL", corporate_action_range()),
    )
    .await?;

    Ok(())
}

#[tokio::test]
async fn empty_success_is_not_live_capability_evidence() {
    let error = classify(
        "empty example",
        ResponseShape::IntradayBar,
        std::future::ready(Ok(serde_json::json!([]))),
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("not a representative"));
}

#[tokio::test]
async fn wrong_family_object_is_not_live_capability_evidence() {
    let error = classify(
        "forex pair",
        ResponseShape::ForexQuote { ticker: "eurusd" },
        std::future::ready(Ok(serde_json::json!([{"error": "wrong route"}]))),
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("not a representative"));
}

#[test]
fn family_specific_live_shapes_require_identity_and_stable_fields() {
    let forex = ResponseShape::ForexQuote { ticker: "eurusd" };
    assert!(forex.matches(&serde_json::json!([{
        "ticker": "eurusd",
        "midPrice": 1.08
    }])));
    assert!(!forex.matches(&serde_json::json!([{
        "ticker": "gbpusd",
        "midPrice": 1.27
    }])));
    assert!(!forex.matches(&serde_json::json!([{"ticker": "eurusd"}])));

    let crypto = ResponseShape::CryptoQuote { ticker: "btcusd" };
    assert!(crypto.matches(&serde_json::json!([{
        "ticker": "btcusd",
        "priceData": [{"close": 64000.0}]
    }])));
    assert!(!crypto.matches(&serde_json::json!([{
        "ticker": "ethusd",
        "priceData": [{"close": 3200.0}]
    }])));
    assert!(!crypto.matches(&serde_json::json!([{"ticker": "btcusd"}])));

    let news = ResponseShape::NewsArticle;
    assert!(news.matches(&serde_json::json!([{
        "id": 42,
        "title": "Apple reports results",
        "publishedDate": "2026-08-24T12:00:00Z"
    }])));
    assert!(!news.matches(&serde_json::json!([{
        "title": "Missing article identity",
        "publishedDate": "2026-08-24T12:00:00Z"
    }])));
    assert!(!news.matches(&serde_json::json!([{
        "id": 42,
        "title": "Missing article date"
    }])));

    let fundamentals = ResponseShape::FundamentalsDefinition;
    assert!(fundamentals.matches(&serde_json::json!([{
        "dataCode": "revenue",
        "description": "Total revenue"
    }])));
    assert!(!fundamentals.matches(&serde_json::json!([{
        "description": "Missing definition discriminator"
    }])));

    let dividend = ResponseShape::Dividend { ticker: "AAPL" };
    assert!(dividend.matches(&serde_json::json!([{
        "ticker": "AAPL",
        "exDate": "2024-11-08",
        "distribution": 0.25
    }])));
    assert!(!dividend.matches(&serde_json::json!([{
        "ticker": "MSFT",
        "exDate": "2024-11-08",
        "distribution": 0.25
    }])));
    assert!(!dividend.matches(&serde_json::json!([{
        "ticker": "AAPL",
        "exDate": "2024-11-08"
    }])));

    let equity_snapshot = ResponseShape::EquitySnapshot {
        ticker: "AAPL",
        price_fields: &["tngoLast", "prevClose"],
    };
    assert!(equity_snapshot.matches(&serde_json::json!([{
        "ticker": "AAPL",
        "tngoLast": 227.16
    }])));
    assert!(!equity_snapshot.matches(&serde_json::json!([{
        "ticker": "MSFT",
        "tngoLast": 227.16
    }])));
    assert!(!equity_snapshot.matches(&serde_json::json!([{
        "ticker": "AAPL",
        "timestamp": "2026-08-25T14:30:00Z"
    }])));

    let intraday_bar = ResponseShape::IntradayBar;
    assert!(intraday_bar.matches(&serde_json::json!([{
        "date": "2026-08-25T14:00:00Z",
        "open": 226.0,
        "high": 228.0,
        "low": 225.5,
        "close": 227.16
        ,"volume": 42000
    }])));
    assert!(!intraday_bar.matches(&serde_json::json!([{
        "date": "2026-08-25T14:00:00Z",
        "close": 227.16
    }])));
    assert!(!intraday_bar.matches(&serde_json::json!([{
        "date": "2026-08-25T14:00:00Z",
        "open": 226.0,
        "high": 225.0,
        "low": 225.5,
        "close": 227.16,
        "volume": 42000
    }])));
}

#[test]
fn live_intraday_history_range_is_explicit_recent_and_bounded() {
    let range = recent_intraday_range();
    let start = range.start_date.expect("live range must have a start date");
    let end = range.end_date.expect("live range must have an end date");

    assert_eq!(end - start, ChronoDuration::days(7));
    assert!(end <= Utc::now().date_naive());
}

#[test]
fn latency_distribution_uses_count_min_p50_p95_and_max() {
    let summary = latency_distribution(&[
        Duration::from_millis(50),
        Duration::from_millis(10),
        Duration::from_millis(30),
    ]);

    assert_eq!(summary.count, 3);
    assert_eq!(summary.min, Duration::from_millis(10));
    assert_eq!(summary.p50, Duration::from_millis(30));
    assert_eq!(summary.p95, Duration::from_millis(50));
    assert_eq!(summary.max, Duration::from_millis(50));
}

#[test]
fn post_activation_entitlement_is_not_live_websocket_success() {
    let poll = tiingo_mcp::websocket::registry::PollResult {
        id: "local-test-id".to_owned(),
        state: SubscriptionStatus::Failed,
        terminal_error: Some(tiingo_mcp::websocket::registry::TerminalErrorKind::Entitlement),
        events: vec![],
    };
    assert_eq!(
        classify_market_poll(&poll).unwrap(),
        MarketPollOutcome::Entitlement
    );
}

#[test]
fn specialized_live_families_require_their_documented_identity_and_fields() {
    for (shape, wrong, valid) in [
        (
            ResponseShape::FundMetadata,
            serde_json::json!({"ticker":"AAPL","name":"Apple"}),
            serde_json::json!({"ticker":"VFIAX","name":"Vanguard 500 Index Fund"}),
        ),
        (
            ResponseShape::FundMetrics,
            serde_json::json!([{"ticker":"VFIAX"}]),
            serde_json::json!([{"prospectusDate":"2024-01-01","netExpense":0.0004}]),
        ),
        (
            ResponseShape::SearchAsset,
            serde_json::json!([{"ticker":"AAPL"}]),
            serde_json::json!([{"ticker":"AAPL","name":"Apple","assetType":"Stock","isActive":true}]),
        ),
        (
            ResponseShape::YieldMetric,
            serde_json::json!([{"date":"2024-01-01","close":1.0}]),
            serde_json::json!([{"date":"2024-01-01T00:00:00Z","closeSupplyRate":0.04}]),
        ),
        (
            ResponseShape::ConnectionCheck,
            serde_json::json!({"message":"Auth Token was not correct"}),
            serde_json::json!({"message":"You successfully sent a request"}),
        ),
        (
            ResponseShape::SupportedTickers { ticker: "AAPL" },
            serde_json::json!({"totalMatches":0,"limit":100,"offset":0,"tickers":[]}),
            serde_json::json!({"totalMatches":1,"limit":100,"offset":0,"tickers":[
                {"ticker":"AAPL","exchange":"NASDAQ","assetType":"Stock","priceCurrency":"USD",
                 "startDate":"1980-12-12","endDate":"2026-12-23"}
            ]}),
        ),
        (
            FOREX_CATALOG_ROW,
            serde_json::json!([{"ticker":"eurusd"}]),
            serde_json::json!([{"ticker":"eurusd","baseCurrency":"eur","quoteCurrency":"usd"}]),
        ),
        (
            BULK_NEWS_FILE,
            serde_json::json!([{"id":7}]),
            serde_json::json!([{"id":7,"filename":"news.json.gz","batchType":"base"}]),
        ),
    ] {
        assert!(
            !shape.matches(&wrong),
            "wrong-family data accepted for {shape:?}"
        );
        assert!(
            shape.matches(&valid),
            "documented data rejected for {shape:?}"
        );
    }
}

#[test]
fn live_websocket_poll_rejects_other_terminal_states_and_distinguishes_empty_delivery() {
    for (state, terminal_error) in [
        (
            SubscriptionStatus::Failed,
            Some(tiingo_mcp::websocket::registry::TerminalErrorKind::Authentication),
        ),
        (
            SubscriptionStatus::Failed,
            Some(tiingo_mcp::websocket::registry::TerminalErrorKind::Protocol),
        ),
        (
            SubscriptionStatus::Failed,
            Some(tiingo_mcp::websocket::registry::TerminalErrorKind::Transport),
        ),
        (SubscriptionStatus::DataGap, None),
        (SubscriptionStatus::Reconnecting, None),
        (SubscriptionStatus::Stopped, None),
        (SubscriptionStatus::Expired, None),
    ] {
        assert!(
            classify_market_poll(&tiingo_mcp::websocket::registry::PollResult {
                id: "local-test-id".into(),
                state,
                terminal_error,
                events: vec![]
            })
            .is_err()
        );
    }
    assert_eq!(
        classify_market_poll(&tiingo_mcp::websocket::registry::PollResult {
            id: "local-test-id".into(),
            state: SubscriptionStatus::Active,
            terminal_error: None,
            events: vec![]
        })
        .unwrap(),
        MarketPollOutcome::AcknowledgedNoData
    );
}

macro_rules! register_legacy_live_tests {
    ($($name:ident => $runner:ident : [$($tool:literal),*]),* $(,)?) => {
        $(
            #[tokio::test]
            #[ignore = "requires nonempty TIINGO_API_KEY and consumes live quota or bandwidth"]
            async fn $name() -> anyhow::Result<()> { $runner().await }
        )*
    };
}
live_cases::legacy_live_cases!(register_legacy_live_tests);
