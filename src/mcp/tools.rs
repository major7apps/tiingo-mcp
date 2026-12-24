use crate::{
    client::query::{
        DateRange, EodResample, IexResample, IntradayResample, NewsQuery, NewsSort,
        SupportedTickersQuery,
    },
    config::MAX_TOOL_RESULT_BYTES,
    error::TiingoError,
    websocket::{
        protocol::Service,
        registry::{StartRequest, UpdateRequest},
    },
};
use rmcp::{
    RoleServer,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, JsonObject},
    service::RequestContext,
};
use std::sync::Arc;

use super::TiingoServer;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StockMetadataArgs {
    pub ticker: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StockPricesArgs {
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<EodResample>,
    /// Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    /// Optional response field identifier, prefixed with - for descending order; omit to preserve Tiingo defaults.
    #[serde(default)]
    pub sort: Option<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BulkEodPricesArgs {
    /// Fields to return for each row, from date, ticker, open, high, low, close, volume, adjOpen, adjHigh, adjLow, adjClose, adjVolume, divCash and splitFactor. Include ticker to know which row is which. Default: all fields.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    /// Most rows to return. Default: 10,000. With all fields about 35,000 rows fit in one result, and with fewer columns more fit.
    #[serde(default)]
    #[schemars(range(min = 1))]
    pub limit: Option<u32>,
    /// Number of rows to skip. For the next page, add limit to it until it reaches totalRows. Default: 0.
    #[serde(default)]
    pub offset: Option<u32>,
}

const DEFAULT_BULK_EOD_ROWS: u32 = 10_000;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TickerMetadataArgs {
    pub columns: Vec<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SupportedTickersArgs {
    /// Exchange code to match in full, such as `NASDAQ`, `NYSE ARCA` or `NMFQS`. Letter case does not matter. Omit it for every exchange.
    #[serde(default)]
    pub exchange: Option<String>,
    /// Asset type to match in full: `Stock`, `ETF` or `Mutual Fund`. Letter case does not matter. Omit it for every type.
    #[serde(default)]
    pub asset_type: Option<String>,
    /// Price currency code to match in full, such as `USD`, `CNY`, `HKD` or `AUD`. Letter case does not matter. Omit it for every currency.
    #[serde(default)]
    pub price_currency: Option<String>,
    /// First characters of the ticker, so `AAP` matches `AAPL` and `AAPU`. Letter case does not matter. Omit it for every ticker.
    #[serde(default)]
    pub ticker_prefix: Option<String>,
    /// Most rows to return, from 1 to 1000. The default is 100.
    #[serde(default)]
    #[schemars(range(min = 1, max = 1000))]
    pub limit: Option<u32>,
    /// Number of matching rows to skip before the first returned row. The default is 0. For the next page, add `limit` to it until it reaches `totalMatches`.
    #[serde(default)]
    pub offset: Option<u32>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RealtimePriceArgs {
    pub ticker: String,
    #[serde(default)]
    pub after_hours: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntradayPricesArgs {
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour); day intervals are not supported. Omit to preserve Tiingo defaults.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IexResample>,
    /// Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    /// Optional inclusion of after-hours prices; explicit false is forwarded, omission preserves Tiingo defaults.
    #[serde(default)]
    pub after_hours: Option<bool>,
    /// Forward-fill missing intervals when true; explicit false is forwarded, omission preserves Tiingo defaults.
    #[serde(default)]
    pub force_fill: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IexMarketSnapshotArgs {
    /// Optional 1–100 equity tickers, normalized to lowercase. Omit tickers for all-market data; prefer this filter for bounded requests.
    #[serde(default)]
    pub tickers: Option<Vec<String>>,
    /// Response fields to return, 1 to 32 names such as `ticker` and `tngoLast`. Omit it for all fields. Set it when you omit `tickers`: the full all-market result is larger than some MCP clients accept, and those two names cut Tiingo's response from about 11 MB to about 1.3 MB.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquityRealtimeSnapshotArgs {
    #[serde(default)]
    pub ticker: Option<String>,
    /// Optional 1–100 equity tickers, normalized to lowercase; mutually exclusive with ticker. Omit both filters for all-market data.
    #[serde(default)]
    pub tickers: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquityIntradayPricesArgs {
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour), or legacy 1day; other day multiples are not supported. Omit to preserve Tiingo defaults.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    #[serde(default)]
    pub after_hours: Option<bool>,
    #[serde(default)]
    pub force_fill: Option<bool>,
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoatsSnapshotArgs {
    #[serde(default)]
    pub ticker: Option<String>,
    /// Optional 1–100 equity tickers, normalized to lowercase; mutually exclusive with ticker. Omit both filters for all-market data.
    #[serde(default)]
    pub tickers: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoatsPricesArgs {
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour), or legacy 1day; other day multiples are not supported. Omit to preserve Tiingo defaults.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    #[serde(default)]
    pub after_hours: Option<bool>,
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    /// Forward-fill missing intervals when true; explicit false is forwarded, omission preserves Tiingo defaults.
    #[serde(default)]
    pub force_fill: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FundMetadataArgs {
    pub ticker: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FundFeeMetricsArgs {
    pub ticker: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchTiingoAssetsArgs {
    /// Ticker or name text to search for, from 1 to 256 characters. Give either `query` or `isin`, not both.
    #[serde(default)]
    pub query: Option<String>,
    /// ISIN to look up, 12 characters such as `US0378331005`. Give either `query` or `isin`, not both. The other filters work only with `query`, because Tiingo does not document them for an ISIN lookup.
    #[serde(default)]
    pub isin: Option<String>,
    /// Optional exact ticker matching instead of broader asset-name matching; omission preserves Tiingo defaults.
    #[serde(default)]
    pub exact_ticker_match: Option<bool>,
    /// Optional inclusion of delisted assets; explicit false is forwarded, omission preserves Tiingo defaults.
    #[serde(default)]
    pub include_delisted: Option<bool>,
    /// Optional maximum result count, 1–100; omit to preserve Tiingo defaults.
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("properties" = {}))]
pub struct ConnectionCheckArgs {}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoYieldPlatformsArgs {
    #[serde(default)]
    pub platform_codes: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoYieldPoolsArgs {
    #[serde(default)]
    pub pool_codes: Option<Vec<String>>,
    #[serde(default)]
    pub platform_codes: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoYieldTicksArgs {
    #[serde(default)]
    pub pool_codes: Option<Vec<String>>,
    #[serde(default)]
    pub platform_codes: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoYieldMetricsArgs {
    pub pool_code: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Canonical positive u32 integer followed by min, hour, or day (e.g. 45min, 4hour, 2day). Omit to preserve Tiingo defaults.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForexQuoteArgs {
    pub ticker: String,
    /// Price feed to read. `false`, or leaving it out, uses FX Interbank, the consolidated feed. `true` uses the older legacy feed, which covers fewer pairs. A compliance-tier account must send `true`, or Tiingo returns an entitlement error.
    #[serde(default)]
    pub legacy: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForexQuotesArgs {
    pub tickers: Vec<String>,
    /// Price feed to read. `false`, or leaving it out, uses FX Interbank, the consolidated feed. `true` uses the older legacy feed, which covers fewer pairs. A compliance-tier account must send `true`, or Tiingo returns an entitlement error.
    #[serde(default)]
    pub legacy: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForexPricesArgs {
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour), or legacy 1day; other day multiples are not supported. Omit to preserve Tiingo defaults.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    /// Price feed to read. `false`, or leaving it out, uses FX Interbank, the consolidated feed. Its history starts on 2026-12-07, and Tiingo fills earlier dates from the legacy feed. `true` uses only the legacy feed, which covers fewer pairs. A compliance-tier account must send `true`, or Tiingo returns an entitlement error.
    #[serde(default)]
    pub legacy: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForexMetadataArgs {
    /// Tickers to keep, 1 to 100 values such as `eurusd` or `xauusd`. Letter case does not matter. This server filters the list, because Tiingo has no filter for it. Omit it for the whole catalog.
    #[serde(default)]
    pub tickers: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoQuoteArgs {
    #[serde(default)]
    pub tickers: Option<String>,
    /// Canonical positive u32 integer followed by min, hour, or day (e.g. 45min, 4hour, 2day). Omit to preserve Tiingo defaults.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    /// Optional 1–100 exchange identifiers; identifier case and order are preserved. Omit to use Tiingo defaults.
    #[serde(default)]
    pub exchanges: Option<Vec<String>>,
    /// Send `true` to add `exchangeData`, the same data for each exchange. Omit it to get only the combined data.
    #[serde(default)]
    pub include_raw_exchange_data: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoTopOfBookArgs {
    /// Crypto pairs to read, 1 to 100 values such as `btcusd`. Letter case does not matter.
    pub tickers: Vec<String>,
    /// Exchanges to read, 1 to 100 codes such as `GDAX` or `POLONIEX`. Codes are sent exactly as given. Omit it to let Tiingo choose the exchanges.
    #[serde(default)]
    pub exchanges: Option<Vec<String>>,
    /// Send `true` to add `exchangeData`, the same data for each exchange. Omit it to get only the combined data.
    #[serde(default)]
    pub include_raw_exchange_data: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoPricesArgs {
    pub tickers: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Canonical positive u32 integer followed by min, hour, or day (e.g. 45min, 4hour, 2day). Omit to preserve Tiingo defaults.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    /// Optional 1–100 exchange identifiers; identifier case and order are preserved. Omit to use Tiingo defaults.
    #[serde(default)]
    pub exchanges: Option<Vec<String>>,
    /// Send `true` to add `exchangeData`, the same data for each exchange. Omit it to get only the combined data.
    #[serde(default)]
    pub include_raw_exchange_data: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoMetadataArgs {
    #[serde(default)]
    pub tickers: Option<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewsArgs {
    #[serde(default)]
    pub tickers: Option<String>,
    #[serde(default)]
    pub tags: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(schema_with = "nullable_integer_schema")]
    pub limit: Option<u32>,
    #[serde(default)]
    #[schemars(schema_with = "nullable_integer_schema")]
    pub offset: Option<u32>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub sort_by: Option<NewsSort>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("properties" = {}))]
pub struct NewsBulkFilesArgs {}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("properties" = {}))]
pub struct FundamentalsDefinitionsArgs {}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FinancialStatementsArgs {
    /// Stock ticker symbol or Tiingo permaTicker for a delisted or recycled symbol.
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// When true, return statements as released using SEC filing publication dates; false uses latest revisions and fiscal-period dates. Omit to preserve Tiingo defaults.
    #[serde(default)]
    pub as_reported: Option<bool>,
    /// Optional date or -date ordering; other field names are rejected. Omit to preserve Tiingo defaults.
    #[serde(default)]
    pub sort: Option<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DailyFundamentalsArgs {
    /// Stock ticker symbol or Tiingo permaTicker for a delisted or recycled symbol.
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    /// Optional response field identifier, prefixed with - for descending order; omit to preserve Tiingo defaults.
    #[serde(default)]
    pub sort: Option<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompanyMetaArgs {
    pub tickers: String,
    /// Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DistributionsByExDateArgs {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub ex_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DividendsArgs {
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DividendYieldArgs {
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitsArgs {
    pub ticker: String,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitsByExDateArgs {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub ex_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum MarketDataService {
    Iex,
    Consolidated,
    Crypto,
    Forex,
    Boats,
}

impl From<MarketDataService> for Service {
    fn from(service: MarketDataService) -> Self {
        match service {
            MarketDataService::Iex => Self::Iex,
            MarketDataService::Consolidated => Self::Consolidated,
            MarketDataService::Crypto => Self::Crypto,
            MarketDataService::Forex => Self::Forex,
            MarketDataService::Boats => Self::Boats,
        }
    }
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartMarketDataSubscriptionArgs {
    /// Live feed to open. `consolidated` has US stocks and ETFs, 24 hours a day and 5 days a week, and is the right choice for most stock questions. `iex` is only for fields that come from the IEX exchange. `crypto` has trades and quotes from crypto exchanges. `forex` has quotes for currency pairs and metals. `boats` has overnight quotes and trades from the BOATS venue and needs the BOATS Real-time add-on.
    #[schemars(schema_with = "market_data_service_schema")]
    pub service: MarketDataService,
    /// Symbols to follow, 1 to 100, without repeats. Stocks and ETFs use the ticker, with a hyphen for share classes, such as `AAPL` or `BRK-A`. Crypto and forex use the pair without a separator, such as `btcusd` or `eurusd`. Letter case does not matter. Wildcards are not accepted.
    pub symbols: Vec<String>,
    /// Kind of updates to receive. It also sets the order of the values in `payload.data`. Omit it for the default level.
    ///
    /// `consolidated`: 6 (default) is the reference price, [time, symbol, price]. 4 adds estimated liquidity, [time, symbol, spread, bidSize, bidPrice, referencePrice, askPrice, askSize].
    ///
    /// `iex`: 6 (default) is the reference price, [time, symbol, price]. 0 is every IEX update and 5 is filtered quotes and trades; both need an IEX agreement and use [T, Q or B, time, nanoseconds, symbol, bidSize, bidPrice, midPrice, askPrice, askSize, lastPrice, lastSize, halted, afterHours, sweepOrder, oddLot, nmsRule611].
    ///
    /// `crypto`: 5 (default) is trades only, [T, symbol, time, exchange, size, price]. 2 also sends quotes, [Q, symbol, time, exchange, bidSize, bidPrice, midPrice, askSize, askPrice].
    ///
    /// `forex`: 4 (default) is the FX Interbank feed, 5 is the older legacy feed, and 6 is only for accounts with compliance limits. All use [Q, symbol, time, bidSize, bidPrice, midPrice, askSize, askPrice].
    ///
    /// `boats`: 3 (default) is the only level. Quotes are [Q, time, nanoseconds, symbol, bidSize, bidPrice, midPrice, askPrice, askSize]. Trades (T) and trade breaks (B) are [T or B, time, nanoseconds, symbol, price, size, and 4 sale conditions].
    #[serde(default)]
    pub threshold_level: Option<u8>,
    /// Set it to true only when the user has a market data agreement with IEX. `iex` levels 0 and 5 require it, and nothing else uses it. The default is false.
    #[serde(default)]
    pub confirm_iex_market_data_agreement: bool,
}

const fn default_market_data_poll_limit() -> usize {
    256
}

const fn default_market_data_poll_wait_ms() -> u64 {
    5_000
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PollMarketDataSubscriptionArgs {
    /// The `id` that `start_market_data_subscription` returned.
    pub subscription_id: String,
    /// The `sequence` of the last event that you have processed. The default is 0, which starts at the first event. The number confirms that you have every event up to it, so the server may drop those events when it needs room. If you go back to events that were dropped, a validation error names the oldest `sequence` that is still available.
    #[serde(default)]
    pub after_sequence: u64,
    /// Most events to return, up to 256. The default is 256. A response also stops at 1 MiB, so it can hold fewer.
    #[serde(default = "default_market_data_poll_limit")]
    #[schemars(range(max = 256))]
    pub limit: usize,
    /// Longest time to wait for the first event, in milliseconds, up to 5000. The default is 5000. Use 0 to return at once.
    #[serde(default = "default_market_data_poll_wait_ms")]
    #[schemars(range(max = 5000))]
    pub max_wait_ms: u64,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateMarketDataSubscriptionArgs {
    /// The `id` that `start_market_data_subscription` returned.
    pub subscription_id: String,
    /// Symbols to add, in the same format as `symbols` in `start_market_data_subscription`, such as `["MSFT"]`. A symbol that is already subscribed gives a validation error. The default is an empty list. Give at least one symbol here or in `remove_symbols`.
    #[serde(default)]
    pub add_symbols: Vec<String>,
    /// Symbols to remove, in the same format, such as `["AAPL"]`. A symbol that is not subscribed gives a validation error. The default is an empty list.
    #[serde(default)]
    pub remove_symbols: Vec<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StopMarketDataSubscriptionArgs {
    /// The `id` that `start_market_data_subscription` returned.
    pub subscription_id: String,
}

fn nullable_integer_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({"type": ["integer", "null"]})
}

fn market_data_service_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "enum": ["iex", "consolidated", "crypto", "forex", "boats"],
        "type": "string"
    })
}

fn structured_output_schema() -> Arc<JsonObject> {
    Arc::new(
        serde_json::json!({
            "additionalProperties": false,
            "properties": {
                "data": {},
                "meta": {
                    "additionalProperties": false,
                    "properties": {"source": {"type": "string"}},
                    "required": ["source"],
                    "type": "object"
                }
            },
            "required": ["data", "meta"],
            "type": "object"
        })
        .as_object()
        .expect("structured output schema is an object")
        .clone(),
    )
}

/// Bytes that a value takes inside a protocol message, including the escaping of quoted text.
fn json_bytes(value: &impl serde::Serialize) -> usize {
    serde_json::to_vec(value)
        .expect("JSON value serializes")
        .len()
}

/// Return the data as JSON text and as structured content.
/// A result too large for both keeps only the structured copy, and one too large for that is an error.
fn success_result(value: serde_json::Value) -> CallToolResult {
    let mut text = serde_json::to_string_pretty(&value).expect("JSON value serializes");
    // Smaller texts can't reach the limit, even when every character is escaped and the data is repeated.
    if text.len() > MAX_TOOL_RESULT_BYTES / 3 {
        let bytes = json_bytes(&value);
        if bytes > MAX_TOOL_RESULT_BYTES {
            return error_result(TiingoError::ResultTooLarge { bytes });
        }
        if bytes + json_bytes(&text) > MAX_TOOL_RESULT_BYTES {
            text = format!(
                "The result is {:.1} MB, so it is only in structuredContent. Ask for less data to get it as text too.",
                bytes as f64 / 1_000_000.0
            );
        }
    }
    let mut result = CallToolResult::success(vec![rmcp::model::ContentBlock::text(text)]);
    result.structured_content = Some(serde_json::json!({
        "data": value,
        "meta": { "source": "tiingo" }
    }));
    result
}

fn error_result(error: TiingoError) -> CallToolResult {
    let payload = error.payload();
    let text = serde_json::to_string_pretty(&payload).expect("error payload serializes");
    let mut result = CallToolResult::error(vec![rmcp::model::ContentBlock::text(text)]);
    result.structured_content = Some(serde_json::json!({ "error": payload }));
    result
}

fn tool_result(response: Result<serde_json::Value, TiingoError>) -> CallToolResult {
    match response {
        Ok(value) => success_result(value),
        Err(error) => error_result(error),
    }
}

fn serializable_tool_result<T: serde::Serialize>(
    response: Result<T, TiingoError>,
) -> CallToolResult {
    tool_result(
        response.map(|value| {
            serde_json::to_value(value).expect("market-data lifecycle result serializes")
        }),
    )
}

fn range(start_date: Option<chrono::NaiveDate>, end_date: Option<chrono::NaiveDate>) -> DateRange {
    DateRange {
        start_date,
        end_date,
    }
}

pub(crate) fn tool_router() -> ToolRouter<TiingoServer> {
    let mut router = TiingoServer::tool_router();
    for route in router.map.values_mut() {
        Arc::make_mut(&mut route.attr.input_schema).remove("$schema");
        route.attr.meta = Some(super::compatibility_descriptor_meta());
    }
    router
}

#[rmcp::tool_router(router = tool_router)]
impl TiingoServer {
    #[rmcp::tool(
        description = "Get metadata for a stock ticker including name, exchange, description, and date range.\n\nArgs:\n    ticker: Stock ticker symbol (e.g. AAPL, MSFT, GOOGL).",
        output_schema = structured_output_schema()
    )]
    async fn get_stock_metadata(
        &self,
        Parameters(args): Parameters<StockMetadataArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_stock_metadata(&args.ticker).await)
    }

    /// Expose EOD bars and documented column and sort controls over MCP.
    #[rmcp::tool(
        description = "Get historical end-of-day stock prices with adjusted and unadjusted OHLCV data.\n\nArgs:\n    ticker: Stock ticker symbol (e.g. AAPL).\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    resample_freq: Resample frequency — daily, weekly, monthly, or annually.\n    columns: Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.\n    sort: Optional response field identifier, prefixed with - for descending order; omit to preserve Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_stock_prices(
        &self,
        Parameters(args): Parameters<StockPricesArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_stock_prices_with_options(
                    &args.ticker,
                    range(args.start_date, args.end_date),
                    args.resample_freq,
                    args.columns.as_deref(),
                    args.sort.as_deref(),
                )
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get all available end-of-day prices for daily cache refresh. Returns raw and adjusted OHLCV plus historyRefreshTickers for cash dividends or splits.",
        output_schema = structured_output_schema()
    )]
    async fn get_bulk_eod_prices(
        &self,
        Parameters(args): Parameters<BulkEodPricesArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_bulk_eod_prices_with_options(
                    args.columns.as_deref(),
                    Some(args.limit.unwrap_or(DEFAULT_BULK_EOD_ROWS)),
                    args.offset,
                )
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get selected ticker lifecycle metadata. The vendor-supplied route is availability-dependent; a 404 means Tiingo did not make this route available for the current request.",
        output_schema = structured_output_schema()
    )]
    async fn get_ticker_metadata(
        &self,
        Parameters(args): Parameters<TickerMetadataArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_ticker_metadata(&args.columns).await)
    }

    /// Expose filtered pages of Tiingo's public ticker list over MCP.
    #[rmcp::tool(
        description = "List the stocks, ETFs and mutual funds that Tiingo covers, with exchange, \
            asset type, price currency, and first and last price dates. Use it to browse or count \
            a whole exchange or asset type. To find one asset by name use `search_tiingo_assets`, \
            and for details about a known ticker use `get_stock_metadata`. The result has \
            `tickers` and `totalMatches`, the number of matching rows before paging. Filters are \
            combined. Without filters it lists about 110,000 rows, 100 at a time. A date that \
            Tiingo leaves empty is null. The list is a public Tiingo file, so the API key is not \
            needed and is not sent. Every call downloads the whole file again, about 0.8 MB, so \
            ask for one large page instead of many small ones.",
        annotations(read_only_hint = true, open_world_hint = true),
        output_schema = structured_output_schema()
    )]
    async fn get_supported_tickers(
        &self,
        Parameters(args): Parameters<SupportedTickersArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_supported_tickers(&SupportedTickersQuery {
                    exchange: args.exchange,
                    asset_type: args.asset_type,
                    price_currency: args.price_currency,
                    ticker_prefix: args.ticker_prefix,
                    limit: args.limit,
                    offset: args.offset,
                })
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get the current real-time IEX top-of-book price for a stock.\n\nArgs:\n    ticker: Stock ticker symbol (e.g. AAPL).\n    after_hours: Include after-hours pricing data.",
        output_schema = structured_output_schema()
    )]
    async fn get_realtime_price(
        &self,
        Parameters(args): Parameters<RealtimePriceArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_realtime_price(&args.ticker, args.after_hours)
                .await,
        )
    }

    /// Expose IEX bars and documented session, fill, column, and interval controls over MCP.
    #[rmcp::tool(
        description = "Get historical intraday prices from IEX at various intervals.\n\nArgs:\n    ticker: Stock ticker symbol (e.g. AAPL).\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    resample_freq: Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour); day intervals are not supported. Omit to preserve Tiingo defaults.\n    columns: Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.\n    after_hours: Optional inclusion of after-hours prices; explicit false is forwarded, omission preserves Tiingo defaults.\n    force_fill: Forward-fill missing intervals when true; explicit false is forwarded, omission preserves Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_intraday_prices(
        &self,
        Parameters(args): Parameters<IntradayPricesArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_intraday_prices_with_options(
                    &args.ticker,
                    range(args.start_date, args.end_date),
                    args.resample_freq,
                    args.columns.as_deref(),
                    args.after_hours,
                    args.force_fill,
                )
                .await,
        )
    }

    /// Expose the IEX snapshot with an optional bounded ticker list over MCP.
    #[rmcp::tool(
        description = "Get a current IEX market snapshot. Omit tickers for all-market data; prefer explicit ticker filters for bounded requests.\n\nArgs:\n    tickers: Optional 1–100 equity tickers, normalized to lowercase. Omit tickers for all-market data; prefer this filter for bounded requests.",
        output_schema = structured_output_schema()
    )]
    async fn get_iex_market_snapshot(
        &self,
        Parameters(args): Parameters<IexMarketSnapshotArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_iex_market_snapshot_with_options(
                    args.tickers.as_deref(),
                    args.columns.as_deref(),
                )
                .await,
        )
    }

    /// Expose consolidated snapshots with mutually exclusive single and batch ticker filters over MCP.
    #[rmcp::tool(
        description = "Use 24x5 Consolidated for derived US equity reference prices and liquidity estimates from Sunday 8pm through Friday 8pm ET on all self-serve plans. At 8pm ET prevClose switches to the current trading day's adjusted official close. Until available, prevClose uses the last trade before 8pm and prevDate is null. Omit both ticker and tickers for the all-market snapshot; prefer explicit filters for bounded requests.\n\nArgs:\n    ticker: Optional stock ticker symbol (e.g. AAPL).\n    tickers: Optional 1–100 equity tickers, normalized to lowercase; mutually exclusive with ticker. Omit both filters for all-market data.",
        output_schema = structured_output_schema()
    )]
    async fn get_equity_realtime_snapshot(
        &self,
        Parameters(args): Parameters<EquityRealtimeSnapshotArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_equity_realtime_snapshot_with_tickers(
                    args.ticker.as_deref(),
                    args.tickers.as_deref(),
                )
                .await,
        )
    }

    /// Expose consolidated equity history and documented interval controls over MCP.
    #[rmcp::tool(
        description = "Use 24x5 Consolidated for derived US equity reference prices and liquidity estimates from Sunday 8pm through Friday 8pm ET on all self-serve plans. Overnight bars begin in July 2026. Request columns open,high,low,close,volume for OHLCV.\n\nArgs:\n    ticker: Stock ticker symbol (e.g. AAPL).\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    resample_freq: Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour), or legacy 1day; other day multiples are not supported. Omit to preserve Tiingo defaults.\n    after_hours: Include after-hours pricing data.\n    force_fill: Forward-fill missing intervals.\n    columns: Optional response column identifiers.",
        output_schema = structured_output_schema()
    )]
    async fn get_equity_intraday_prices(
        &self,
        Parameters(args): Parameters<EquityIntradayPricesArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_equity_intraday_prices(
                    &args.ticker,
                    range(args.start_date, args.end_date),
                    args.resample_freq,
                    args.after_hours,
                    args.force_fill,
                    args.columns.as_deref(),
                )
                .await,
        )
    }

    /// Expose BOATS snapshots with mutually exclusive single and batch ticker filters over MCP.
    #[rmcp::tool(
        description = "Use BOATS for venue-native overnight data from 8pm to 3:59am ET with the separate BOATS entitlement. At 8pm ET prevClose switches to the current trading day's adjusted official close. Until available, prevClose uses the last trade before 8pm and prevDate is null. Omit both ticker and tickers for the all-market snapshot; prefer explicit filters for bounded requests.\n\nArgs:\n    ticker: Optional stock ticker symbol (e.g. AAPL).\n    tickers: Optional 1–100 equity tickers, normalized to lowercase; mutually exclusive with ticker. Omit both filters for all-market data.",
        output_schema = structured_output_schema()
    )]
    async fn get_boats_snapshot(
        &self,
        Parameters(args): Parameters<BoatsSnapshotArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_boats_snapshot_with_tickers(args.ticker.as_deref(), args.tickers.as_deref())
                .await,
        )
    }

    /// Expose overnight BOATS history with documented fill and interval controls over MCP.
    #[rmcp::tool(
        description = "Use BOATS for venue-native overnight data from 8pm to 3:59am ET with the separate BOATS entitlement.\n\nArgs:\n    ticker: Stock ticker symbol (e.g. AAPL).\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    resample_freq: Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour), or legacy 1day; other day multiples are not supported. Omit to preserve Tiingo defaults.\n    after_hours: Include after-hours pricing data.\n    columns: Optional response column identifiers.\n    force_fill: Forward-fill missing intervals when true; explicit false is forwarded, omission preserves Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_boats_prices(
        &self,
        Parameters(args): Parameters<BoatsPricesArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_boats_prices_with_options(
                    &args.ticker,
                    range(args.start_date, args.end_date),
                    args.resample_freq,
                    args.after_hours,
                    args.columns.as_deref(),
                    args.force_fill,
                )
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get mutual-fund or ETF metadata. Fund-fee data is enterprise/institutional access and may return an entitlement error.\n\nArgs:\n    ticker: Fund ticker symbol (e.g. VFIAX).",
        output_schema = structured_output_schema()
    )]
    async fn get_fund_metadata(
        &self,
        Parameters(args): Parameters<FundMetadataArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_fund_metadata(&args.ticker).await)
    }

    #[rmcp::tool(
        description = "Get current and historical mutual-fund or ETF fee metrics. This enterprise/institutional capability may return an entitlement error.\n\nArgs:\n    ticker: Fund ticker symbol (e.g. VFIAX).",
        output_schema = structured_output_schema()
    )]
    async fn get_fund_fee_metrics(
        &self,
        Parameters(args): Parameters<FundFeeMetricsArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_fund_fee_metrics(&args.ticker).await)
    }

    /// Expose bounded asset search and its exact-match and delisted controls over MCP.
    #[rmcp::tool(
        description = "Search Tiingo assets by ticker or name. This endpoint is early beta and its response fields can change.\n\nArgs:\n    query: Nonblank search text, up to 256 characters.\n    exact_ticker_match: Optional exact ticker matching instead of broader asset-name matching; omission preserves Tiingo defaults.\n    include_delisted: Optional inclusion of delisted assets; explicit false is forwarded, omission preserves Tiingo defaults.\n    limit: Optional maximum result count, 1–100; omit to preserve Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn search_tiingo_assets(
        &self,
        Parameters(args): Parameters<SearchTiingoAssetsArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .search_tiingo_assets_with_options(
                    args.query.as_deref(),
                    args.isin.as_deref(),
                    args.exact_ticker_match,
                    args.include_delisted,
                    args.limit,
                )
                .await,
        )
    }

    /// Expose Tiingo's credential test over MCP.
    #[rmcp::tool(
        description = "Check that this server can reach Tiingo and that Tiingo accepts the \
            configured API key. Use it first when you set up the server, or when another tool \
            returns an authentication, configuration or transport error. It takes no input and \
            returns Tiingo's confirmation message. A missing key gives a configuration error, and \
            a rejected key gives an authentication error. A success says nothing about access to \
            data: any single dataset can still return an entitlement error, because that depends \
            on your Tiingo plan.",
        annotations(read_only_hint = true, open_world_hint = true),
        output_schema = structured_output_schema()
    )]
    async fn check_tiingo_connection(
        &self,
        Parameters(_args): Parameters<ConnectionCheckArgs>,
    ) -> CallToolResult {
        tool_result(self.client.check_tiingo_connection().await)
    }

    #[rmcp::tool(
        description = "Get Crypto Yield lending platforms. Crypto Yield access is plan/entitlement-dependent. Omit platform_codes for the full platform list.\n\nArgs:\n    platform_codes: Optional ordered platform-code filters.",
        output_schema = structured_output_schema()
    )]
    async fn get_crypto_yield_platforms(
        &self,
        Parameters(args): Parameters<CryptoYieldPlatformsArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_crypto_yield_platforms(args.platform_codes.as_deref())
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get Crypto Yield lending-pool metadata. Crypto Yield access is plan/entitlement-dependent. Omit filters for the full pool list.\n\nArgs:\n    pool_codes: Optional ordered pool-code filters.\n    platform_codes: Optional ordered platform-code filters.",
        output_schema = structured_output_schema()
    )]
    async fn get_crypto_yield_pools(
        &self,
        Parameters(args): Parameters<CryptoYieldPoolsArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_crypto_yield_pools(args.pool_codes.as_deref(), args.platform_codes.as_deref())
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get latest Crypto Yield lending-pool metric ticks. Crypto Yield access is plan/entitlement-dependent. Omit filters for the full tick list.\n\nArgs:\n    pool_codes: Optional ordered pool-code filters.\n    platform_codes: Optional ordered platform-code filters.",
        output_schema = structured_output_schema()
    )]
    async fn get_crypto_yield_ticks(
        &self,
        Parameters(args): Parameters<CryptoYieldTicksArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_crypto_yield_ticks(args.pool_codes.as_deref(), args.platform_codes.as_deref())
                .await,
        )
    }

    /// Expose one yield-pool history with documented minute, hour, and day intervals over MCP.
    #[rmcp::tool(
        description = "Get historical Crypto Yield OHLC metrics for one pool. Crypto Yield access is plan/entitlement-dependent.\n\nArgs:\n    pool_code: Yield-pool code (e.g. aavev2_usdc).\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    resample_freq: Canonical positive u32 integer followed by min, hour, or day (e.g. 45min, 4hour, 2day). Omit to preserve Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_crypto_yield_metrics(
        &self,
        Parameters(args): Parameters<CryptoYieldMetricsArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_crypto_yield_metrics(
                    &args.pool_code,
                    range(args.start_date, args.end_date),
                    args.resample_freq,
                )
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get the current top-of-book forex quote for a currency pair.\n\nArgs:\n    ticker: Currency pair (e.g. eurusd, gbpusd, usdjpy).",
        output_schema = structured_output_schema()
    )]
    async fn get_forex_quote(
        &self,
        Parameters(args): Parameters<ForexQuoteArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_forex_quote_with_options(&args.ticker, args.legacy)
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get current top-of-book forex quotes for one to 100 currency pairs.\n\nArgs:\n    tickers: Currency pairs to retrieve (e.g. eurusd, gbpusd).",
        output_schema = structured_output_schema()
    )]
    async fn get_forex_quotes(
        &self,
        Parameters(args): Parameters<ForexQuotesArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_forex_quotes_with_options(&args.tickers, args.legacy)
                .await,
        )
    }

    /// Expose forex history with documented interval syntax over MCP.
    #[rmcp::tool(
        description = "Get historical forex prices for a currency pair.\n\nArgs:\n    ticker: Currency pair (e.g. eurusd, gbpusd, usdjpy).\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    resample_freq: Canonical positive u32 integer followed by min or hour (e.g. 45min, 4hour), or legacy 1day; other day multiples are not supported. Omit to preserve Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_forex_prices(
        &self,
        Parameters(args): Parameters<ForexPricesArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_forex_prices_with_options(
                    &args.ticker,
                    range(args.start_date, args.end_date),
                    args.resample_freq,
                    args.legacy,
                )
                .await,
        )
    }

    /// Expose the forex and metals catalog with a local ticker filter over MCP.
    #[rmcp::tool(
        description = "List the currency pairs and metals that Tiingo covers, with ticker, base \
            currency, quote currency, name and description. Use it to find the ticker that \
            `get_forex_quote`, `get_forex_quotes` and `get_forex_prices` need, because \
            `search_tiingo_assets` does not cover currency pairs. The list also has some \
            reference symbols, such as `us100usd`, which are not official index values. It \
            returns no prices. Without `tickers` it returns the whole catalog, about 34 KB. \
            Unknown tickers are left out without an error, so compare the result with your \
            request.",
        annotations(read_only_hint = true, open_world_hint = true),
        output_schema = structured_output_schema()
    )]
    async fn get_forex_metadata(
        &self,
        Parameters(args): Parameters<ForexMetadataArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_forex_metadata(args.tickers.as_deref())
                .await,
        )
    }

    /// Expose filtered current crypto prices and documented optional controls over MCP.
    #[rmcp::tool(
        description = "Get current crypto prices.\n\nReturns data for all supported cryptos if no tickers specified.\n\nArgs:\n    tickers: Comma-separated crypto tickers (e.g. btcusd, ethusd). Omit for all.\n    resample_freq: Canonical positive u32 integer followed by min, hour, or day (e.g. 45min, 4hour, 2day). Omit to preserve Tiingo defaults.\n    exchanges: Optional 1–100 exchange identifiers; identifier case and order are preserved. Omit to use Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_crypto_quote(
        &self,
        Parameters(args): Parameters<CryptoQuoteArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_crypto_quote_with_options(
                    args.tickers.as_deref(),
                    args.resample_freq,
                    args.exchanges.as_deref(),
                    args.include_raw_exchange_data,
                )
                .await,
        )
    }

    /// Expose the deprecated crypto top-of-book route over MCP.
    #[rmcp::tool(
        description = "Get the best bid and best ask across exchanges for 1 to 100 crypto pairs, \
            with sizes, exchange names and the last trade. Tiingo marks this endpoint as \
            deprecated, because prices from different exchanges can disagree: the best bid can be \
            above the best ask. Use it only when you need bid and ask prices. For the last price \
            use `get_crypto_quote`, and for history use `get_crypto_prices`. Unknown pairs are \
            left out without an error, so compare the result with your request. Set \
            `include_raw_exchange_data` to see the quote of each exchange.",
        annotations(read_only_hint = true, open_world_hint = true),
        output_schema = structured_output_schema()
    )]
    async fn get_crypto_top_of_book(
        &self,
        Parameters(args): Parameters<CryptoTopOfBookArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_crypto_top_of_book(
                    &args.tickers,
                    args.exchanges.as_deref(),
                    args.include_raw_exchange_data,
                )
                .await,
        )
    }

    /// Expose historical crypto prices and documented exchange and interval controls over MCP.
    #[rmcp::tool(
        description = "Get historical crypto prices.\n\nArgs:\n    tickers: Comma-separated crypto tickers (e.g. btcusd, ethusd).\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    resample_freq: Canonical positive u32 integer followed by min, hour, or day (e.g. 45min, 4hour, 2day). Omit to preserve Tiingo defaults.\n    exchanges: Optional 1–100 exchange identifiers; identifier case and order are preserved. Omit to use Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_crypto_prices(
        &self,
        Parameters(args): Parameters<CryptoPricesArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_crypto_prices_with_options(
                    &args.tickers,
                    range(args.start_date, args.end_date),
                    args.resample_freq,
                    args.exchanges.as_deref(),
                    args.include_raw_exchange_data,
                )
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get metadata for crypto tickers including supported exchanges and pairs.\n\nArgs:\n    tickers: Comma-separated crypto tickers to filter by. Omit for all.",
        output_schema = structured_output_schema()
    )]
    async fn get_crypto_metadata(
        &self,
        Parameters(args): Parameters<CryptoMetadataArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_crypto_metadata(args.tickers.as_deref())
                .await,
        )
    }

    #[rmcp::tool(
        description = "Search financial news articles from 50M+ sources.\n\nArgs:\n    tickers: Comma-separated ticker symbols to filter by (e.g. AAPL,MSFT).\n    tags: Comma-separated tags to filter by.\n    source: News source to filter by.\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    limit: Maximum number of articles to return (default 10).\n    offset: Number of articles to skip for pagination.\n    sort_by: Sort order — crawlDate or publishedDate.",
        output_schema = structured_output_schema()
    )]
    async fn get_news(&self, Parameters(args): Parameters<NewsArgs>) -> CallToolResult {
        tool_result(
            self.client
                .get_news(NewsQuery {
                    tickers: args.tickers,
                    tags: args.tags,
                    source: args.source,
                    start_date: args.start_date,
                    end_date: args.end_date,
                    limit: args.limit,
                    offset: args.offset,
                    sort_by: args.sort_by,
                })
                .await,
        )
    }

    /// Expose the bulk news file list, without its credential-bearing links, over MCP.
    #[rmcp::tool(
        description = "List the files in Tiingo's bulk news archive, with ID, file name, batch \
            type (`base` or `incremental`), date range and file sizes in bytes. The start date is \
            included in a file and the end date is not. Use it to plan a full news import. To \
            read or filter single articles use `get_news`. This tool does not download files. It \
            leaves out Tiingo's download links, because they contain your API key. To fetch a \
            file, request `https://api.tiingo.com/tiingo/news/bulk_download/<id>` yourself with \
            your own key. An account without access to the archive gets an entitlement error.",
        annotations(read_only_hint = true, open_world_hint = true),
        output_schema = structured_output_schema()
    )]
    async fn get_news_bulk_files(
        &self,
        Parameters(_args): Parameters<NewsBulkFilesArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_news_bulk_files().await)
    }

    #[rmcp::tool(
        description = "Get definitions for all available fundamental metrics.\n\nReturns the list of metrics available in daily and statement endpoints,\nincluding their names, descriptions, and data types.",
        output_schema = structured_output_schema()
    )]
    async fn get_fundamentals_definitions(
        &self,
        Parameters(_args): Parameters<FundamentalsDefinitionsArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_fundamentals_definitions().await)
    }

    /// Expose as-reported or revised statements with date ordering over MCP.
    #[rmcp::tool(
        description = "Get quarterly and annual financial statements (income, balance sheet, cash flow).\n\nArgs:\n    ticker: Stock ticker symbol or Tiingo permaTicker for a delisted or recycled symbol.\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    as_reported: When true, return statements as released using SEC filing publication dates; false uses latest revisions and fiscal-period dates. Omit to preserve Tiingo defaults.\n    sort: Optional date or -date ordering; other field names are rejected. Omit to preserve Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_financial_statements(
        &self,
        Parameters(args): Parameters<FinancialStatementsArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_financial_statements_with_options(
                    &args.ticker,
                    range(args.start_date, args.end_date),
                    args.as_reported,
                    args.sort.as_deref(),
                )
                .await,
        )
    }

    /// Expose daily fundamental metrics with optional column and sort controls over MCP.
    #[rmcp::tool(
        description = "Get daily fundamental metrics for a stock (market cap, P/E ratio, etc).\n\nArgs:\n    ticker: Stock ticker symbol or Tiingo permaTicker for a delisted or recycled symbol.\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    columns: Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.\n    sort: Optional response field identifier, prefixed with - for descending order; omit to preserve Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_daily_fundamentals(
        &self,
        Parameters(args): Parameters<DailyFundamentalsArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_daily_fundamentals_with_options(
                    &args.ticker,
                    range(args.start_date, args.end_date),
                    args.columns.as_deref(),
                    args.sort.as_deref(),
                )
                .await,
        )
    }

    /// Expose filtered company metadata with bounded optional column selection over MCP.
    #[rmcp::tool(
        description = "Get company metadata including sector, industry, and location.\n\nArgs:\n    tickers: Comma-separated ticker symbols (e.g. AAPL,MSFT,GOOGL).\n    columns: Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_company_meta(
        &self,
        Parameters(args): Parameters<CompanyMetaArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_company_meta(&args.tickers, args.columns.as_deref())
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get distributions across tickers for an optional ex-date. Results may include announced future distributions.\n\nArgs:\n    ex_date: Filter by exact ex-date (YYYY-MM-DD).",
        output_schema = structured_output_schema()
    )]
    async fn get_distributions_by_ex_date(
        &self,
        Parameters(args): Parameters<DistributionsByExDateArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_distributions_by_ex_date(args.ex_date).await)
    }

    #[rmcp::tool(
        description = "Get historical dividend and distribution data for a stock or ETF.\n\nArgs:\n    ticker: Stock/ETF ticker symbol (e.g. AAPL, SPY).\n    start_date: Filter dividends with ex-date on or after this date (YYYY-MM-DD).\n    end_date: Filter dividends with ex-date on or before this date (YYYY-MM-DD).",
        output_schema = structured_output_schema()
    )]
    async fn get_dividends(&self, Parameters(args): Parameters<DividendsArgs>) -> CallToolResult {
        tool_result(
            self.client
                .get_dividends(&args.ticker, range(args.start_date, args.end_date))
                .await,
        )
    }

    /// Expose dividend yield history with bounded optional column selection over MCP.
    #[rmcp::tool(
        description = "Get historical dividend yield data for a stock or ETF.\n\nArgs:\n    ticker: Stock/ETF ticker symbol (e.g. AAPL, SPY).\n    start_date: Start date in YYYY-MM-DD format.\n    end_date: End date in YYYY-MM-DD format.\n    columns: Optional 1–32 response field identifiers; omit to preserve Tiingo defaults.",
        output_schema = structured_output_schema()
    )]
    async fn get_dividend_yield(
        &self,
        Parameters(args): Parameters<DividendYieldArgs>,
    ) -> CallToolResult {
        tool_result(
            self.client
                .get_dividend_yield(
                    &args.ticker,
                    range(args.start_date, args.end_date),
                    args.columns.as_deref(),
                )
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get historical stock split data.\n\nArgs:\n    ticker: Stock ticker symbol (e.g. AAPL, TSLA).\n    start_date: Filter splits with ex-date on or after this date (YYYY-MM-DD).\n    end_date: Filter splits with ex-date on or before this date (YYYY-MM-DD).",
        output_schema = structured_output_schema()
    )]
    async fn get_splits(&self, Parameters(args): Parameters<SplitsArgs>) -> CallToolResult {
        tool_result(
            self.client
                .get_splits(&args.ticker, range(args.start_date, args.end_date))
                .await,
        )
    }

    #[rmcp::tool(
        description = "Get splits across tickers for an optional ex-date. Results may include announced or cancelled future splits.\n\nArgs:\n    ex_date: Filter by exact ex-date (YYYY-MM-DD).",
        output_schema = structured_output_schema()
    )]
    async fn get_splits_by_ex_date(
        &self,
        Parameters(args): Parameters<SplitsByExDateArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_splits_by_ex_date(args.ex_date).await)
    }

    #[rmcp::tool(
        description = "Open a live subscription to Tiingo price updates and return its `id` and \
            `state`. Use it to follow prices as they change. For one current price, use \
            `get_equity_realtime_snapshot`, `get_crypto_quote` or `get_forex_quote`. After the \
            start, call `poll_market_data_subscription` in a loop to read events, \
            `update_market_data_subscription` to change the symbols, and \
            `stop_market_data_subscription` at the end. At most 8 subscriptions can run at once. \
            A subscription expires 30 minutes after its start, or after 5 minutes without a poll \
            or an update. Tiingo accepts unknown symbols without an error and never sends data \
            for them. A feed that your plan does not include gives an entitlement error.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        ),
        output_schema = structured_output_schema()
    )]
    async fn start_market_data_subscription(
        &self,
        Parameters(args): Parameters<StartMarketDataSubscriptionArgs>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        let start = self.market_data.start(StartRequest {
            service: args.service.into(),
            symbols: args.symbols,
            threshold_level: args.threshold_level,
            confirm_iex_market_data_agreement: args.confirm_iex_market_data_agreement,
        });
        tokio::select! {
            result = start => serializable_tool_result(result),
            _ = context.ct.cancelled() => error_result(TiingoError::Validation(
                "the market-data start request was cancelled".into(),
            )),
        }
    }

    #[rmcp::tool(
        description = "Read the events of a live subscription in arrival order, and wait if there \
            are none yet. Call it in a loop after `start_market_data_subscription`, with the \
            `sequence` of the last event you processed as `after_sequence`. The same number \
            returns the same events again. Each event has the price data in `payload`, and flags \
            that mark an exact repeat or a time older than an earlier event. An empty list means \
            that no data arrived, which is normal when a market is closed. Four states are final, \
            and then you need a new subscription: `stopped`; `expired` after 30 minutes, or 5 \
            minutes without a call; `data_gap` when more than 2,048 events or 8 MiB were not \
            confirmed in time; and `failed`, with the reason in `terminalError`.",
        annotations(
            read_only_hint = true,
            idempotent_hint = true,
            open_world_hint = true
        ),
        output_schema = structured_output_schema()
    )]
    async fn poll_market_data_subscription(
        &self,
        Parameters(args): Parameters<PollMarketDataSubscriptionArgs>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        let poll = self.market_data.poll_with_bounds(
            &args.subscription_id,
            args.after_sequence,
            args.limit,
            std::time::Duration::from_millis(args.max_wait_ms),
        );
        tokio::select! {
            result = poll => serializable_tool_result(result),
            _ = context.ct.cancelled() => error_result(TiingoError::Validation(
                "the market-data poll request was cancelled".into(),
            )),
        }
    }

    #[rmcp::tool(
        description = "Add symbols to an active live subscription, remove symbols from it, or do \
            both, and return its full symbol list. Use it instead of a second \
            `start_market_data_subscription`, because the event numbers continue and unread \
            events are kept. The service and level cannot change; for that, stop the \
            subscription and start a new one. From 1 to 100 symbols must remain after the change. \
            An invalid request changes nothing. Removals are sent before additions, and Tiingo \
            must confirm each step within 5 seconds. If only the removals succeed, the error \
            lists the symbols now in effect in `appliedSymbols`. After such an error, poll the \
            subscription to see whether its `state` is still `active`.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = true
        ),
        output_schema = structured_output_schema()
    )]
    async fn update_market_data_subscription(
        &self,
        Parameters(args): Parameters<UpdateMarketDataSubscriptionArgs>,
    ) -> CallToolResult {
        serializable_tool_result(
            self.market_data
                .update(
                    &args.subscription_id,
                    UpdateRequest {
                        add_symbols: args.add_symbols,
                        remove_symbols: args.remove_symbols,
                        threshold_level: None,
                    },
                )
                .await,
        )
    }

    #[rmcp::tool(
        description = "End a live subscription, close its connection to Tiingo, and return its \
            `id` with the `state` `stopped`. Call it when you no longer need the data, because \
            only 8 subscriptions can run at once. To change the symbols, use \
            `update_market_data_subscription` instead. A stopped subscription cannot be started \
            again. Events that arrived before the stop can still be read with \
            `poll_market_data_subscription`, but the server forgets the oldest ended \
            subscriptions as new ones start. It is safe to call it twice, or on a subscription \
            that already ended by itself.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        ),
        output_schema = structured_output_schema()
    )]
    async fn stop_market_data_subscription(
        &self,
        Parameters(args): Parameters<StopMarketDataSubscriptionArgs>,
    ) -> CallToolResult {
        serializable_tool_result(self.market_data.stop(&args.subscription_id).await)
    }
}
