use super::{
    TiingoClient,
    query::{DateRange, IntradayResample, normalize_symbol_list, validate_path_segment},
};
use crate::error::TiingoError;

/// Send the feed choice only when it is set, so Tiingo's own default applies otherwise.
fn append_legacy(query: &mut Vec<(&'static str, String)>, legacy: Option<bool>) {
    if let Some(value) = legacy {
        query.push(("legacy", value.to_string()));
    }
}

impl TiingoClient {
    pub async fn get_forex_quotes(
        &self,
        tickers: &[String],
    ) -> Result<serde_json::Value, TiingoError> {
        self.get_forex_quotes_with_options(tickers, None).await
    }

    /// Fetch current quotes for one to 100 pairs with an optional feed choice.
    pub async fn get_forex_quotes_with_options(
        &self,
        tickers: &[String],
        legacy: Option<bool>,
    ) -> Result<serde_json::Value, TiingoError> {
        let mut query = vec![("tickers", normalize_symbol_list(tickers)?)];
        append_legacy(&mut query, legacy);
        self.get_json("forex quotes", "/tiingo/fx/top", &query)
            .await
    }

    pub async fn get_forex_quote(&self, ticker: &str) -> Result<serde_json::Value, TiingoError> {
        self.get_forex_quote_with_options(ticker, None).await
    }

    /// Fetch the current quote for one pair with an optional feed choice.
    pub async fn get_forex_quote_with_options(
        &self,
        ticker: &str,
        legacy: Option<bool>,
    ) -> Result<serde_json::Value, TiingoError> {
        validate_path_segment(ticker)?;
        let mut query = Vec::new();
        append_legacy(&mut query, legacy);
        self.get_json("forex quote", &format!("/tiingo/fx/{ticker}/top"), &query)
            .await
    }

    /// Fetch forex bars with minute/hour intervals and the legacy one-day interval.
    pub async fn get_forex_prices(
        &self,
        ticker: &str,
        range: DateRange,
        resample: Option<IntradayResample>,
    ) -> Result<serde_json::Value, TiingoError> {
        self.get_forex_prices_with_options(ticker, range, resample, None)
            .await
    }

    /// Fetch forex bars with an optional feed choice.
    pub async fn get_forex_prices_with_options(
        &self,
        ticker: &str,
        range: DateRange,
        resample: Option<IntradayResample>,
        legacy: Option<bool>,
    ) -> Result<serde_json::Value, TiingoError> {
        validate_path_segment(ticker)?;
        let mut query = Vec::new();
        range.append(&mut query);
        if let Some(value) = resample {
            value.validate_market_interval()?;
            query.push(("resampleFreq", value.as_str().to_owned()));
        }
        append_legacy(&mut query, legacy);
        self.get_json(
            "forex prices",
            &format!("/tiingo/fx/{ticker}/prices"),
            &query,
        )
        .await
    }

    /// Fetch the forex and metals catalog. Tiingo documents no filter, so tickers are matched locally.
    pub async fn get_forex_metadata(
        &self,
        tickers: Option<&[String]>,
    ) -> Result<serde_json::Value, TiingoError> {
        const CAPABILITY: &str = "forex metadata";
        let wanted = tickers.map(normalize_symbol_list).transpose()?;
        let mut catalog = self.get_json(CAPABILITY, "/tiingo/fx", &[]).await?;
        if let Some(wanted) = wanted {
            let wanted = wanted.split(',').collect::<Vec<_>>();
            let rows = catalog.as_array_mut().ok_or(TiingoError::Decode {
                capability: CAPABILITY,
            })?;
            rows.retain(|row| {
                row["ticker"].as_str().is_some_and(|ticker| {
                    wanted.iter().any(|item| ticker.eq_ignore_ascii_case(item))
                })
            });
        }
        Ok(catalog)
    }
}
