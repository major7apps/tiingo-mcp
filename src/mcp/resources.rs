use rmcp::{
    ErrorData,
    model::{ReadResourceResult, Resource, ResourceContents, ResourceTemplate},
};

use super::compatibility_descriptor_meta;

const CAPABILITIES: &str = include_str!("data/capabilities.json");
const DEFINITIONS: &str = include_str!("data/fundamentals-definitions.json");
const DATE_FORMATS: &str = include_str!("data/date-formats.json");

const GUIDE_TEMPLATE: &str = "tiingo://guide/{asset_class}";
const GUIDE_PREFIX: &str = "tiingo://guide/";
const GUIDES: [(&str, &str); 10] = [
    (
        "corporate-actions",
        include_str!("data/guides/corporate-actions.json"),
    ),
    ("crypto", include_str!("data/guides/crypto.json")),
    (
        "crypto-yield",
        include_str!("data/guides/crypto-yield.json"),
    ),
    ("forex", include_str!("data/guides/forex.json")),
    (
        "fundamentals",
        include_str!("data/guides/fundamentals.json"),
    ),
    ("funds", include_str!("data/guides/funds.json")),
    ("market-data", include_str!("data/guides/market-data.json")),
    ("news", include_str!("data/guides/news.json")),
    ("search", include_str!("data/guides/search.json")),
    ("stocks", include_str!("data/guides/stocks.json")),
];

pub fn list() -> Vec<Resource> {
    vec![
        Resource::new("tiingo://capabilities", "capabilities_resource")
            .with_title("Datasets and access")
            .with_description(
                "The datasets this server covers, what each one needs from a Tiingo plan, and what each error means",
            )
            .with_mime_type("application/json")
            .with_meta(compatibility_descriptor_meta()),
        Resource::new(
            "tiingo://fundamentals/definitions",
            "fundamentals_definitions_resource",
        )
        .with_title("Common fundamental metrics")
        .with_description(
            "Names and meanings of the most used metrics in financial statements and daily fundamentals",
        )
        .with_mime_type("application/json")
        .with_meta(compatibility_descriptor_meta()),
        Resource::new("tiingo://guide/date-formats", "date_formats_resource")
            .with_title("Dates and intervals")
            .with_description(
                "Date format, bar intervals, history limits and sort options for every group of tools",
            )
            .with_mime_type("application/json")
            .with_meta(compatibility_descriptor_meta()),
    ]
}

pub fn templates() -> Vec<ResourceTemplate> {
    vec![
        ResourceTemplate::new(GUIDE_TEMPLATE, "asset_class_guide_resource")
            .with_title("Dataset guide")
            .with_description(format!(
                "Which tool to use, symbol formats, workflows and common mistakes for one dataset. asset_class is one of: {}",
                guide_names()
            ))
            .with_mime_type("application/json")
            .with_meta(compatibility_descriptor_meta()),
    ]
}

/// Return the completion values for a template variable, or an error when either name is unknown.
pub fn suggestions(template: &str, variable: &str) -> Result<Vec<&'static str>, ErrorData> {
    if template != GUIDE_TEMPLATE || variable != "asset_class" {
        return Err(ErrorData::invalid_params(
            format!("the only resource template is {GUIDE_TEMPLATE}"),
            None,
        ));
    }
    Ok(GUIDES.iter().map(|(name, _)| *name).collect())
}

fn guide_names() -> String {
    GUIDES.map(|(name, _)| name).join(", ")
}

pub fn read(uri: &str, tool_count: usize) -> Result<ReadResourceResult, ErrorData> {
    let guide = uri.strip_prefix(GUIDE_PREFIX);
    let json = match uri {
        "tiingo://capabilities" => {
            let mut value: serde_json::Value = serde_json::from_str(CAPABILITIES)
                .expect("embedded capabilities JSON must be valid");
            value["server_version"] = serde_json::json!(env!("CARGO_PKG_VERSION"));
            value["tool_count"] = serde_json::json!(tool_count);
            Some(serde_json::to_string(&value).expect("capabilities JSON must serialize"))
        }
        "tiingo://fundamentals/definitions" => Some(DEFINITIONS.to_owned()),
        "tiingo://guide/date-formats" => Some(DATE_FORMATS.to_owned()),
        _ => GUIDES
            .iter()
            .find(|(name, _)| guide == Some(name))
            .map(|(_, json)| (*json).to_owned()),
    };
    let json = json.ok_or_else(|| {
        let message = match guide {
            Some(_) => format!(
                "resource not found. The guides are {} and date-formats",
                guide_names()
            ),
            None => "resource not found".to_owned(),
        };
        ErrorData::resource_not_found(message, Some(serde_json::json!({ "uri": uri })))
    })?;
    Ok(ReadResourceResult::new(vec![
        ResourceContents::text(json, uri).with_mime_type("application/json"),
    ]))
}
