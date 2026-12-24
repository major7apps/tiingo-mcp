use super::{
    TiingoClient,
    query::{DateRange, IntradayResample, normalize_symbol_list, validate_exchange_list},
};
use crate::error::TiingoError;

fn tickers_query(tickers: Option<&str>) -> Vec<(&'static str, String)> {
    tickers
        .filter(|value| !value.is_empty())
        .map(|value| vec![("tickers", value.to_owned())])
        .unwrap_or_default()
}

fn append_raw_exchange_data(query: &mut Vec<(&'static str, String)>, value: Option<bool>) {
    if let Some(value) = value {
        query.push(("includeRawExchangeData", value.to_string()));
    }
}

impl TiingoClient {
    /// Fetch current crypto prices with optional comma-separated ticker filters.
    pub async fn get_crypto_quote(
        &self,
        tickers: Option<&str>,
    ) -> Result<serde_json::Value, TiingoError> {
        self.get_crypto_quote_with_options(tickers, None, None, None)
            .await
    }

    /// Fetch crypto quotes with validated interval and exchange filters and optional per-exchange data.
    pub async fn get_crypto_quote_with_options(
        &self,
        tickers: Option<&str>,
        resample: Option<IntradayResample>,
        exchanges: Option<&[String]>,
        include_raw_exchange_data: Option<bool>,
    ) -> Result<serde_json::Value, TiingoError> {
        let mut query = tickers_query(tickers);
        if let Some(value) = resample {
            value.validate()?;
            query.push(("resampleFreq", value.as_str().to_owned()));
        }
        if let Some(value) = validate_exchange_list(exchanges)? {
            query.push(("exchanges", value));
        }
        append_raw_exchange_data(&mut query, include_raw_exchange_data);
        self.get_json("current crypto prices", "/tiingo/crypto/prices", &query)
            .await
    }

    /// Fetch the deprecated top-of-book route for one to 100 normalized tickers.
    pub async fn get_crypto_top_of_book(
        &self,
        tickers: &[String],
        exchanges: Option<&[String]>,
        include_raw_exchange_data: Option<bool>,
    ) -> Result<serde_json::Value, TiingoError> {
        let mut query = vec![("tickers", normalize_symbol_list(tickers)?)];
        if let Some(value) = validate_exchange_list(exchanges)? {
            query.push(("exchanges", value));
        }
        append_raw_exchange_data(&mut query, include_raw_exchange_data);
        self.get_json("crypto top of book", "/tiingo/crypto/top", &query)
            .await
    }

    /// Fetch historical crypto bars with the legacy omission behavior.
    pub async fn get_crypto_prices(
        &self,
        tickers: &str,
        range: DateRange,
        resample: Option<IntradayResample>,
    ) -> Result<serde_json::Value, TiingoError> {
        self.get_crypto_prices_with_options(tickers, range, resample, None, None)
            .await
    }

    /// Fetch historical crypto bars with validated interval and ordered exchange filters and optional
    /// per-exchange data.
    pub async fn get_crypto_prices_with_options(
        &self,
        tickers: &str,
        range: DateRange,
        resample: Option<IntradayResample>,
        exchanges: Option<&[String]>,
        include_raw_exchange_data: Option<bool>,
    ) -> Result<serde_json::Value, TiingoError> {
        if tickers.is_empty() {
            return Err(TiingoError::Validation("tickers cannot be empty".into()));
        }
        let mut query = vec![("tickers", tickers.to_owned())];
        range.append(&mut query);
        if let Some(value) = resample {
            value.validate()?;
            query.push(("resampleFreq", value.as_str().to_owned()));
        }
        if let Some(value) = validate_exchange_list(exchanges)? {
            query.push(("exchanges", value));
        }
        append_raw_exchange_data(&mut query, include_raw_exchange_data);
        self.get_json("crypto prices", "/tiingo/crypto/prices", &query)
            .await
    }

    pub async fn get_crypto_metadata(
        &self,
        tickers: Option<&str>,
    ) -> Result<serde_json::Value, TiingoError> {
        self.get_json("crypto metadata", "/tiingo/crypto", &tickers_query(tickers))
            .await
    }
}
