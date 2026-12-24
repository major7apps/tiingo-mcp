use super::{
    TiingoClient,
    query::{DateRange, NewsQuery},
};
use crate::error::TiingoError;

/// The documented row fields except `url`, which contains the caller's API key.
const BULK_FILE_FIELDS: [&str; 7] = [
    "id",
    "filename",
    "batchType",
    "startDate",
    "endDate",
    "fileSizeCompressed",
    "fileSizeUncompressed",
];

impl TiingoClient {
    pub async fn get_news(&self, values: NewsQuery) -> Result<serde_json::Value, TiingoError> {
        let mut query = Vec::new();
        for (name, value) in [
            ("tickers", values.tickers),
            ("tags", values.tags),
            ("source", values.source),
        ] {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                query.push((name, value));
            }
        }
        DateRange {
            start_date: values.start_date,
            end_date: values.end_date,
        }
        .append(&mut query);
        if let Some(value) = values.limit {
            query.push(("limit", value.to_string()));
        }
        if let Some(value) = values.offset {
            query.push(("offset", value.to_string()));
        }
        if let Some(value) = values.sort_by {
            query.push(("sortBy", value.as_str().to_owned()));
        }
        self.get_json("news", "/tiingo/news", &query).await
    }

    /// List the bulk news files, keeping only known fields so no link with the API key gets through.
    pub async fn get_news_bulk_files(&self) -> Result<serde_json::Value, TiingoError> {
        const CAPABILITY: &str = "bulk news files";
        let mut files = self
            .get_json(CAPABILITY, "/tiingo/news/bulk_download", &[])
            .await?;
        let rows = files.as_array_mut().ok_or(TiingoError::Decode {
            capability: CAPABILITY,
        })?;
        for row in rows {
            row.as_object_mut()
                .ok_or(TiingoError::Decode {
                    capability: CAPABILITY,
                })?
                .retain(|field, _| BULK_FILE_FIELDS.contains(&field.as_str()));
        }
        Ok(files)
    }
}
