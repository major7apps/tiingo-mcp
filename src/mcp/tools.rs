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
    model::{CallToolResult, JsonObject, ToolAnnotations},
    service::RequestContext,
};
use std::sync::Arc;

use super::TiingoServer;

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StockMetadataArgs {
    /// Stock, ETF or mutual fund symbol, for example AAPL, SPY or VFINX. Write share classes with a hyphen, for example BRK-B.
    pub ticker: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StockPricesArgs {
    /// Stock, ETF or mutual fund symbol, for example AAPL, SPY or VFINX. Write share classes with a hyphen, for example BRK-B. A permaTicker also works.
    pub ticker: String,
    /// First day to include, as YYYY-MM-DD. Omit both dates for the latest day only.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Last day to include, as YYYY-MM-DD. Default: the latest available day.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Length of each row: daily, weekly (ends Friday), monthly or annually (both end on the last business day). Default: daily.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<EodResample>,
    /// Fields to return, 1 to 32 names such as date, close, adjClose or volume. Include date if it is needed. Default: all fields.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    /// Field to sort by, with a leading - for descending order, for example -date. Default: oldest first.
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
    /// Fields to return, 1 to 32 names from ticker, permaTicker, name, openfigi, exchange, assetType, isActive, startDate and endDate.
    pub columns: Vec<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SupportedTickersArgs {
    /// Exchange code to match in full, such as NASDAQ, NYSE ARCA or NMFQS. Letter case does not matter. Omit it for every exchange.
    #[serde(default)]
    pub exchange: Option<String>,
    /// Asset type to match in full: Stock, ETF or Mutual Fund. Letter case does not matter. Omit it for every type.
    #[serde(default)]
    pub asset_type: Option<String>,
    /// Price currency code to match in full, such as USD, CNY, HKD or AUD. Letter case does not matter. Omit it for every currency.
    #[serde(default)]
    pub price_currency: Option<String>,
    /// First characters of the ticker, so AAP matches AAPL and AAPU. Letter case does not matter. Omit it for every ticker.
    #[serde(default)]
    pub ticker_prefix: Option<String>,
    /// Most rows to return, from 1 to 1000. The default is 100.
    #[serde(default)]
    #[schemars(range(min = 1, max = 1000))]
    pub limit: Option<u32>,
    /// Number of matching rows to skip before the first returned row. The default is 0. For the next page, add limit to it until it reaches totalMatches.
    #[serde(default)]
    pub offset: Option<u32>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RealtimePriceArgs {
    /// US stock or ETF symbol, for example AAPL. Write share classes with a hyphen, for example BRK-B.
    pub ticker: String,
    /// Sent to Tiingo as afterHours. Tiingo's documentation does not describe it for this record, so normally leave it out. Default: not sent.
    #[serde(default)]
    pub after_hours: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IntradayPricesArgs {
    /// US stock or ETF symbol, for example AAPL. Write share classes with a hyphen, for example BRK-B.
    pub ticker: String,
    /// First day to include, as YYYY-MM-DD. Omit both dates for the latest session.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Last day to include, as YYYY-MM-DD. Default: today.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Bar length as a whole number followed by min or hour, for example 1min, 45min or 4hour. Day intervals are not supported. Default: 5min.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IexResample>,
    /// Fields to return, 1 to 32 names from open, high, low, close and volume. date is always included. Default: all except volume.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    /// Set to true to add bars from before and after regular trading hours. Default: false.
    #[serde(default)]
    pub after_hours: Option<bool>,
    /// Set to true to fill intervals without trades with the previous price, so that no bar is missing. Default: false.
    #[serde(default)]
    pub force_fill: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IexMarketSnapshotArgs {
    /// 1 to 100 US stock or ETF symbols, for example ["AAPL", "MSFT"]. Omit it only when every symbol is needed, and then set columns.
    #[serde(default)]
    pub tickers: Option<Vec<String>>,
    /// Fields to return, 1 to 32 names such as ticker, tngoLast and prevClose. Set it when tickers is omitted, because all fields of every symbol are too large for one result. Default: all fields.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquityRealtimeSnapshotArgs {
    /// One US stock or ETF symbol, for example AAPL. Use either ticker or tickers, not both.
    #[serde(default)]
    pub ticker: Option<String>,
    /// 1 to 100 US stock or ETF symbols, for example ["AAPL", "MSFT"]. Mutually exclusive with ticker.
    #[serde(default)]
    pub tickers: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquityIntradayPricesArgs {
    /// US stock or ETF symbol, for example AAPL. Write share classes with a hyphen, for example BRK-B.
    pub ticker: String,
    /// First day to include, as YYYY-MM-DD. Omit both dates for the latest session.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Last day to include, as YYYY-MM-DD. Default: today.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Bar length as a whole number followed by min or hour, for example 1min, 45min or 4hour. Day intervals are not supported. Default: 5min.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    /// Set to true to add bars from before and after regular trading hours, including overnight. Default: false.
    #[serde(default)]
    pub after_hours: Option<bool>,
    /// Set to true to fill intervals without trades with the previous price, so that no bar is missing. Default: false.
    #[serde(default)]
    pub force_fill: Option<bool>,
    /// Fields to return, 1 to 32 names from open, high, low, close and volume. date is always included. Default: all except volume.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoatsSnapshotArgs {
    /// One US stock or ETF symbol, for example AAPL. Use either ticker or tickers, not both.
    #[serde(default)]
    pub ticker: Option<String>,
    /// 1 to 100 US stock or ETF symbols, for example ["AAPL", "MSFT"]. Mutually exclusive with ticker.
    #[serde(default)]
    pub tickers: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BoatsPricesArgs {
    /// US stock or ETF symbol, for example AAPL. Write share classes with a hyphen, for example BRK-B.
    pub ticker: String,
    /// First day to include, as YYYY-MM-DD. Omit both dates for the latest overnight session.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Last day to include, as YYYY-MM-DD. The session that ends that morning is included.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Bar length as a whole number followed by min or hour, for example 1min, 45min or 4hour. Day intervals are not supported. Default: 5min.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    /// Accepted by Tiingo but has no effect, because BOATS only trades overnight.
    #[serde(default)]
    pub after_hours: Option<bool>,
    /// Fields to return, 1 to 32 names from open, high, low, close and volume. date is always included. Default: all except volume.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    /// Set to true to fill intervals without trades with the previous price, so that no bar is missing. Default: false.
    #[serde(default)]
    pub force_fill: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FundMetadataArgs {
    /// Mutual fund or ETF symbol, for example VFINX or SPY.
    pub ticker: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FundFeeMetricsArgs {
    /// Mutual fund or ETF symbol, for example VFINX or SPY.
    pub ticker: String,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchTiingoAssetsArgs {
    /// Ticker or name text to search for, from 1 to 256 characters. Give either query or isin, not both.
    #[serde(default)]
    pub query: Option<String>,
    /// ISIN to look up, 12 characters such as US0378331005. Give either query or isin, not both. The other filters work only with query, because Tiingo does not document them for an ISIN lookup.
    #[serde(default)]
    pub isin: Option<String>,
    /// Set to true to match the whole ticker only and skip names. Default: false.
    #[serde(default)]
    pub exact_ticker_match: Option<bool>,
    /// Set to true to include symbols that no longer trade. Default: false.
    #[serde(default)]
    pub include_delisted: Option<bool>,
    /// Most results to return, 1 to 100. Default: 10.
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
    /// 1 to 100 platform codes, for example ["aavev2"]. Default: all platforms.
    #[serde(default)]
    pub platform_codes: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoYieldPoolsArgs {
    /// 1 to 100 pool codes, for example ["aavev2_usdc"]. Default: all pools.
    #[serde(default)]
    pub pool_codes: Option<Vec<String>>,
    /// 1 to 100 platform codes from get_crypto_yield_platforms, for example ["aavev2"]. Default: all platforms.
    #[serde(default)]
    pub platform_codes: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoYieldTicksArgs {
    /// 1 to 100 pool codes from get_crypto_yield_pools, for example ["aavev2_usdc"]. Default: all pools.
    #[serde(default)]
    pub pool_codes: Option<Vec<String>>,
    /// 1 to 100 platform codes from get_crypto_yield_platforms, for example ["aavev2"]. Default: all platforms.
    #[serde(default)]
    pub platform_codes: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoYieldMetricsArgs {
    /// One pool code from get_crypto_yield_pools, for example aavev2_usdc.
    pub pool_code: String,
    /// First day to include, as YYYY-MM-DD. Always pass it.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Last day to include, as YYYY-MM-DD. Default: the newest reading.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Bar length as a whole number followed by min, hour or day, for example 45min, 4hour or 2day. Default: 5min.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForexQuoteArgs {
    /// Currency pair or metal without a slash, base currency first, for example eurusd or xauusd.
    pub ticker: String,
    /// Price feed to read. false, or leaving it out, uses FX Interbank, the consolidated feed. true uses the older legacy feed, which covers fewer pairs. A compliance-tier account must send true, or Tiingo returns an entitlement error.
    #[serde(default)]
    pub legacy: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForexQuotesArgs {
    /// 1 to 100 currency pairs or metals without a slash, for example ["eurusd", "gbpusd"].
    pub tickers: Vec<String>,
    /// Price feed to read. false, or leaving it out, uses FX Interbank, the consolidated feed. true uses the older legacy feed, which covers fewer pairs. A compliance-tier account must send true, or Tiingo returns an entitlement error.
    #[serde(default)]
    pub legacy: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForexPricesArgs {
    /// Currency pair or metal without a slash, base currency first, for example eurusd or xauusd.
    pub ticker: String,
    /// First day to include, as YYYY-MM-DD. Omit both dates for today.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Last day to include, as YYYY-MM-DD. Default: today.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Bar length as a whole number followed by min or hour, for example 1min, 45min or 4hour. 1day is also accepted, but no other day intervals. Default: 5min.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    /// Price feed to read. false, or leaving it out, uses FX Interbank, the consolidated feed. Its history starts on 2026-12-07, and Tiingo fills earlier dates from the legacy feed. true uses only the legacy feed, which covers fewer pairs. A compliance-tier account must send true, or Tiingo returns an entitlement error.
    #[serde(default)]
    pub legacy: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForexMetadataArgs {
    /// Tickers to keep, 1 to 100 values such as eurusd or xauusd. Letter case does not matter. This server filters the list, because Tiingo has no filter for it. Omit it for the whole catalog.
    #[serde(default)]
    pub tickers: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoQuoteArgs {
    /// 1 to 100 crypto pairs separated by commas and without a slash, for example btcusd,ethusd. Always pass it, because Tiingo rejects a request without it.
    #[serde(default)]
    pub tickers: Option<String>,
    /// Bar length as a whole number followed by min, hour or day, for example 45min, 4hour or 2day. Default: 5min.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    /// Exchanges to use, 1 to 100 codes such as GDAX or POLONIEX. Upper and lower case are kept as written. Default: all exchanges that Tiingo combines.
    #[serde(default)]
    pub exchanges: Option<Vec<String>>,
    /// Send true to add exchangeData, the same data for each exchange. Omit it to get only the combined data.
    #[serde(default)]
    pub include_raw_exchange_data: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoTopOfBookArgs {
    /// Crypto pairs to read, 1 to 100 values such as btcusd. Letter case does not matter.
    pub tickers: Vec<String>,
    /// Exchanges to read, 1 to 100 codes such as GDAX or POLONIEX. Codes are sent exactly as given. Omit it to let Tiingo choose the exchanges.
    #[serde(default)]
    pub exchanges: Option<Vec<String>>,
    /// Send true to add exchangeData, the same data for each exchange. Omit it to get only the combined data.
    #[serde(default)]
    pub include_raw_exchange_data: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoPricesArgs {
    /// 1 to 100 crypto pairs separated by commas and without a slash, for example btcusd,ethusd.
    pub tickers: String,
    /// First day to include, as YYYY-MM-DD. Days are in UTC. Omit both dates for today.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Day to stop at, as YYYY-MM-DD in UTC. It is included for 1day bars. Shorter bars stop at 00:00 on that day, so give the next day to include all of it. Default: now.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Bar length as a whole number followed by min, hour or day, for example 45min, 4hour or 2day. Default: 5min.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub resample_freq: Option<IntradayResample>,
    /// Exchanges to use, 1 to 100 codes such as GDAX or POLONIEX. Upper and lower case are kept as written. Default: all exchanges that Tiingo combines.
    #[serde(default)]
    pub exchanges: Option<Vec<String>>,
    /// Send true to add exchangeData, the same data for each exchange. Omit it to get only the combined data.
    #[serde(default)]
    pub include_raw_exchange_data: Option<bool>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CryptoMetadataArgs {
    /// Up to 100 crypto pairs separated by commas, for example btcusd,ethusd. Default: every pair.
    #[serde(default)]
    pub tickers: Option<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewsArgs {
    /// Symbols separated by commas, for example AAPL,MSFT. Articles that mention any of them match.
    #[serde(default)]
    pub tickers: Option<String>,
    /// Topic tags separated by commas. Tiingo currently ignores this filter, so check the tags field of each article instead.
    #[serde(default)]
    pub tags: Option<String>,
    /// Source websites separated by commas, for example reuters.com,bloomberg.com.
    #[serde(default)]
    pub source: Option<String>,
    /// Earliest publication day, as YYYY-MM-DD.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Day to stop at, as YYYY-MM-DD. Tiingo stops at 00:00 UTC on that day, so give the next day to include all of it. Default: now.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Most articles to return, up to 1,000. Default: 100.
    #[serde(default)]
    #[schemars(schema_with = "nullable_integer_schema")]
    pub limit: Option<u32>,
    /// Number of articles to skip, for reading the next page. Default: 0.
    #[serde(default)]
    #[schemars(schema_with = "nullable_integer_schema")]
    pub offset: Option<u32>,
    /// Order of the articles, newest first: publishedDate, or crawlDate for when Tiingo found the article. Use crawlDate to collect new articles without gaps. Default: publishedDate.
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
    /// Company ticker, for example AAPL, or its permaTicker, for example US000000000038. The permaTicker also finds delisted companies whose ticker was reused.
    pub ticker: String,
    /// First day to include, as YYYY-MM-DD.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Last day to include, as YYYY-MM-DD. Default: the latest period.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Set to true for the figures as first published, dated by SEC filing date, which avoids later corrections in a backtest. false gives the latest corrected figures, dated by the end of the period. Default: false.
    #[serde(default)]
    pub as_reported: Option<bool>,
    /// date for oldest first or -date for newest first. Other fields are rejected. Default: newest first.
    #[serde(default)]
    pub sort: Option<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DailyFundamentalsArgs {
    /// Company ticker, for example AAPL, or its permaTicker, for example US000000000038. The permaTicker also finds delisted companies whose ticker was reused.
    pub ticker: String,
    /// First day to include, as YYYY-MM-DD.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Last day to include, as YYYY-MM-DD. Default: the latest day.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Metrics to return, 1 to 32 names from marketCap, enterpriseVal, peRatio, pbRatio and trailingPEG1Y. date is always included, and Tiingo rejects it here. Default: all metrics.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
    /// Field to sort by, with a leading - for descending order, for example -date. Default: oldest first.
    #[serde(default)]
    pub sort: Option<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompanyMetaArgs {
    /// 1 to 100 company tickers separated by commas, for example AAPL,MSFT.
    pub tickers: String,
    /// Fields to ask for, 1 to 32 names such as ticker, sector or industry. Tiingo currently ignores it and returns all fields. Default: all fields.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DistributionsByExDateArgs {
    /// The ex-date to look up, as YYYY-MM-DD. Default: today.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub ex_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DividendsArgs {
    /// Stock, ETF or mutual fund symbol, for example AAPL, SPY or VFINX. Write share classes with a hyphen, for example BRK-B.
    pub ticker: String,
    /// Earliest ex-date to include, as YYYY-MM-DD. Default: the start of the history.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Latest ex-date to include, as YYYY-MM-DD. Default: no limit.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DividendYieldArgs {
    /// Stock, ETF or mutual fund symbol, for example AAPL, SPY or VFINX. Write share classes with a hyphen, for example BRK-B.
    pub ticker: String,
    /// First day to include, as YYYY-MM-DD.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Last day to include, as YYYY-MM-DD. Default: the latest day.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
    /// Metrics to return, 1 to 32 names. trailingDiv1Y is the only one. date is always included, and Tiingo rejects it here. Default: all metrics.
    #[serde(default)]
    pub columns: Option<Vec<String>>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitsArgs {
    /// Stock, ETF or mutual fund symbol, for example AAPL, SPY or VFINX. Write share classes with a hyphen, for example BRK-B.
    pub ticker: String,
    /// Earliest ex-date to include, as YYYY-MM-DD. Default: the start of the history.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub start_date: Option<chrono::NaiveDate>,
    /// Latest ex-date to include, as YYYY-MM-DD. Default: no limit.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub end_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SplitsByExDateArgs {
    /// The ex-date to look up, as YYYY-MM-DD. Default: today.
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
    /// Live feed to open. consolidated has US stocks and ETFs, 24 hours a day and 5 days a week, and is the right choice for most stock questions. iex is only for fields that come from the IEX exchange. crypto has trades and quotes from crypto exchanges. forex has quotes for currency pairs and metals. boats has overnight quotes and trades from the BOATS venue and needs the BOATS Real-time add-on.
    #[schemars(schema_with = "market_data_service_schema")]
    pub service: MarketDataService,
    /// Symbols to follow, 1 to 100, without repeats. Stocks and ETFs use the ticker, with a hyphen for share classes, such as AAPL or BRK-A. Crypto and forex use the pair without a separator, such as btcusd or eurusd. Letter case does not matter. Wildcards are not accepted.
    pub symbols: Vec<String>,
    /// Kind of updates to receive. It also sets the order of the values in payload.data. Omit it for the default level.
    ///
    /// consolidated: 6 (default) is the reference price, [time, symbol, price]. 4 adds estimated liquidity, [time, symbol, spread, bidSize, bidPrice, referencePrice, askPrice, askSize].
    ///
    /// iex: 6 (default) is the reference price, [time, symbol, price]. 0 is every IEX update and 5 is filtered quotes and trades; both need an IEX agreement and use [T, Q or B, time, nanoseconds, symbol, bidSize, bidPrice, midPrice, askPrice, askSize, lastPrice, lastSize, halted, afterHours, sweepOrder, oddLot, nmsRule611].
    ///
    /// crypto: 5 (default) is trades only, [T, symbol, time, exchange, size, price]. 2 also sends quotes, [Q, symbol, time, exchange, bidSize, bidPrice, midPrice, askSize, askPrice].
    ///
    /// forex: 4 (default) is the FX Interbank feed, 5 is the older legacy feed, and 6 is only for accounts with compliance limits. All use [Q, symbol, time, bidSize, bidPrice, midPrice, askSize, askPrice].
    ///
    /// boats: 3 (default) is the only level. Quotes are [Q, time, nanoseconds, symbol, bidSize, bidPrice, midPrice, askPrice, askSize]. Trades (T) and trade breaks (B) are [T or B, time, nanoseconds, symbol, price, size, and 4 sale conditions].
    #[serde(default)]
    pub threshold_level: Option<u8>,
    /// Set it to true only when the user has a market data agreement with IEX. iex levels 0 and 5 require it, and nothing else uses it. The default is false.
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
    /// The id that start_market_data_subscription returned.
    pub subscription_id: String,
    /// The sequence of the last event that you have processed. The default is 0, which starts at the first event. The number confirms that you have every event up to it, so the server may drop those events when it needs room. If you go back to events that were dropped, a validation error names the oldest sequence that is still available.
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
    /// The id that start_market_data_subscription returned.
    pub subscription_id: String,
    /// Symbols to add, in the same format as symbols in start_market_data_subscription, such as ["MSFT"]. A symbol that is already subscribed gives a validation error. The default is an empty list. Give at least one symbol here or in remove_symbols.
    #[serde(default)]
    pub add_symbols: Vec<String>,
    /// Symbols to remove, in the same format, such as ["AAPL"]. A symbol that is not subscribed gives a validation error. The default is an empty list.
    #[serde(default)]
    pub remove_symbols: Vec<String>,
}

#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StopMarketDataSubscriptionArgs {
    /// The id that start_market_data_subscription returned.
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
    // Leave room for the fields around the data and for the notice below.
    const LIMIT: usize = MAX_TOOL_RESULT_BYTES - 1024;
    let mut text = serde_json::to_string_pretty(&value).expect("JSON value serializes");
    // Smaller texts can't reach the limit, even when every character is escaped and the data is repeated.
    if text.len() > LIMIT / 3 {
        let bytes = json_bytes(&value);
        if bytes > LIMIT {
            return error_result(TiingoError::ResultTooLarge { bytes });
        }
        if bytes + json_bytes(&text) > LIMIT {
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

pub(super) fn error_result(error: TiingoError) -> CallToolResult {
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
        // Only the subscription tools set their own hints. All others read from Tiingo.
        let title = route.attr.title.clone();
        route
            .attr
            .annotations
            .get_or_insert_with(|| {
                ToolAnnotations::from_raw(None, Some(true), Some(false), Some(true), Some(true))
            })
            .title = title;
    }
    router
}

#[rmcp::tool_router(router = tool_router)]
impl TiingoServer {
    #[rmcp::tool(
        title = "Stock and fund details",
        description = "Get the name, listing exchange, business description, and first and last price dates of one stock, ETF or mutual fund. \
                       Use it to confirm that Tiingo covers a symbol and which dates get_stock_prices can return. \
                       For sector, industry or SIC code use get_company_meta, to find a symbol from a name or ISIN use search_tiingo_assets, and to list many symbols use get_supported_tickers. \
                       Null startDate and endDate values mean that Tiingo has no prices for the symbol. \
                       An unknown symbol returns a not_found error.",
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
        title = "Daily price history",
        description = "Get daily, weekly, monthly or yearly price history for one stock, ETF or mutual fund. \
                       Each row has raw and adjusted open, high, low, close and volume, plus divCash and splitFactor. Adjusted values account for splits and dividends. \
                       For bars within a day use get_equity_intraday_prices, for the price right now use get_equity_realtime_snapshot, and for every symbol on the latest day use get_bulk_eod_prices. \
                       Pass start_date for history. With no dates only the latest day is returned, and with only end_date the full history is returned, which can be several megabytes. \
                       Rows are oldest first unless sort is set. \
                       Most US prices arrive by 5:45 PM ET and can be corrected until 8 PM. Mutual fund values arrive after midnight. \
                       An unknown symbol returns a not_found error.",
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
        title = "Latest daily prices for all symbols",
        description = "Get the newest end-of-day prices of all symbols at once, in pages of 10,000 rows unless limit is set. \
                       The result has three parts. prices holds one page with the raw and adjusted values of each symbol. totalRows is the number of rows before paging. historyRefreshTickers lists every symbol that just had a dividend or split, so its stored history must be downloaded again. \
                       Use it to refresh a local price store once a day, or to scan the whole market with a few columns. \
                       For chosen symbols use get_stock_prices, and for current prices use get_equity_realtime_snapshot. \
                       The complete list has about 63,000 rows. \
                       After the US close it can hold only the symbols whose new prices have arrived, sometimes fewer than 7,000, so check totalRows and the date of each row. \
                       Every page downloads the whole file again, so ask for few large pages.",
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
        title = "Listing details for all symbols",
        description = "Get the permanent identifiers (permaTicker and OpenFIGI) and listing details of every symbol in one call, limited to the columns you choose. \
                       Use it only to build a local symbol table that stays correct when a ticker changes. \
                       Tiingo turns this dataset on for some accounts only, and other accounts get a not_found error even when the request is correct. \
                       After that error, do not retry. \
                       Use get_supported_tickers for the public symbol list, search_tiingo_assets to find one symbol and its permaTicker, or get_stock_metadata for the details of one symbol.",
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
        title = "Supported symbol list",
        description = "List the stocks, ETFs and mutual funds in Tiingo's public ticker file, with exchange, asset type, price currency, and first and last price dates. \
                       Use it to browse or count a whole exchange or asset type. \
                       To find one asset by name use search_tiingo_assets, and for details about a known ticker use get_stock_metadata. \
                       The result has tickers and totalMatches, the number of matching rows before paging. \
                       Filters are combined. \
                       Without filters it lists about 110,000 rows, 100 at a time. \
                       Symbols that no longer trade are included and have an old endDate, and a ticker that was used twice has two rows. \
                       The API key is not needed and is not sent. \
                       Every call downloads the whole file again, about 0.8 MB, so ask for one large page instead of many small ones.",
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
        title = "IEX price for one symbol",
        description = "Get the latest IEX exchange record for one US stock or ETF, with Tiingo's reference price (tngoLast), previous close, day open, high and low, and volume. \
                       Use it only when IEX data is specifically wanted. For a current stock price use get_equity_realtime_snapshot, which combines several trading venues and also covers overnight hours. \
                       For several symbols on IEX use get_iex_market_snapshot. \
                       The last trade, bid and ask fields are null unless the account has an IEX market data agreement. \
                       The result is a list with one row, or an empty list for an unknown symbol.",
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
        title = "IEX intraday bars",
        description = "Get open, high, low and close bars in minutes or hours for one US stock or ETF, from the IEX exchange only. \
                       Use it when IEX data is specifically wanted. \
                       For most intraday charts use get_equity_intraday_prices, which combines several trading venues and has overnight bars, and for daily or longer bars use get_stock_prices. \
                       With no dates the latest session is returned. \
                       Bar times are in UTC. \
                       Bars aren't adjusted for splits or dividends, and volume counts IEX trades only. \
                       One call returns at most 10,000 bars and keeps the newest, so request long ranges in parts. \
                       An unknown symbol returns a not_found error.",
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
        title = "IEX prices for many symbols",
        description = "Get the latest IEX exchange records for several US stocks and ETFs, or for every symbol, in one call. \
                       Each row has Tiingo's reference price (tngoLast), previous close, day open, high and low, and volume. \
                       Use it only when IEX data is specifically wanted. For current prices use get_equity_realtime_snapshot, which combines several trading venues, and for one symbol on IEX use get_realtime_price. \
                       The last trade, bid and ask fields are null unless the account has an IEX market data agreement. \
                       The full record of every symbol is too large for one result, so without tickers also set columns, for example ticker and tngoLast. \
                       Unknown symbols are left out of the result.",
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
        title = "Current stock prices",
        description = "Get the current price of one, several or all US stocks and ETFs, combined from several trading venues. \
                       This is the default tool for a current stock price, and it also covers the night, from Sunday 8 PM to Friday 8 PM ET. \
                       Each row has the reference price (tngoLast), previous close, day open, high, low and volume. \
                       Fields that start with lq estimate the bid, ask and spread, and are not quotes you can trade on. \
                       For bars use get_equity_intraday_prices, for IEX records use get_iex_market_snapshot, and for tradable overnight quotes use get_boats_snapshot. prevClose changes to the new close at 8 PM ET, and a null prevDate means that it is still a temporary value. \
                       Without ticker and tickers the whole market is returned, about 18,000 rows and 5 MB. \
                       Unknown symbols are left out of the result.",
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
        title = "Intraday stock bars",
        description = "Get open, high, low and close bars in minutes or hours for one US stock or ETF, combined from several trading venues. \
                       This is the default tool for intraday charts. \
                       For daily or adjusted history use get_stock_prices, for IEX bars only use get_intraday_prices, and for bars from the BOATS overnight venue use get_boats_prices. \
                       With no dates the latest session is returned. \
                       Bar times are in UTC. \
                       Bars aren't adjusted for splits or dividends. \
                       To include volume, set columns to open,high,low,close,volume. \
                       Minute history starts around 2017, and overnight bars start in July 2026. \
                       One call returns at most 10,000 bars and keeps the newest, so request long ranges in parts. \
                       An unknown symbol returns a not_found error.",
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
        title = "BOATS overnight quotes",
        description = "Get the latest overnight quotes and trades from Blue Ocean ATS (BOATS), a US venue that is open from 8:00 PM to 3:59 AM ET, Sunday to Thursday. \
                       Each row has the venue's own bid, ask, midpoint, last trade and sizes, plus the session's open, high, low and volume. \
                       Use it when tradable overnight quotes are needed. For an overnight or daytime reference price use get_equity_realtime_snapshot, which needs no add-on. \
                       BOATS is a paid Tiingo add-on, and accounts without it get an entitlement error. \
                       At 8 PM ET prevClose changes to that day's official close. Until it is available, prevClose holds the last trade before 8 PM and prevDate is null. \
                       Omit both ticker and tickers only when every symbol on the venue is needed.",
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
        title = "BOATS overnight bars",
        description = "Get overnight open, high, low and close bars in minutes or hours for one US stock or ETF from Blue Ocean ATS (BOATS), a venue that is open from 8:00 PM to 3:59 AM ET, Sunday to Thursday. \
                       Use it when bars from this venue are needed. For overnight and daytime bars combined from several venues use get_equity_intraday_prices, which needs no add-on, and for the latest BOATS quote use get_boats_snapshot. \
                       With no dates the latest overnight session is returned, and an end_date includes the session that ends at 3:59 AM ET on that day. \
                       BOATS is a paid Tiingo add-on, and accounts without it get an entitlement error.",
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
        title = "Fund details and expense ratio",
        description = "Get the name, description, share class and current net expense ratio of one mutual fund or ETF, together with the same details for its other share classes. \
                       The ratio is a decimal, so 0.0014 means 0.14 percent. \
                       Use it to see what a fund costs today and to compare its share classes. \
                       For past expense ratios and the full list of fees use get_fund_fee_metrics, and for fund prices use get_stock_prices. \
                       Tiingo offers fund fee data to enterprise and institutional accounts, and other accounts get an entitlement error.",
        output_schema = structured_output_schema()
    )]
    async fn get_fund_metadata(
        &self,
        Parameters(args): Parameters<FundMetadataArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_fund_metadata(&args.ticker).await)
    }

    #[rmcp::tool(
        title = "Fund fee history",
        description = "Get the fee history of one mutual fund or ETF, with one row for each prospectus date. \
                       Each row has the net and gross expense ratio, management and 12b-1 fees, sales loads, redemption and account fees, fee waivers and portfolio turnover. \
                       Ratios are decimals, so 0.0014 means 0.14 percent. \
                       There is no date filter, and every prospectus date is returned. \
                       Use it to see how fees changed or what an expense ratio is made of. \
                       For only the current net expense ratio and the other share classes use get_fund_metadata. \
                       Tiingo offers fund fee data to enterprise and institutional accounts, and other accounts get an entitlement error.",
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
        title = "Search for a symbol",
        description = "Find stocks, ETFs and mutual funds by ticker, by name or by ISIN, and get the symbol that the other tools need. \
                       Use it first when only a company name, a partial ticker or an ISIN is known. Each match has the ticker, name, asset type, active status, country, permaTicker and OpenFIGI identifier. \
                       For the full details of a known symbol use get_stock_metadata, and to list symbols by exchange or type use get_supported_tickers. Crypto and currency pairs are not covered, so use get_crypto_metadata or get_forex_metadata for those. \
                       Delisted symbols are left out unless include_delisted is true. \
                       No match returns an empty list.",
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
        title = "Check the Tiingo connection",
        description = "Check that this server can reach Tiingo and that Tiingo accepts the \
            configured API key. Use it first when you set up the server, or when another tool \
            returns an authentication, configuration or transport error. It takes no input and \
            returns Tiingo's confirmation message. A missing key gives a configuration error, and \
            a rejected key gives an authentication error. A success says nothing about access to \
            data: any single dataset can still return an entitlement error, because that depends \
            on your Tiingo plan.",
        output_schema = structured_output_schema()
    )]
    async fn check_tiingo_connection(
        &self,
        Parameters(_args): Parameters<ConnectionCheckArgs>,
    ) -> CallToolResult {
        tool_result(self.client.check_tiingo_connection().await)
    }

    #[rmcp::tool(
        title = "Crypto lending platforms",
        description = "List the crypto lending platforms that Tiingo covers, such as Aave and Compound, with their name, blockchain network and platformCode. \
                       Call it first when working with lending rates, because its codes are the platform_codes that get_crypto_yield_pools and get_crypto_yield_ticks accept. \
                       It returns no rates. For current rates use get_crypto_yield_ticks, and for past rates use get_crypto_yield_metrics. \
                       The full list is short, fewer than ten platforms.",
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
        title = "Crypto lending pools",
        description = "List crypto lending pools with their poolCode, platform, and the currencies used for borrowing and supplying. \
                       Use it to find a poolCode, such as aavev2_usdc, for get_crypto_yield_metrics or get_crypto_yield_ticks. \
                       It returns no rates. For current rates use get_crypto_yield_ticks, for past rates use get_crypto_yield_metrics, and to find platform codes use get_crypto_yield_platforms. \
                       Omit both filters to get every pool, about 30 rows.",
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
        title = "Latest crypto lending rates",
        description = "Get the most recent borrow rate, supply rate, and total borrowed, supplied and available amounts for crypto lending pools. \
                       Use it to compare current lending rates across pools or platforms. \
                       For how a pool's rates changed over time use get_crypto_yield_metrics. \
                       Rates are decimals, so multiply by 100 for a percentage. \
                       Amounts are in the pool's own currency, which get_crypto_yield_pools lists. \
                       Check the date in each row, because Tiingo's readings can be weeks old. \
                       Omit both filters to get every pool, about 30 rows.",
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
        title = "Crypto lending rate history",
        description = "Get the past borrow rates, supply rates and liquidity of one crypto lending pool as open, high, low and close values for each interval. \
                       Use it to see how a pool changed over time. \
                       For the latest rates of many pools use get_crypto_yield_ticks, and to find pool codes use get_crypto_yield_pools. \
                       Always pass start_date, because a call without dates or a range without readings returns an empty list. \
                       Tiingo's readings can run weeks behind, so take the date of the newest reading from get_crypto_yield_ticks and end the range there. \
                       One row takes about 1.4 KB, so set resample_freq to 1day for ranges longer than a few days. \
                       Rates are decimals, so multiply by 100 for a percentage.",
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
        title = "Current forex quote",
        description = "Get the current bid, ask, sizes and midpoint for one currency pair, or for a metal such as gold (xauusd). \
                       For several pairs in one call use get_forex_quotes, for past rates use get_forex_prices, and to look up the available pairs use get_forex_metadata. \
                       The result is a list with one row, and quoteTimestamp shows when the quote was made. Markets close on weekends and some currencies trade rarely, so a quote can be old. \
                       An unknown pair returns an empty list. Reversed pairs such as usdeur are not created automatically.",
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
        title = "Current forex quotes for many pairs",
        description = "Get the current bid, ask, sizes and midpoint for 1 to 100 currency pairs or metals in one call. \
                       Use it to compare pairs or fill a table, because it counts as one request. For a single pair get_forex_quote returns the same fields, for past rates use get_forex_prices, and to look up the available pairs use get_forex_metadata. \
                       Each row has a quoteTimestamp, because some currencies trade rarely and their quote can be old. \
                       Unknown pairs are left out of the result without an error.",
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
        title = "Forex price history",
        description = "Get past exchange rates for one currency pair or metal as open, high, low and close bars. \
                       Bars are built from the midpoint between bid and ask, so there is no volume, and intervals without a change can be missing. \
                       For the current rate use get_forex_quote. For crypto pairs such as btcusd use get_crypto_prices. \
                       Pass dates and an interval for history. With no dates only today's 5-minute bars are returned. \
                       Long ranges are cut off after about 6,900 bars and keep the oldest, so use 1day for long periods or request them in parts. \
                       History starts on 2020-01-01, and a range that ends earlier is rejected. An unknown pair returns an empty list.",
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
        title = "Currency pair list",
        description = "List the currency pairs and metals that Tiingo covers, with ticker, base \
            currency, quote currency, name and description. Use it to find the ticker that \
            get_forex_quote, get_forex_quotes and get_forex_prices need, because \
            search_tiingo_assets does not cover currency pairs. The list also has some \
            reference symbols, such as us100usd, which are not official index values. It \
            returns no prices. Without tickers it returns the whole catalog, about 34 KB. \
            Unknown tickers are left out without an error, so compare the result with your \
            request.",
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
        title = "Current crypto prices",
        description = "Get the current price of 1 to 100 crypto pairs, as today's price bars. \
                       The close of the last bar is the latest price. \
                       Always pass tickers, because Tiingo rejects a request without them. \
                       Prices are averaged across exchanges and weighted by volume, and each bar also has volume and trade count. \
                       For past dates use get_crypto_prices, for the bid and ask use get_crypto_top_of_book, and to find pair symbols use get_crypto_metadata. \
                       The day starts at midnight UTC and bars are 5 minutes long unless resample_freq is set, so set 1day for one row per pair. \
                       Unknown pairs are left out of the result.",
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
        title = "Crypto bid and ask",
        description = "Get the best bid and best ask across exchanges for 1 to 100 crypto pairs, \
            with sizes, exchange names and the last trade. Tiingo marks this endpoint as \
            deprecated, because prices from different exchanges can disagree: the best bid can be \
            above the best ask. Use it only when you need bid and ask prices. For the last price \
            use get_crypto_quote, and for history use get_crypto_prices. Unknown pairs are \
            left out without an error, so compare the result with your request. Set \
            include_raw_exchange_data to see the quote of each exchange.",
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
        title = "Crypto price history",
        description = "Get past prices for 1 to 100 crypto pairs as open, high, low and close bars with volume and trade count. \
                       Prices are averaged across exchanges and weighted by volume, unless exchanges is set. \
                       Use it for charts and returns over time. For only the latest price use get_crypto_quote, and to find pair symbols use get_crypto_metadata. \
                       Pass start_date, end_date and resample_freq for history. With no dates only the current UTC day is returned in 5-minute bars. \
                       Long ranges are cut off after about 5,000 bars and keep the oldest, so use 1day for long periods or request them in parts. \
                       Unknown pairs are left out of the result.",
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
        title = "Crypto pair list",
        description = "List crypto pairs with their symbol, base currency, quote currency and name. \
                       Use it to find the right symbol, such as btcusd, before calling get_crypto_quote or get_crypto_prices. It returns no prices and doesn't list exchanges. \
                       For stocks and funds use search_tiingo_assets, and for currency pairs use get_forex_metadata. \
                       Pass tickers to check a few pairs. Without tickers it returns every pair, more than 7,000 rows and about 750 KB. \
                       Unknown pairs are left out of the result.",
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
        title = "Search financial news",
        description = "Search recent financial news by ticker, source website and publication date. \
                       Each article has its title, link, short description, source, tickers, tags, and publishedDate and crawlDate in UTC. The full text is not included, and neither is a sentiment score. \
                       Use it to find what was reported about a company or topic. For company figures use get_financial_statements, and for the list of downloadable archive files use get_news_bulk_files. \
                       Articles are newest first, 100 at a time unless limit is set, so use offset to read further. \
                       News needs a paid Tiingo plan, which covers about the last three months. A request for older dates returns the oldest available articles instead of an error, so check publishedDate.",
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
        title = "News archive files",
        description = "List the files in Tiingo's bulk news archive, with ID, file name, batch type (base or incremental), date range and file sizes in bytes. \
                       Use it to plan a full news import. \
                       To read or filter single articles use get_news. \
                       Tiingo opens the archive to institutional customers only, and other accounts get an entitlement error. \
                       The start date is included in a file and the end date is not. \
                       This tool does not download files, and it leaves out Tiingo's download links because they contain your API key. \
                       To fetch a file, request https://api.tiingo.com/tiingo/news/bulk_download/<id> with your own key.",
        output_schema = structured_output_schema()
    )]
    async fn get_news_bulk_files(
        &self,
        Parameters(_args): Parameters<NewsBulkFilesArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_news_bulk_files().await)
    }

    #[rmcp::tool(
        title = "Fundamental metric definitions",
        description = "List every metric used in Tiingo's fundamentals data, about 85 rows, with its dataCode, name, description, statement type and unit. \
                       Use it to understand the dataCode values that get_financial_statements returns, such as what a code measures and whether it is in dollars or percent. \
                       It returns no company figures. For those use get_financial_statements, or get_daily_fundamentals for market value and price ratios. \
                       For a short list of common metrics without a request, read the tiingo://fundamentals/definitions resource.",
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
        title = "Financial statements",
        description = "Get the quarterly and annual income statement, balance sheet, cash flow statement and key ratios of one company. \
                       Each period has a year, a quarter and a list of dataCode and value pairs. \
                       Quarter 0 is the full year, and get_fundamentals_definitions explains the codes. \
                       For market value, P/E and other figures that change with the share price use get_daily_fundamentals, and for sector and industry use get_company_meta. \
                       Pass start_date, because without dates the full history is returned, which can be more than 600 KB. \
                       Periods are newest first unless sort is set. \
                       Fundamentals are a paid add-on. \
                       Without it only three years of data for the Dow 30 companies are available, for evaluation, and a request for another company can fail with an HTTP 400 error. \
                       ETFs and funds are not covered.",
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
        title = "Daily valuation ratios",
        description = "Get the daily market value, enterprise value, P/E, P/B and trailing PEG ratio of one company. \
                       Use it for valuation today or over time. \
                       For revenue, profit and other reported figures use get_financial_statements, for dividend yield use get_dividend_yield, and for share prices use get_stock_prices. \
                       Pass start_date, because without dates every day since the 1990s can be returned, about 1.5 MB. \
                       To get only the latest values, use a start_date a few days ago. \
                       Rows are oldest first unless sort is set. \
                       Fundamentals are a paid add-on. \
                       Without it only three years of data for the Dow 30 companies are available, for evaluation, and a request for another company can fail with an HTTP 400 error. \
                       ETFs and funds are not covered.",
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
        title = "Company sector and industry",
        description = "Get the sector, industry, SIC code, location, reporting currency, website and SEC filings link of 1 to 100 companies. \
                       Use it to group or compare companies by business. \
                       For the exchange, description and price dates of one symbol use get_stock_metadata, and to find a symbol from a name use search_tiingo_assets. statementLastUpdated and dailyLastUpdated show when the data behind get_financial_statements and get_daily_fundamentals last changed. \
                       Unknown tickers are left out of the result without an error. \
                       This data belongs to the paid fundamentals add-on. \
                       Without it only the Dow 30 companies are available, for evaluation, and a request for another company can fail with an HTTP 400 error.",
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
        title = "Dividends by ex-date",
        description = "Get the dividends and other cash distributions of all stocks, ETFs and mutual funds that have the same ex-date, the first day on which a buyer no longer receives the payment. \
                       Each row has the ticker, amount, frequency code, and declaration, record and payment dates. \
                       Use it to see which companies go ex-dividend on a given day, including announced future days, whose details can still change. For the history of one symbol use get_dividends. \
                       Without ex_date it returns today's distributions. \
                       Tiingo turns this dataset on by request for paid accounts, and other accounts get an entitlement error. The divCash column of get_stock_prices needs no extra access.",
        output_schema = structured_output_schema()
    )]
    async fn get_distributions_by_ex_date(
        &self,
        Parameters(args): Parameters<DistributionsByExDateArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_distributions_by_ex_date(args.ex_date).await)
    }

    #[rmcp::tool(
        title = "Dividend history",
        description = "Get the dividends and other cash distributions of one stock, ETF or mutual fund, with the amount, frequency code, and ex, record, payment and declaration dates. \
                       Use it for dividend history and announced payments of one symbol. For all symbols on one ex-date use get_distributions_by_ex_date, and for the yield over time use get_dividend_yield. \
                       Without dates the full history is returned. Declaration, record and payment dates generally start around 2020. \
                       Tiingo turns this dataset on by request for paid accounts, and other accounts get an entitlement error. In that case use the divCash column of get_stock_prices, which has the amount on each ex-date.",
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
        title = "Dividend yield history",
        description = "Get the daily dividend yield of one stock, ETF or mutual fund, based on the dividends of the past year (trailingDiv1Y). \
                       The yield is a decimal, so 0.004 means 0.4 percent. \
                       Use it to compare income or follow a yield over time. For the payments themselves use get_dividends, and for P/E and other ratios use get_daily_fundamentals. \
                       Pass start_date, because without dates the full history is returned, which can be close to 800 KB. For only the latest yield, use a start_date one month ago, because the data can be a few weeks behind. \
                       An unknown symbol returns an empty list.",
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
        title = "Split history",
        description = "Get the stock splits of one stock, ETF or mutual fund, with the ex-date, splitFrom, splitTo, splitFactor (splitTo divided by splitFrom) and a status of a for active or c for cancelled. \
                       Use it for the split history of one symbol. For all symbols that split on one day use get_splits_by_ex_date, and for prices that are already adjusted for splits use get_stock_prices. \
                       Without dates the full history is returned, including announced future splits. \
                       Tiingo turns this dataset on by request for paid accounts, and other accounts get an entitlement error. In that case use the splitFactor column of get_stock_prices.",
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
        title = "Splits by ex-date",
        description = "Get the stock splits of all stocks, ETFs and mutual funds that take effect on one ex-date. \
                       Each row has the ticker, splitFrom, splitTo, splitFactor (splitTo divided by splitFrom) and a status of a for active or c for cancelled. \
                       Use it to see which symbols split on a given day, including announced future days. Check the status, because a planned split can be cancelled. For the history of one symbol use get_splits. \
                       Without ex_date it returns today's splits. \
                       Tiingo turns this dataset on by request for paid accounts, and other accounts get an entitlement error. The splitFactor column of get_stock_prices needs no extra access.",
        output_schema = structured_output_schema()
    )]
    async fn get_splits_by_ex_date(
        &self,
        Parameters(args): Parameters<SplitsByExDateArgs>,
    ) -> CallToolResult {
        tool_result(self.client.get_splits_by_ex_date(args.ex_date).await)
    }

    #[rmcp::tool(
        title = "Start live prices",
        description = "Open a live subscription to Tiingo price updates and return its id and \
            state. Use it to follow prices as they change. For one current price, use \
            get_equity_realtime_snapshot, get_crypto_quote or get_forex_quote. After the \
            start, call poll_market_data_subscription in a loop to read events, \
            update_market_data_subscription to change the symbols, and \
            stop_market_data_subscription at the end. At most 8 subscriptions can run at once. \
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
        title = "Read live prices",
        description = "Read the events of a live subscription in arrival order, and wait if there are none yet. \
                       Call it in a loop after start_market_data_subscription, with the sequence of the last event you processed as after_sequence. \
                       The same number returns the same events again. \
                       Each event has a sequence, the symbol, the price data in payload, and the flags duplicate for an exact repeat and outOfOrder for an older time. \
                       An empty list is normal when a market is closed. \
                       If the state is reconnecting, keep polling, but prices sent in that time are lost. \
                       Four states are final, and then you need a new subscription: stopped; expired after 30 minutes, or 5 minutes without a call; data_gap when more than 2,048 events or 8 MiB were not confirmed in time; and failed, with the reason in terminalError.",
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
        title = "Change live price symbols",
        description = "Add symbols to an active live subscription, remove symbols from it, or do \
            both, and return its full symbol list. Use it instead of a second \
            start_market_data_subscription, because the event numbers continue and unread \
            events are kept. The service and level cannot change; for that, stop the \
            subscription and start a new one. From 1 to 100 symbols must remain after the change. \
            An invalid request changes nothing. Removals are sent before additions, and Tiingo \
            must confirm each step within 5 seconds. If only the removals succeed, the error \
            lists the symbols now in effect in appliedSymbols. After such an error, poll the \
            subscription to see whether its state is still active.",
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
        title = "Stop live prices",
        description = "End a live subscription, close its connection to Tiingo, and return its \
            id with the state stopped. Call it when you no longer need the data, because \
            only 8 subscriptions can run at once. To change the symbols, use \
            update_market_data_subscription instead. A stopped subscription cannot be started \
            again. Events that arrived before the stop can still be read with \
            poll_market_data_subscription, but the server forgets the oldest ended \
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
