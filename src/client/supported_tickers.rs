use std::io::{Cursor, Read};

use reqwest::header::HeaderMap;

use super::{TiingoClient, query::SupportedTickersQuery};
use crate::error::TiingoError;

const CAPABILITY: &str = "supported tickers";
const CSV_NAME: &str = "supported_tickers.csv";
/// The columns to require. A missing one would otherwise look like empty values.
const COLUMNS: [&str; 6] = [
    "ticker",
    "exchange",
    "assetType",
    "priceCurrency",
    "startDate",
    "endDate",
];
const DEFAULT_LIMIT: u32 = 100;
const MAX_LIMIT: u32 = 1_000;
const DECODE: TiingoError = TiingoError::Decode {
    capability: CAPABILITY,
};

/// One published row. An empty CSV field becomes null.
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SupportedTicker {
    ticker: String,
    exchange: Option<String>,
    asset_type: Option<String>,
    price_currency: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
}

impl TiingoClient {
    /// Download Tiingo's public ticker list and return one filtered page with the total match count.
    /// The API key is never sent, because the file lives on another host.
    pub async fn get_supported_tickers(
        &self,
        values: &SupportedTickersQuery,
    ) -> Result<serde_json::Value, TiingoError> {
        let exchange = filter("exchange", values.exchange.as_deref())?;
        let asset_type = filter("asset_type", values.asset_type.as_deref())?;
        let price_currency = filter("price_currency", values.price_currency.as_deref())?;
        let ticker_prefix = filter("ticker_prefix", values.ticker_prefix.as_deref())?;
        let limit = values.limit.unwrap_or(DEFAULT_LIMIT);
        if !(1..=MAX_LIMIT).contains(&limit) {
            return Err(TiingoError::Validation(format!(
                "limit must be between 1 and {MAX_LIMIT}"
            )));
        }
        let offset = values.offset.unwrap_or(0);

        let archive = self
            .send_with_retry(
                &self.public_files,
                CAPABILITY,
                self.supported_tickers_url.clone(),
                HeaderMap::new(),
                &[],
                "",
            )
            .await?;
        let csv = unpack(&archive, self.config.max_response_bytes)?;

        let mut reader = csv::Reader::from_reader(csv.as_slice());
        let headers = reader.headers().map_err(|_| DECODE)?;
        if !COLUMNS
            .iter()
            .all(|column| headers.iter().any(|header| header == *column))
        {
            return Err(DECODE);
        }

        let mut total_matches = 0_u32;
        let mut tickers = Vec::new();
        for row in reader.deserialize::<SupportedTicker>() {
            let row = row.map_err(|_| DECODE)?;
            if !equals(row.exchange.as_deref(), exchange)
                || !equals(row.asset_type.as_deref(), asset_type)
                || !equals(row.price_currency.as_deref(), price_currency)
                || !starts_with(&row.ticker, ticker_prefix)
            {
                continue;
            }
            if total_matches >= offset && tickers.len() < limit as usize {
                tickers.push(row);
            }
            total_matches += 1;
        }
        Ok(serde_json::json!({
            "totalMatches": total_matches,
            "limit": limit,
            "offset": offset,
            "tickers": tickers,
        }))
    }
}

/// Trim a filter and reject a blank one, which would otherwise match nothing or everything.
fn filter<'a>(name: &str, value: Option<&'a str>) -> Result<Option<&'a str>, TiingoError> {
    let value = value.map(str::trim);
    if value == Some("") {
        return Err(TiingoError::Validation(format!("{name} cannot be blank")));
    }
    Ok(value)
}

fn equals(value: Option<&str>, wanted: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| value.is_some_and(|value| value.eq_ignore_ascii_case(wanted)))
}

fn starts_with(value: &str, prefix: Option<&str>) -> bool {
    prefix.is_none_or(|prefix| {
        value
            .get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    })
}

/// Unpack the one expected file, stopping as soon as it grows past the size limit.
fn unpack(archive: &[u8], limit: usize) -> Result<Vec<u8>, TiingoError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(archive)).map_err(|_| DECODE)?;
    let file = archive.by_name(CSV_NAME).map_err(|_| DECODE)?;
    let mut csv = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut csv)
        .map_err(|_| DECODE)?;
    if csv.len() > limit {
        return Err(TiingoError::ResponseTooLarge {
            capability: CAPABILITY,
            limit,
        });
    }
    Ok(csv)
}
