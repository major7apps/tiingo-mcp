use std::sync::Arc;

use crate::{
    client::TiingoClient, config::Config, error::TiingoError,
    websocket::registry::MarketDataRegistry,
};
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    handler::server::{common::reject_cursor, router::tool::ToolRouter, tool::ToolCallContext},
    model::{
        CacheScope, CallToolRequestParams, CallToolResponse, CallToolResult, CompleteRequestParams,
        CompleteResult, DiscoverResult, GetPromptRequestParams, GetPromptResponse, Implementation,
        JsonObject, ListPromptsResult, ListResourceTemplatesResult, ListResourcesResult,
        ListToolsResult, MetaObject, PaginatedRequestParams, ProtocolVersion,
        ReadResourceRequestParams, ReadResourceResponse, ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
};
use serde_json::Value;

mod completion;
pub mod prompts;
pub mod resources;
pub mod tools;

/// How long clients may reuse lists, guides and the discovery result.
///
/// All of them are compiled into the binary and are the same for every user, so they change only
/// when the user installs another version.
const CACHE_TTL_MS: u64 = 60 * 60 * 1000;

/// Guidance that clients can give to the model before it chooses a tool.
pub const INSTRUCTIONS: &str = "\
Read-only market data from the Tiingo API.

US stocks and ETFs:
- Current price: get_equity_realtime_snapshot (24x5 consolidated feed). Use get_realtime_price, get_iex_market_snapshot and get_intraday_prices only for the IEX exchange, and get_boats_snapshot and get_boats_prices only for the Blue Ocean overnight venue.
- Daily history: get_stock_prices. Minute or hour bars: get_equity_intraday_prices.
- Symbol from a name, ticker or ISIN: search_tiingo_assets. Listing and dates covered: get_stock_metadata. Sector and industry: get_company_meta.
Crypto and forex: the quote tools give the current price and the prices tools give history. get_crypto_top_of_book adds crypto bid and ask. Find pairs with get_crypto_metadata and get_forex_metadata.
Live prices (iex, consolidated, crypto, forex, boats): start_market_data_subscription, poll_market_data_subscription with the last sequence you read, update_market_data_subscription to change symbols, stop_market_data_subscription when done.

Rules:
- Dates are YYYY-MM-DD. Always pass a date range or symbols, because several tools return the full history or the whole market without them.
- Symbols look like AAPL, BRK-A, btcusd, eurusd.
- HTTP 403 (kind entitlement) means the user's Tiingo plan lacks that dataset. Say so and do not retry. Fundamentals can fail with HTTP 400 instead when the add-on is missing. If every call fails, use check_tiingo_connection.
- An empty list means no matching data. Some datasets run weeks behind, so give the date of each figure.

Guides: read tiingo://guide/stocks, or the same address ending in market-data, forex, crypto, crypto-yield, funds, fundamentals, corporate-actions, news and search. tiingo://capabilities lists datasets and access.";

pub(crate) fn compatibility_descriptor_meta() -> MetaObject {
    MetaObject(
        serde_json::json!({"fastmcp": {"tags": []}})
            .as_object()
            .expect("compatibility metadata is an object")
            .clone(),
    )
}

fn server_info() -> Implementation {
    Implementation::new("Tiingo MCP Server", env!("CARGO_PKG_VERSION"))
        .with_title("Tiingo Market Data")
        .with_description(
            "Stock, fund, forex, crypto, news and company fundamentals data from the Tiingo API",
        )
        .with_website_url("https://github.com/major7apps/tiingo-mcp")
}

/// Name this server in a result's `_meta`, which exists only since protocol 2026-07-28.
fn identity(context: &RequestContext<RoleServer>) -> Option<MetaObject> {
    context
        .protocol_version()
        .is_some_and(|version| version >= ProtocolVersion::V_2026_07_28)
        .then(|| {
            let info = serde_json::to_value(server_info()).expect("server info serializes");
            MetaObject(JsonObject::from_iter([(
                "io.modelcontextprotocol/serverInfo".to_owned(),
                info,
            )]))
        })
}

/// Explain the first argument whose JSON type or date format does not fit the tool's input schema.
fn mismatched_argument(tool: &Tool, arguments: &JsonObject) -> Option<String> {
    let properties = tool.input_schema.get("properties")?.as_object()?;
    arguments.iter().find_map(|(name, value)| {
        let types = match properties.get(name)?.get("type")? {
            Value::Array(types) => types.iter().filter_map(Value::as_str).collect(),
            kind => vec![kind.as_str()?],
        };
        if value.is_null() && types.contains(&"null") {
            return None;
        }
        let (fits, expected) = match types.into_iter().find(|kind| *kind != "null")? {
            "string" if name.ends_with("_date") => (
                value
                    .as_str()
                    .is_some_and(|date| date.parse::<chrono::NaiveDate>().is_ok()),
                "a date in YYYY-MM-DD format, such as 2026-01-31",
            ),
            "string" => (value.is_string(), "a string"),
            "array" => (
                value.is_array(),
                "an array, such as [\"first\", \"second\"]",
            ),
            "boolean" => (value.is_boolean(), "true or false"),
            // Every integer argument of this server is unsigned.
            "integer" => (value.is_u64(), "a whole number, 0 or higher"),
            _ => return None,
        };
        (!fits).then(|| format!("{name} must be {expected}"))
    })
}

/// Return the parser's message when rmcp could not read the arguments of a tool call.
fn argument_parse_error(result: &CallToolResult) -> Option<&str> {
    if result.is_error != Some(true) || result.structured_content.is_some() {
        return None;
    }
    let message = &result.content.first()?.as_text()?.text;
    message.strip_prefix("failed to deserialize parameters: ")
}

#[derive(Clone, Debug)]
pub struct TiingoServer {
    pub(crate) client: Arc<TiingoClient>,
    pub(crate) market_data: MarketDataRegistry,
    pub(crate) tool_router: ToolRouter<Self>,
}

impl TiingoServer {
    pub fn with_client(client: TiingoClient) -> Self {
        Self::with_client_and_registry(client, MarketDataRegistry::new(None))
    }

    pub fn with_client_and_registry(client: TiingoClient, market_data: MarketDataRegistry) -> Self {
        Self {
            client: Arc::new(client),
            market_data,
            tool_router: tools::tool_router(),
        }
    }

    pub fn from_env() -> anyhow::Result<Self> {
        let config = Config::from_env()?;
        let market_data = MarketDataRegistry::new(config.api_key.clone());
        let client = TiingoClient::new(config)?;
        Ok(Self::with_client_and_registry(client, market_data))
    }
}

#[rmcp::tool_handler(router = self.tool_router)]
impl ServerHandler for TiingoServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder()
            .enable_completions()
            .enable_prompts()
            .enable_resources()
            .enable_tools()
            .build();
        ServerConfig::new(capabilities)
            .with_server_info(server_info())
            .with_instructions(INSTRUCTIONS)
    }

    async fn discover(
        &self,
        _context: RequestContext<RoleServer>,
    ) -> Result<DiscoverResult, ErrorData> {
        let versions = self.supported_protocol_versions().into_owned();
        Ok(DiscoverResult::from_server_info(versions, self.get_info())
            .with_ttl_ms(CACHE_TTL_MS)
            .with_cache_scope(CacheScope::Public))
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        reject_cursor(request.as_ref())?;
        // The router lists tools in name order.
        let mut result = ListToolsResult::with_all_items(self.tool_router.list_all())
            .with_ttl_ms(CACHE_TTL_MS)
            .with_cache_scope(CacheScope::Public);
        result.meta = identity(&context);
        Ok(result)
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.clone();
        let arguments = request.arguments.clone().unwrap_or_default();
        let meta = identity(&context);
        let mut response = self
            .tool_router
            .call(ToolCallContext::new(self, request, context))
            .await?;
        if let CallToolResponse::Complete(result) = &mut response {
            if let Some(message) = argument_parse_error(result) {
                let message = self
                    .tool_router
                    .get(&name)
                    .and_then(|tool| mismatched_argument(tool, &arguments))
                    .unwrap_or_else(|| message.to_owned());
                *result = tools::error_result(TiingoError::Validation(message));
            }
            result.meta = meta;
        }
        Ok(response)
    }

    async fn list_resources(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        reject_cursor(request.as_ref())?;
        let mut result = ListResourcesResult::with_all_items(resources::list())
            .with_ttl_ms(CACHE_TTL_MS)
            .with_cache_scope(CacheScope::Public);
        result.meta = identity(&context);
        Ok(result)
    }

    async fn list_resource_templates(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        reject_cursor(request.as_ref())?;
        let mut result = ListResourceTemplatesResult::with_all_items(resources::templates())
            .with_ttl_ms(CACHE_TTL_MS)
            .with_cache_scope(CacheScope::Public);
        result.meta = identity(&context);
        Ok(result)
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let mut result = resources::read(&request.uri, self.tool_router.list_all().len())?
            .with_ttl_ms(CACHE_TTL_MS)
            .with_cache_scope(CacheScope::Public);
        result.meta = identity(&context);
        Ok(result.into())
    }

    async fn list_prompts(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        reject_cursor(request.as_ref())?;
        let mut result = ListPromptsResult::with_all_items(prompts::list())
            .with_ttl_ms(CACHE_TTL_MS)
            .with_cache_scope(CacheScope::Public);
        result.meta = identity(&context);
        Ok(result)
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        let mut result = prompts::get(request)?;
        result.meta = identity(&context);
        Ok(result.into())
    }

    async fn complete(
        &self,
        request: CompleteRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CompleteResult, ErrorData> {
        let mut result = completion::complete(&request)?;
        result.meta = identity(&context);
        Ok(result)
    }
}
