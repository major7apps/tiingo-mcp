use super::TiingoClient;
use crate::error::TiingoError;

const MAX_SEARCH_QUERY_CHARS: usize = 256;

pub fn validate_search_query(query: &str) -> Result<String, TiingoError> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err(TiingoError::Validation(format!(
            "query must contain between 1 and {MAX_SEARCH_QUERY_CHARS} non-whitespace characters"
        )));
    }
    Ok(query.to_owned())
}

/// Accept the ISIN layout: two letters, nine letters or digits, and one check digit.
fn validate_isin(isin: &str) -> Result<String, TiingoError> {
    let isin = isin.trim().to_ascii_uppercase();
    let bytes = isin.as_bytes();
    if bytes.len() != 12
        || !bytes[..2].iter().all(u8::is_ascii_alphabetic)
        || !bytes[2..11].iter().all(u8::is_ascii_alphanumeric)
        || !bytes[11].is_ascii_digit()
    {
        return Err(TiingoError::Validation(
            "isin must be 12 characters: two letters, nine letters or digits, and a digit".into(),
        ));
    }
    Ok(isin)
}

impl TiingoClient {
    /// Search assets by normalized text while preserving Tiingo search defaults.
    pub async fn search_tiingo_assets(
        &self,
        query: &str,
    ) -> Result<serde_json::Value, TiingoError> {
        self.search_tiingo_assets_with_options(Some(query), None, None, None, None)
            .await
    }

    /// Search assets by text or by ISIN, but not both.
    /// A text search accepts exact matching, delisted inclusion, and a one-to-100 result limit.
    /// Tiingo does not document those filters for an ISIN search, so combining them is rejected.
    pub async fn search_tiingo_assets_with_options(
        &self,
        query: Option<&str>,
        isin: Option<&str>,
        exact_ticker_match: Option<bool>,
        include_delisted: Option<bool>,
        limit: Option<u32>,
    ) -> Result<serde_json::Value, TiingoError> {
        let mut query = match (query, isin) {
            (Some(query), None) => vec![("query", validate_search_query(query)?)],
            (None, Some(isin)) => {
                if exact_ticker_match.is_some() || include_delisted.is_some() || limit.is_some() {
                    return Err(TiingoError::Validation(
                        "isin cannot be combined with exact_ticker_match, include_delisted, or limit"
                            .into(),
                    ));
                }
                vec![("isin", validate_isin(isin)?)]
            }
            _ => {
                return Err(TiingoError::Validation(
                    "provide exactly one of query or isin".into(),
                ));
            }
        };
        if let Some(value) = exact_ticker_match {
            query.push(("exactTickerMatch", value.to_string()));
        }
        if let Some(value) = include_delisted {
            query.push(("includeDelisted", value.to_string()));
        }
        if let Some(value) = limit {
            if !(1..=100).contains(&value) {
                return Err(TiingoError::Validation(
                    "limit must be between 1 and 100".into(),
                ));
            }
            query.push(("limit", value.to_string()));
        }
        self.get_json("Tiingo asset search", "/tiingo/utilities/search", &query)
            .await
    }
}
