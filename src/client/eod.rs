use super::{
    TiingoClient,
    query::{
        DateRange, EodResample, validate_column_list, validate_path_segment, validate_sort,
        validate_ticker_metadata_columns,
    },
};
use crate::error::TiingoError;

#[derive(serde::Deserialize, serde::Serialize)]
struct BulkEodPrice {
    date: String,
    ticker: String,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
    volume: f64,
    #[serde(rename = "adjOpen")]
    adj_open: f64,
    #[serde(rename = "adjHigh")]
    adj_high: f64,
    #[serde(rename = "adjLow")]
    adj_low: f64,
    #[serde(rename = "adjClose")]
    adj_close: f64,
    #[serde(rename = "adjVolume")]
    adj_volume: f64,
    #[serde(rename = "divCash")]
    div_cash: f64,
    #[serde(rename = "splitFactor")]
    split_factor: f64,
}

impl BulkEodPrice {
    fn has_only_finite_financial_fields(&self) -> bool {
        [
            self.open,
            self.high,
            self.low,
            self.close,
            self.volume,
            self.adj_open,
            self.adj_high,
            self.adj_low,
            self.adj_close,
            self.adj_volume,
            self.div_cash,
            self.split_factor,
        ]
        .into_iter()
        .all(f64::is_finite)
    }
}

const BULK_EOD_COLUMNS: [&str; 14] = [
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

impl TiingoClient {
    pub async fn get_stock_metadata(&self, ticker: &str) -> Result<serde_json::Value, TiingoError> {
        validate_path_segment(ticker)?;
        self.get_json("stock metadata", &format!("/tiingo/daily/{ticker}"), &[])
            .await
    }

    /// Fetch raw and adjusted EOD bars while preserving existing query defaults.
    pub async fn get_stock_prices(
        &self,
        ticker: &str,
        range: DateRange,
        resample: Option<EodResample>,
    ) -> Result<serde_json::Value, TiingoError> {
        self.get_stock_prices_with_options(ticker, range, resample, None, None)
            .await
    }

    /// Fetch EOD bars with validated column selection and optional field ordering.
    pub async fn get_stock_prices_with_options(
        &self,
        ticker: &str,
        range: DateRange,
        resample: Option<EodResample>,
        columns: Option<&[String]>,
        sort: Option<&str>,
    ) -> Result<serde_json::Value, TiingoError> {
        validate_path_segment(ticker)?;
        let mut query = Vec::new();
        range.append(&mut query);
        if let Some(value) = resample {
            query.push(("resampleFreq", value.as_str().to_owned()));
        }
        if let Some(value) = validate_column_list(columns)? {
            query.push(("columns", value));
        }
        if let Some(value) = validate_sort(sort)? {
            query.push(("sort", value));
        }
        self.get_json(
            "stock prices",
            &format!("/tiingo/daily/{ticker}/prices"),
            &query,
        )
        .await
    }

    /// Fetch the latest EOD bar of every ticker.
    pub async fn get_bulk_eod_prices(&self) -> Result<serde_json::Value, TiingoError> {
        self.get_bulk_eod_prices_with_options(None, None, None)
            .await
    }

    /// Fetch one page of the latest EOD bars with selected fields.
    /// Every page has the total row count and all tickers whose history needs a refresh.
    pub async fn get_bulk_eod_prices_with_options(
        &self,
        columns: Option<&[String]>,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> Result<serde_json::Value, TiingoError> {
        if columns.is_some_and(|columns| {
            columns.is_empty()
                || columns
                    .iter()
                    .any(|column| !BULK_EOD_COLUMNS.contains(&column.as_str()))
        }) {
            return Err(TiingoError::Validation(format!(
                "columns must contain one or more of: {}",
                BULK_EOD_COLUMNS.join(", ")
            )));
        }
        let columns = columns.map(|columns| {
            BULK_EOD_COLUMNS
                .into_iter()
                .filter(|column| columns.iter().any(|selected| selected == column))
                .collect::<Vec<_>>()
        });
        if limit == Some(0) {
            return Err(TiingoError::Validation("limit must be at least 1".into()));
        }
        let first = offset.unwrap_or(0) as usize;
        let limit = limit.map_or(usize::MAX, |limit| limit as usize);
        let csv = self
            .get_csv(
                "bulk EOD prices",
                "/tiingo/daily/prices",
                &[("format", "csv".to_owned())],
            )
            .await?;
        let mut prices = Vec::new();
        let mut history_refresh_tickers = Vec::new();
        let mut total_rows = 0_usize;
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(true)
            .from_reader(csv.as_bytes());
        let headers = reader.headers().map_err(|_| TiingoError::Decode {
            capability: "bulk EOD prices",
        })?;
        for required in BULK_EOD_COLUMNS {
            if headers.iter().filter(|header| *header == required).count() != 1 {
                return Err(TiingoError::Decode {
                    capability: "bulk EOD prices",
                });
            }
        }

        for row in reader.deserialize::<BulkEodPrice>() {
            let price = row.map_err(|_| TiingoError::Decode {
                capability: "bulk EOD prices",
            })?;
            if price.date.trim().is_empty()
                || price.ticker.trim().is_empty()
                || !price.has_only_finite_financial_fields()
            {
                return Err(TiingoError::Decode {
                    capability: "bulk EOD prices",
                });
            }
            if price.split_factor != 1.0 || price.div_cash > 0.0 {
                history_refresh_tickers.push(price.ticker.clone());
            }
            if total_rows >= first && prices.len() < limit {
                let mut price = serde_json::to_value(price).map_err(|_| TiingoError::Decode {
                    capability: "bulk EOD prices",
                })?;
                if let (Some(columns), Some(fields)) = (&columns, price.as_object_mut()) {
                    fields.retain(|field, _| columns.contains(&field.as_str()));
                }
                prices.push(price);
            }
            total_rows += 1;
        }

        Ok(serde_json::json!({
            "prices": prices,
            "historyRefreshTickers": history_refresh_tickers,
            "totalRows": total_rows,
        }))
    }

    pub async fn get_ticker_metadata(
        &self,
        columns: &[String],
    ) -> Result<serde_json::Value, TiingoError> {
        validate_ticker_metadata_columns(columns)?;
        self.get_json(
            "ticker metadata",
            "/tiingo/daily/meta",
            &[("columns", columns.join(","))],
        )
        .await
    }
}
