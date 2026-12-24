use std::fmt;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

use crate::{
    config::{
        BOATS_WEBSOCKET_URL, CONSOLIDATED_WEBSOCKET_URL, CRYPTO_WEBSOCKET_URL, FOREX_WEBSOCKET_URL,
        IEX_WEBSOCKET_URL, MAX_WEBSOCKET_MESSAGE_BYTES,
    },
    error::TiingoError,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Service {
    Iex,
    Consolidated,
    Crypto,
    Forex,
    Boats,
}

impl Service {
    pub const ALL: [Self; 5] = [
        Self::Iex,
        Self::Consolidated,
        Self::Crypto,
        Self::Forex,
        Self::Boats,
    ];

    /// Return the service code that Tiingo puts in market messages.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Iex => "iex",
            Self::Consolidated => "cons",
            Self::Crypto => "crypto_data",
            Self::Forex => "fx",
            Self::Boats => "boats",
        }
    }

    /// Return the name that callers use to select the service.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Iex => "iex",
            Self::Consolidated => "consolidated",
            Self::Crypto => "crypto",
            Self::Forex => "forex",
            Self::Boats => "boats",
        }
    }

    pub const fn endpoint(self) -> &'static str {
        match self {
            Self::Iex => IEX_WEBSOCKET_URL,
            Self::Consolidated => CONSOLIDATED_WEBSOCKET_URL,
            Self::Crypto => CRYPTO_WEBSOCKET_URL,
            Self::Forex => FOREX_WEBSOCKET_URL,
            Self::Boats => BOATS_WEBSOCKET_URL,
        }
    }

    pub const fn default_threshold_level(self) -> u8 {
        match self {
            Self::Iex | Self::Consolidated => 6,
            Self::Crypto => 5,
            Self::Forex => 4,
            Self::Boats => 3,
        }
    }

    /// Use Tiingo's documented lowercase form for the newer feeds and keep equities in uppercase.
    pub(crate) fn normalize_symbol(self, symbol: &str) -> String {
        match self {
            Self::Iex | Self::Consolidated => symbol.to_ascii_uppercase(),
            Self::Crypto | Self::Forex | Self::Boats => symbol.to_ascii_lowercase(),
        }
    }

    const fn threshold_levels(self) -> &'static [u8] {
        match self {
            Self::Iex => &[0, 5, 6],
            Self::Consolidated => &[4, 6],
            Self::Crypto => &[2, 5],
            Self::Forex => &[4, 5, 6],
            Self::Boats => &[3],
        }
    }
}

#[derive(Clone, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct Authorization(String);

impl Authorization {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub(crate) fn redact(&self, value: &str) -> String {
        if self.0.is_empty() {
            value.to_owned()
        } else {
            value.replace(&self.0, "[REDACTED]")
        }
    }

    pub(crate) fn matches_number(&self, number: &Number) -> bool {
        self.0
            .parse::<u64>()
            .ok()
            .is_some_and(|value| json_number_matches_u64(number, value))
    }
}

pub(crate) fn redact_bounded_secret(value: &str, secret: &str) -> String {
    if secret.is_empty() {
        return value.to_owned();
    }
    let first_is_token = secret.chars().next().is_some_and(is_token_character);
    let last_is_token = secret.chars().next_back().is_some_and(is_token_character);
    let mut redacted = String::with_capacity(value.len());
    let mut cursor = 0;
    for (start, _) in value.match_indices(secret) {
        if start < cursor {
            continue;
        }
        let end = start + secret.len();
        let before_is_token = value[..start]
            .chars()
            .next_back()
            .is_some_and(is_token_character);
        let after_is_token = value[end..].chars().next().is_some_and(is_token_character);
        if (first_is_token && before_is_token) || (last_is_token && after_is_token) {
            continue;
        }
        redacted.push_str(&value[cursor..start]);
        redacted.push_str("[REDACTED]");
        cursor = end;
    }
    if cursor == 0 {
        value.to_owned()
    } else {
        redacted.push_str(&value[cursor..]);
        redacted
    }
}

pub(crate) fn json_number_matches_u64(number: &Number, value: u64) -> bool {
    if number.is_u64() {
        number.as_u64() == Some(value)
    } else if number.is_f64() && value <= (1_u64 << f64::MANTISSA_DIGITS) {
        number
            .as_f64()
            .is_some_and(|candidate| candidate == value as f64)
    } else {
        false
    }
}

fn is_token_character(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

impl fmt::Debug for Authorization {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

#[derive(Clone, Deserialize, Eq, PartialEq)]
#[serde(untagged)]
pub enum SubscriptionId {
    Number(u64),
    String(String),
}

impl fmt::Debug for SubscriptionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("SubscriptionId")
            .field(&"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SubscriptionAction {
    Subscribe,
    Unsubscribe,
}

#[derive(Clone)]
pub struct ProtocolCodec {
    service: Service,
    threshold_level: u8,
}

impl ProtocolCodec {
    pub fn new(service: Service, threshold_level: u8) -> Result<Self, TiingoError> {
        let levels = service.threshold_levels();
        if !levels.contains(&threshold_level) {
            let levels = levels.iter().map(u8::to_string).collect::<Vec<_>>();
            return Err(TiingoError::Validation(format!(
                "threshold level {threshold_level} is not supported for {}; valid levels: {}",
                service.name(),
                levels.join(", ")
            )));
        }
        Ok(Self {
            service,
            threshold_level,
        })
    }

    /// Build a subscribe or unsubscribe frame. Tiingo applies it to the open connection and closes
    /// that connection if the frame carries a subscription ID.
    pub fn command(
        &self,
        action: SubscriptionAction,
        authorization: Authorization,
        tickers: Vec<String>,
    ) -> SubscriptionCommand {
        SubscriptionCommand {
            event_name: action,
            authorization,
            event_data: EventData {
                threshold_level: self.threshold_level,
                tickers,
            },
        }
    }

    pub fn decode(
        &self,
        payload: &[u8],
        received_at: DateTime<Utc>,
    ) -> Result<ReceivedMessage, TiingoError> {
        self.decode_with_envelope(payload, received_at)
            .map(|(message, _)| message)
    }

    pub(crate) fn decode_with_envelope(
        &self,
        payload: &[u8],
        received_at: DateTime<Utc>,
    ) -> Result<(ReceivedMessage, Value), TiingoError> {
        if payload.len() > MAX_WEBSOCKET_MESSAGE_BYTES {
            return Err(protocol_error("message exceeds the configured size bound"));
        }
        let envelope: Value = serde_json::from_slice(payload)
            .map_err(|_| protocol_error("message is not one complete JSON object"))?;
        let object = envelope
            .as_object()
            .ok_or_else(|| protocol_error("message envelope must be an object"))?;
        let message_type = object
            .get("messageType")
            .and_then(Value::as_str)
            .ok_or_else(|| protocol_error("messageType must be a string"))?;
        let message = match message_type {
            "A" => ServerMessage::Market(self.decode_market(object)?),
            "I" => ServerMessage::Information(parse_information(object)?),
            "H" => ServerMessage::Heartbeat(parse_response(object)?),
            "U" | "D" | "E" => ServerMessage::Raw(RawMessage {
                message_type: match message_type {
                    "U" => RawMessageType::Update,
                    "D" => RawMessageType::Delete,
                    "E" => RawMessageType::Error,
                    _ => unreachable!(),
                },
                payload: envelope.clone(),
            }),
            _ => return Err(protocol_error("unsupported messageType")),
        };

        Ok((
            ReceivedMessage {
                received_at,
                message,
            },
            envelope,
        ))
    }

    fn decode_market(
        &self,
        object: &serde_json::Map<String, Value>,
    ) -> Result<MarketData, TiingoError> {
        let service = object
            .get("service")
            .and_then(Value::as_str)
            .ok_or_else(|| protocol_error("market message service must be a string"))?;
        if service != self.service.code() {
            return Err(protocol_error(
                "market message service does not match the subscription",
            ));
        }
        let data = object
            .get("data")
            .and_then(Value::as_array)
            .ok_or_else(|| protocol_error("market message data must be an array"))?;

        match (self.service, self.threshold_level) {
            (Service::Iex, 6) => Ok(MarketData::IexReference(parse_reference(data)?)),
            (Service::Iex, 0 | 5) => Ok(MarketData::IexTops(parse_iex_tops(data)?)),
            (Service::Consolidated, 6) => {
                Ok(MarketData::ConsolidatedReference(parse_reference(data)?))
            }
            (Service::Consolidated, 4) => Ok(MarketData::ConsolidatedLiquidity(
                parse_consolidated_liquidity(data)?,
            )),
            (Service::Crypto, _) => parse_crypto(data),
            (Service::Forex, _) => Ok(MarketData::ForexQuote(parse_forex_quote(data)?)),
            (Service::Boats, _) => parse_boats(data),
            _ => unreachable!("ProtocolCodec::new validates service thresholds"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReceivedMessage {
    pub received_at: DateTime<Utc>,
    pub message: ServerMessage,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ServerMessage {
    Market(MarketData),
    Information(Information),
    Heartbeat(Response),
    Raw(RawMessage),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Information {
    pub acknowledgement: Acknowledgement,
    pub response: Response,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Acknowledgement {
    /// Reply to the first subscribe frame of a connection.
    Subscribed(SubscriptionId),
    /// Reply to a later subscribe or unsubscribe frame, which lists the current tickers.
    Updated,
}

#[derive(Clone, Eq, PartialEq)]
pub struct Response {
    pub code: i64,
    pub message: String,
}

impl fmt::Debug for Response {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Response")
            .field("code", &self.code)
            .field("message", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RawMessageType {
    Update,
    Delete,
    Error,
}

#[derive(Clone, PartialEq)]
pub struct RawMessage {
    pub message_type: RawMessageType,
    pub payload: Value,
}

impl fmt::Debug for RawMessage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RawMessage")
            .field("message_type", &self.message_type)
            .field("payload", &"[REDACTED]")
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MarketData {
    IexReference(ReferenceUpdate),
    IexTops(IexTopsUpdate),
    ConsolidatedReference(ReferenceUpdate),
    ConsolidatedLiquidity(ConsolidatedLiquidityUpdate),
    CryptoQuote(CryptoQuoteUpdate),
    CryptoTrade(CryptoTradeUpdate),
    ForexQuote(ForexQuoteUpdate),
    BoatsQuote(BoatsQuoteUpdate),
    BoatsTrade(BoatsTradeUpdate),
    BoatsBreak(BoatsTradeUpdate),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReferenceUpdate {
    pub vendor_timestamp: String,
    pub ticker: String,
    pub reference_price: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IexUpdateKind {
    Trade,
    Quote,
    Break,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IexTopsUpdate {
    pub update_kind: IexUpdateKind,
    pub vendor_timestamp: String,
    pub epoch_nanoseconds: i64,
    pub ticker: String,
    pub bid_size: Option<i32>,
    pub bid_price: Option<f64>,
    pub mid_price: Option<f64>,
    pub ask_price: Option<f64>,
    pub ask_size: Option<i32>,
    pub last_price: Option<f64>,
    pub last_size: Option<i32>,
    pub halted: i32,
    pub after_hours: i32,
    pub intermarket_sweep_order: i32,
    pub odd_lot: Option<i32>,
    pub rule_611: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConsolidatedLiquidityUpdate {
    pub vendor_timestamp: String,
    pub ticker: String,
    pub liquidity_spread: f64,
    pub liquidity_bid_size: i32,
    pub liquidity_bid_price: f64,
    pub reference_price: f64,
    pub liquidity_ask_price: f64,
    pub liquidity_ask_size: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CryptoQuoteUpdate {
    pub vendor_timestamp: String,
    pub ticker: String,
    pub exchange: String,
    pub bid_size: Option<f64>,
    pub bid_price: Option<f64>,
    pub mid_price: Option<f64>,
    pub ask_size: Option<f64>,
    pub ask_price: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CryptoTradeUpdate {
    pub vendor_timestamp: String,
    pub ticker: String,
    pub exchange: String,
    pub last_size: f64,
    pub last_price: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ForexQuoteUpdate {
    pub vendor_timestamp: String,
    pub ticker: String,
    pub bid_size: Option<f64>,
    pub bid_price: Option<f64>,
    pub mid_price: Option<f64>,
    pub ask_size: Option<f64>,
    pub ask_price: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoatsQuoteUpdate {
    pub vendor_timestamp: String,
    pub epoch_nanoseconds: i64,
    pub ticker: String,
    pub bid_size: Option<i32>,
    pub bid_price: Option<f64>,
    pub mid_price: Option<f64>,
    pub ask_price: Option<f64>,
    pub ask_size: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoatsTradeUpdate {
    pub vendor_timestamp: String,
    pub epoch_nanoseconds: i64,
    pub ticker: String,
    pub last_price: f64,
    pub last_size: i32,
    pub sale_conditions: [String; 4],
}

fn parse_reference(data: &[Value]) -> Result<ReferenceUpdate, TiingoError> {
    require_length(data, 3)?;
    Ok(ReferenceUpdate {
        vendor_timestamp: required_string(&data[0])?,
        ticker: required_string(&data[1])?,
        reference_price: required_f64(&data[2])?,
    })
}

fn parse_information(object: &serde_json::Map<String, Value>) -> Result<Information, TiingoError> {
    let data = object
        .get("data")
        .and_then(Value::as_object)
        .ok_or_else(|| protocol_error("information data must be an object"))?;
    let acknowledgement =
        if let Some(subscription_id) = data.get("subscriptionId") {
            Acknowledgement::Subscribed(serde_json::from_value(subscription_id.clone()).map_err(
                |_| protocol_error("subscriptionId must be an unsigned integer or string"),
            )?)
        } else if data.contains_key("thresholdLevel")
            && data.get("tickers").is_some_and(Value::is_array)
        {
            Acknowledgement::Updated
        } else {
            return Err(protocol_error(
                "information data must have a subscriptionId or the current tickers",
            ));
        };
    Ok(Information {
        acknowledgement,
        response: parse_response(object)?,
    })
}

fn parse_response(object: &serde_json::Map<String, Value>) -> Result<Response, TiingoError> {
    let response = object
        .get("response")
        .and_then(Value::as_object)
        .ok_or_else(|| protocol_error("response must be an object"))?;
    Ok(Response {
        code: response
            .get("code")
            .and_then(Value::as_i64)
            .ok_or_else(|| protocol_error("response code must be an integer"))?,
        message: response
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| protocol_error("response message must be a string"))?,
    })
}

fn parse_iex_tops(data: &[Value]) -> Result<IexTopsUpdate, TiingoError> {
    require_length(data, 16)?;
    let update_kind = match required_string(&data[0])?.as_str() {
        "T" => IexUpdateKind::Trade,
        "Q" => IexUpdateKind::Quote,
        "B" => IexUpdateKind::Break,
        _ => return Err(protocol_error("IEX update kind must be T, Q, or B")),
    };
    Ok(IexTopsUpdate {
        update_kind,
        vendor_timestamp: required_string(&data[1])?,
        epoch_nanoseconds: required_i64(&data[2])?,
        ticker: required_string(&data[3])?,
        bid_size: optional_i32(&data[4])?,
        bid_price: optional_f64(&data[5])?,
        mid_price: optional_f64(&data[6])?,
        ask_price: optional_f64(&data[7])?,
        ask_size: optional_i32(&data[8])?,
        last_price: optional_f64(&data[9])?,
        last_size: optional_i32(&data[10])?,
        halted: required_i32(&data[11])?,
        after_hours: required_i32(&data[12])?,
        intermarket_sweep_order: required_i32(&data[13])?,
        odd_lot: optional_i32(&data[14])?,
        rule_611: optional_i32(&data[15])?,
    })
}

fn parse_consolidated_liquidity(
    data: &[Value],
) -> Result<ConsolidatedLiquidityUpdate, TiingoError> {
    require_length(data, 8)?;
    Ok(ConsolidatedLiquidityUpdate {
        vendor_timestamp: required_string(&data[0])?,
        ticker: required_string(&data[1])?,
        liquidity_spread: required_f64(&data[2])?,
        liquidity_bid_size: required_i32(&data[3])?,
        liquidity_bid_price: required_f64(&data[4])?,
        reference_price: required_f64(&data[5])?,
        liquidity_ask_price: required_f64(&data[6])?,
        liquidity_ask_size: required_i32(&data[7])?,
    })
}

fn parse_crypto(data: &[Value]) -> Result<MarketData, TiingoError> {
    match data.first().and_then(Value::as_str) {
        Some("Q") => {
            require_length(data, 9)?;
            Ok(MarketData::CryptoQuote(CryptoQuoteUpdate {
                ticker: required_string(&data[1])?,
                vendor_timestamp: required_string(&data[2])?,
                exchange: required_string(&data[3])?,
                bid_size: optional_f64(&data[4])?,
                bid_price: optional_f64(&data[5])?,
                mid_price: optional_f64(&data[6])?,
                ask_size: optional_f64(&data[7])?,
                ask_price: optional_f64(&data[8])?,
            }))
        }
        Some("T") => {
            require_length(data, 6)?;
            Ok(MarketData::CryptoTrade(CryptoTradeUpdate {
                ticker: required_string(&data[1])?,
                vendor_timestamp: required_string(&data[2])?,
                exchange: required_string(&data[3])?,
                last_size: required_f64(&data[4])?,
                last_price: required_f64(&data[5])?,
            }))
        }
        _ => Err(protocol_error("crypto update kind must be Q or T")),
    }
}

fn parse_forex_quote(data: &[Value]) -> Result<ForexQuoteUpdate, TiingoError> {
    require_length(data, 8)?;
    if data[0] != "Q" {
        return Err(protocol_error("forex update kind must be Q"));
    }
    Ok(ForexQuoteUpdate {
        ticker: required_string(&data[1])?,
        vendor_timestamp: required_string(&data[2])?,
        bid_size: optional_f64(&data[3])?,
        bid_price: optional_f64(&data[4])?,
        mid_price: optional_f64(&data[5])?,
        ask_size: optional_f64(&data[6])?,
        ask_price: optional_f64(&data[7])?,
    })
}

fn parse_boats(data: &[Value]) -> Result<MarketData, TiingoError> {
    match data.first().and_then(Value::as_str) {
        Some("Q") => {
            require_length(data, 9)?;
            Ok(MarketData::BoatsQuote(BoatsQuoteUpdate {
                vendor_timestamp: required_string(&data[1])?,
                epoch_nanoseconds: required_i64(&data[2])?,
                ticker: required_string(&data[3])?,
                bid_size: optional_i32(&data[4])?,
                bid_price: optional_f64(&data[5])?,
                mid_price: optional_f64(&data[6])?,
                ask_price: optional_f64(&data[7])?,
                ask_size: optional_i32(&data[8])?,
            }))
        }
        Some("T") => Ok(MarketData::BoatsTrade(parse_boats_trade(data)?)),
        Some("B") => Ok(MarketData::BoatsBreak(parse_boats_trade(data)?)),
        _ => Err(protocol_error("BOATS update kind must be Q, T, or B")),
    }
}

fn parse_boats_trade(data: &[Value]) -> Result<BoatsTradeUpdate, TiingoError> {
    require_length(data, 10)?;
    Ok(BoatsTradeUpdate {
        vendor_timestamp: required_string(&data[1])?,
        epoch_nanoseconds: required_i64(&data[2])?,
        ticker: required_string(&data[3])?,
        last_price: required_f64(&data[4])?,
        last_size: required_i32(&data[5])?,
        sale_conditions: [
            required_string(&data[6])?,
            required_string(&data[7])?,
            required_string(&data[8])?,
            required_string(&data[9])?,
        ],
    })
}

fn require_length(data: &[Value], expected: usize) -> Result<(), TiingoError> {
    if data.len() != expected {
        return Err(protocol_error("market message data has the wrong length"));
    }
    Ok(())
}

fn required_string(value: &Value) -> Result<String, TiingoError> {
    value
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| protocol_error("market message field must be a string"))
}

fn required_i64(value: &Value) -> Result<i64, TiingoError> {
    value
        .as_i64()
        .ok_or_else(|| protocol_error("market message field must be an integer"))
}

fn required_i32(value: &Value) -> Result<i32, TiingoError> {
    required_i64(value)?
        .try_into()
        .map_err(|_| protocol_error("market message integer is out of range"))
}

fn required_f64(value: &Value) -> Result<f64, TiingoError> {
    let value = value
        .as_f64()
        .filter(|value| value.is_finite())
        .ok_or_else(|| protocol_error("market message field must be a finite number"))?;
    Ok(value)
}

fn optional_i32(value: &Value) -> Result<Option<i32>, TiingoError> {
    if value.is_null() {
        return Ok(None);
    }
    required_i32(value).map(Some)
}

fn optional_f64(value: &Value) -> Result<Option<f64>, TiingoError> {
    if value.is_null() {
        return Ok(None);
    }
    required_f64(value).map(Some)
}

fn protocol_error(reason: &'static str) -> TiingoError {
    TiingoError::WebSocketProtocol { reason }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionCommand {
    event_name: SubscriptionAction,
    authorization: Authorization,
    event_data: EventData,
}

impl fmt::Debug for SubscriptionCommand {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SubscriptionCommand")
            .field("event_name", &self.event_name)
            .field("credential", &self.authorization)
            .field("event_data", &self.event_data)
            .finish()
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EventData {
    threshold_level: u8,
    tickers: Vec<String>,
}
