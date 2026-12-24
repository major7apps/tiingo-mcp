use reqwest::header::{CONTENT_TYPE, HeaderMap, HeaderValue};

use super::TiingoClient;
use crate::error::TiingoError;

const CAPABILITY: &str = "the connection check";

impl TiingoClient {
    /// Check the API key with Tiingo's test route.
    /// The route answers a wrong key with HTTP 200, so only the message tells the two cases apart.
    pub async fn check_tiingo_connection(&self) -> Result<serde_json::Value, TiingoError> {
        let headers =
            HeaderMap::from_iter([(CONTENT_TYPE, HeaderValue::from_static("application/json"))]);
        let body = self
            .get_bytes_with_headers(CAPABILITY, "/api/test/", &[], headers)
            .await?;
        let value: serde_json::Value =
            serde_json::from_slice(&body).map_err(|_| TiingoError::Decode {
                capability: CAPABILITY,
            })?;
        match value["message"].as_str() {
            Some("You successfully sent a request") => Ok(value),
            Some("Auth Token was not correct") => Err(TiingoError::Authentication {
                capability: CAPABILITY,
            }),
            _ => Err(TiingoError::Decode {
                capability: CAPABILITY,
            }),
        }
    }
}
