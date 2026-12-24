use chrono::{DateTime, Utc};
use serde_json::json;
use tiingo_mcp::{
    error::TiingoError,
    websocket::protocol::{
        Acknowledgement, Authorization, BoatsQuoteUpdate, BoatsTradeUpdate,
        ConsolidatedLiquidityUpdate, CryptoQuoteUpdate, CryptoTradeUpdate, ForexQuoteUpdate,
        IexTopsUpdate, IexUpdateKind, Information, MarketData, ProtocolCodec, RawMessage,
        RawMessageType, ReceivedMessage, ReferenceUpdate, Response, ServerMessage, Service,
        SubscriptionAction, SubscriptionId,
    },
};

fn received_at() -> DateTime<Utc> {
    "2026-08-25T14:30:01Z".parse().unwrap()
}

#[test]
fn websocket_services_expose_only_the_approved_endpoints_and_codes() {
    assert_eq!(Service::Iex.code(), "iex");
    assert_eq!(Service::Iex.endpoint(), "wss://api.tiingo.com/iex");
    assert_eq!(Service::Consolidated.code(), "cons");
    assert_eq!(
        Service::Consolidated.endpoint(),
        "wss://api.tiingo.com/equity/intraday"
    );
    assert_eq!(Service::Crypto.code(), "crypto_data");
    assert_eq!(Service::Crypto.endpoint(), "wss://api.tiingo.com/crypto");
    assert_eq!(Service::Forex.code(), "fx");
    assert_eq!(Service::Forex.endpoint(), "wss://api.tiingo.com/fx");
    assert_eq!(Service::Boats.code(), "boats");
    assert_eq!(Service::Boats.endpoint(), "wss://api.tiingo.com/boats");
}

#[test]
fn websocket_services_accept_only_documented_thresholds_and_name_the_valid_ones() {
    for (service, default, accepted, rejected, listed) in [
        (
            Service::Iex,
            6,
            &[0, 5, 6][..],
            &[4, 7][..],
            "iex; valid levels: 0, 5, 6",
        ),
        (
            Service::Consolidated,
            6,
            &[4, 6],
            &[0, 5],
            "consolidated; valid levels: 4, 6",
        ),
        (
            Service::Crypto,
            5,
            &[2, 5],
            &[0, 6, 7],
            "crypto; valid levels: 2, 5",
        ),
        (
            Service::Forex,
            4,
            &[4, 5, 6],
            &[2, 7],
            "forex; valid levels: 4, 5, 6",
        ),
        (
            Service::Boats,
            3,
            &[3],
            &[0, 5, 6],
            "boats; valid levels: 3",
        ),
    ] {
        assert_eq!(service.default_threshold_level(), default);
        for threshold in accepted {
            ProtocolCodec::new(service, *threshold).unwrap();
        }
        for threshold in rejected {
            let Err(error @ TiingoError::Validation(_)) = ProtocolCodec::new(service, *threshold)
            else {
                panic!("{service:?} must reject level {threshold}");
            };
            assert!(error.to_string().contains(listed), "{error}");
        }
    }
}

#[test]
fn every_command_serializes_the_threshold_and_tickers_without_a_subscription_id() {
    let codec = ProtocolCodec::new(Service::Forex, 4).unwrap();

    for (action, event_name) in [
        (SubscriptionAction::Subscribe, "subscribe"),
        (SubscriptionAction::Unsubscribe, "unsubscribe"),
    ] {
        let frame = codec.command(
            action,
            Authorization::new("<token>"),
            vec!["eurusd".to_owned(), "gbpusd".to_owned()],
        );
        assert_eq!(
            serde_json::to_string(&frame).unwrap(),
            format!(
                r#"{{"eventName":"{event_name}","authorization":"<token>","eventData":{{"thresholdLevel":4,"tickers":["eurusd","gbpusd"]}}}}"#
            )
        );
    }
}

#[test]
fn authorization_is_redacted_from_debug_output() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();
    let authorization = Authorization::new("debug-frame-secret");
    let frame = codec.command(
        SubscriptionAction::Subscribe,
        authorization.clone(),
        vec!["spy".to_owned()],
    );

    for rendered in [format!("{authorization:?}"), format!("{frame:?}")] {
        assert!(!rendered.contains("debug-frame-secret"));
        assert!(!rendered.to_ascii_lowercase().contains("authorization"));
        assert!(rendered.contains("[REDACTED]"));
    }
}

#[test]
fn upstream_subscription_ids_are_redacted_from_debug_output() {
    let subscription_id = SubscriptionId::String("upstream-debug-secret".into());

    let rendered = format!("{subscription_id:?}");
    assert!(!rendered.contains("upstream-debug-secret"));
    assert!(rendered.contains("[REDACTED]"));
}

#[test]
fn decodes_the_exact_iex_reference_array_and_both_timestamps() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();

    let message = codec
        .decode(
            br#"{"service":"iex","messageType":"A","data":["2026-08-25T14:30:00.123456789Z","spy",647.25]}"#,
            received_at(),
        )
        .unwrap();

    assert_eq!(
        message,
        ReceivedMessage {
            received_at: received_at(),
            message: ServerMessage::Market(MarketData::IexReference(ReferenceUpdate {
                vendor_timestamp: "2026-08-25T14:30:00.123456789Z".to_owned(),
                ticker: "spy".to_owned(),
                reference_price: 647.25,
            })),
        }
    );
}

#[test]
fn decodes_iex_trade_quote_and_break_arrays_with_documented_null_slots() {
    let codec = ProtocolCodec::new(Service::Iex, 0).unwrap();
    let fixtures = [
        (
            br#"{"service":"iex","messageType":"A","data":["T","2026-08-25T14:30:00.000000001Z",1787668200000000001,"spy",null,null,null,null,null,647.25,100,0,0,1,0,1]}"#.as_slice(),
            IexUpdateKind::Trade,
            None,
            Some(647.25),
        ),
        (
            br#"{"service":"iex","messageType":"A","data":["Q","2026-08-25T14:30:00.000000002Z",1787668200000000002,"spy",200,647.20,647.225,647.25,300,null,null,0,0,0,null,null]}"#.as_slice(),
            IexUpdateKind::Quote,
            Some(647.20),
            None,
        ),
        (
            br#"{"service":"iex","messageType":"A","data":["B","2026-08-25T14:30:00.000000003Z",1787668200000000003,"spy",null,null,null,null,null,647.10,50,0,1,0,null,null]}"#.as_slice(),
            IexUpdateKind::Break,
            None,
            Some(647.10),
        ),
    ];

    for (payload, expected_kind, expected_bid, expected_last) in fixtures {
        let ReceivedMessage {
            received_at: actual_received_at,
            message: ServerMessage::Market(MarketData::IexTops(update)),
        } = codec.decode(payload, received_at()).unwrap()
        else {
            panic!("expected an IEX TOPS update");
        };

        assert_eq!(actual_received_at, received_at());
        assert_eq!(update.update_kind, expected_kind);
        assert_eq!(update.vendor_timestamp.len(), 30);
        assert_eq!(update.ticker, "spy");
        assert_eq!(update.bid_price, expected_bid);
        assert_eq!(update.last_price, expected_last);
    }
}

#[test]
fn decodes_every_iex_tops_field_without_reordering() {
    let codec = ProtocolCodec::new(Service::Iex, 5).unwrap();

    let ReceivedMessage {
        message: ServerMessage::Market(MarketData::IexTops(update)),
        ..
    } = codec
        .decode(
            br#"{"service":"iex","messageType":"A","data":["T","2026-08-25T14:30:00Z",1787668200000000000,"spy",10,647.1,647.2,647.3,20,647.25,100,0,1,1,0,1]}"#,
            received_at(),
        )
        .unwrap()
    else {
        panic!("expected an IEX TOPS update");
    };

    assert_eq!(
        update,
        IexTopsUpdate {
            update_kind: IexUpdateKind::Trade,
            vendor_timestamp: "2026-08-25T14:30:00Z".to_owned(),
            epoch_nanoseconds: 1_787_668_200_000_000_000,
            ticker: "spy".to_owned(),
            bid_size: Some(10),
            bid_price: Some(647.1),
            mid_price: Some(647.2),
            ask_price: Some(647.3),
            ask_size: Some(20),
            last_price: Some(647.25),
            last_size: Some(100),
            halted: 0,
            after_hours: 1,
            intermarket_sweep_order: 1,
            odd_lot: Some(0),
            rule_611: Some(1),
        }
    );
}

#[test]
fn decodes_the_exact_consolidated_reference_array() {
    let codec = ProtocolCodec::new(Service::Consolidated, 6).unwrap();

    let ReceivedMessage {
        message: ServerMessage::Market(MarketData::ConsolidatedReference(update)),
        ..
    } = codec
        .decode(
            br#"{"service":"cons","messageType":"A","data":["2026-08-25T14:30:00Z","spy",647.25]}"#,
            received_at(),
        )
        .unwrap()
    else {
        panic!("expected a consolidated reference update");
    };

    assert_eq!(
        update,
        ReferenceUpdate {
            vendor_timestamp: "2026-08-25T14:30:00Z".to_owned(),
            ticker: "spy".to_owned(),
            reference_price: 647.25,
        }
    );
}

#[test]
fn decodes_the_exact_consolidated_liquidity_array() {
    let codec = ProtocolCodec::new(Service::Consolidated, 4).unwrap();

    let ReceivedMessage {
        message: ServerMessage::Market(MarketData::ConsolidatedLiquidity(update)),
        ..
    } = codec
        .decode(
            br#"{"service":"cons","messageType":"A","data":["2026-08-25T14:30:00Z","spy",0.0004,120,647.10,647.25,647.40,180]}"#,
            received_at(),
        )
        .unwrap()
    else {
        panic!("expected a consolidated liquidity update");
    };

    assert_eq!(
        update,
        ConsolidatedLiquidityUpdate {
            vendor_timestamp: "2026-08-25T14:30:00Z".to_owned(),
            ticker: "spy".to_owned(),
            liquidity_spread: 0.0004,
            liquidity_bid_size: 120,
            liquidity_bid_price: 647.10,
            reference_price: 647.25,
            liquidity_ask_price: 647.40,
            liquidity_ask_size: 180,
        }
    );
}

/// Decode one market message and return only its typed event.
fn decode_market(service: Service, threshold: u8, payload: &[u8]) -> MarketData {
    let received = ProtocolCodec::new(service, threshold)
        .unwrap()
        .decode(payload, received_at())
        .unwrap();
    let ServerMessage::Market(data) = received.message else {
        panic!("expected a market message");
    };
    data
}

#[test]
fn decodes_the_exact_forex_quote_array_at_every_level() {
    for threshold in [4, 5, 6] {
        assert_eq!(
            decode_market(
                Service::Forex,
                threshold,
                br#"{"service":"fx","messageType":"A","data":["Q","gbpusd","2026-12-24T20:45:29.657000+00:00",1000000.0,1.279,1.27904,2000000.0,1.27908]}"#,
            ),
            MarketData::ForexQuote(ForexQuoteUpdate {
                vendor_timestamp: "2026-12-24T20:45:29.657000+00:00".to_owned(),
                ticker: "gbpusd".to_owned(),
                bid_size: Some(1_000_000.0),
                bid_price: Some(1.279),
                mid_price: Some(1.27904),
                ask_size: Some(2_000_000.0),
                ask_price: Some(1.27908),
            })
        );
    }
}

#[test]
fn decodes_the_exact_crypto_quote_and_trade_arrays() {
    assert_eq!(
        decode_market(
            Service::Crypto,
            2,
            br#"{"service":"crypto_data","messageType":"A","data":["Q","btcusd","2026-12-24T20:45:30.327630+00:00","gdax",0.04760587,48384.76,48384.765,0.00738454,48384.77]}"#,
        ),
        MarketData::CryptoQuote(CryptoQuoteUpdate {
            vendor_timestamp: "2026-12-24T20:45:30.327630+00:00".to_owned(),
            ticker: "btcusd".to_owned(),
            exchange: "gdax".to_owned(),
            bid_size: Some(0.04760587),
            bid_price: Some(48384.76),
            mid_price: Some(48384.765),
            ask_size: Some(0.00738454),
            ask_price: Some(48384.77),
        })
    );
    for threshold in [2, 5] {
        assert_eq!(
            decode_market(
                Service::Crypto,
                threshold,
                br#"{"service":"crypto_data","messageType":"A","data":["T","ethusd","2026-12-24T20:45:30.322201+00:00","gdax",2.02850086,1541.6790628537865]}"#,
            ),
            MarketData::CryptoTrade(CryptoTradeUpdate {
                vendor_timestamp: "2026-12-24T20:45:30.322201+00:00".to_owned(),
                ticker: "ethusd".to_owned(),
                exchange: "gdax".to_owned(),
                last_size: 2.02850086,
                last_price: 1541.6790628537865,
            })
        );
    }
}

#[test]
fn decodes_the_exact_boats_quote_trade_and_break_arrays() {
    assert_eq!(
        decode_market(
            Service::Boats,
            3,
            br#"{"service":"boats","messageType":"A","data":["Q","2026-12-23T21:33:45.383129126-05:00",1798079625383129126,"vym",100,81.58,81.585,81.59,300]}"#,
        ),
        MarketData::BoatsQuote(BoatsQuoteUpdate {
            vendor_timestamp: "2026-12-23T21:33:45.383129126-05:00".to_owned(),
            epoch_nanoseconds: 1798079625383129126,
            ticker: "vym".to_owned(),
            bid_size: Some(100),
            bid_price: Some(81.58),
            mid_price: Some(81.585),
            ask_price: Some(81.59),
            ask_size: Some(300),
        })
    );
    let trade = BoatsTradeUpdate {
        vendor_timestamp: "2026-12-23T21:33:45.594808294-05:00".to_owned(),
        epoch_nanoseconds: 1798079625594808294,
        ticker: "wes".to_owned(),
        last_price: 50.285,
        last_size: 200,
        sale_conditions: ["@", "F", "", "X"].map(str::to_owned),
    };
    for (kind, expected) in [
        ("T", MarketData::BoatsTrade(trade.clone())),
        ("B", MarketData::BoatsBreak(trade)),
    ] {
        let payload = format!(
            r#"{{"service":"boats","messageType":"A","data":["{kind}","2026-12-23T21:33:45.594808294-05:00",1798079625594808294,"wes",50.285,200,"@","F","","X"]}}"#
        );
        assert_eq!(
            decode_market(Service::Boats, 3, payload.as_bytes()),
            expected
        );
    }
}

#[test]
fn decodes_one_sided_books_with_null_quote_fields() {
    let MarketData::BoatsQuote(boats) = decode_market(
        Service::Boats,
        3,
        br#"{"service":"boats","messageType":"A","data":["Q","2026-12-23T21:33:45-05:00",1,"vym",100,81.58,null,null,null]}"#,
    ) else {
        panic!("expected a BOATS quote");
    };
    assert_eq!((boats.bid_price, boats.mid_price), (Some(81.58), None));
    assert_eq!((boats.ask_price, boats.ask_size), (None, None));

    let MarketData::ForexQuote(forex) = decode_market(
        Service::Forex,
        4,
        br#"{"service":"fx","messageType":"A","data":["Q","usdngn","2026-12-24T20:45:29+00:00",null,null,null,1000000.0,1450.5]}"#,
    ) else {
        panic!("expected a forex quote");
    };
    assert_eq!((forex.bid_price, forex.mid_price), (None, None));

    let MarketData::CryptoQuote(crypto) = decode_market(
        Service::Crypto,
        2,
        br#"{"service":"crypto_data","messageType":"A","data":["Q","btcusd","2026-12-24T20:45:30+00:00","gdax",1,48384,null,null,null]}"#,
    ) else {
        panic!("expected a crypto quote");
    };
    assert_eq!((crypto.bid_size, crypto.ask_price), (Some(1.0), None));
}

#[test]
fn rejects_undocumented_crypto_forex_and_boats_arrays() {
    for (service, threshold, payloads) in [
        (
            Service::Crypto,
            2,
            &[
                br#"{"service":"crypto","messageType":"A","data":["T","ethusd","date","gdax",1.0,2.0]}"#
                    .as_slice(),
                br#"{"service":"crypto_data","messageType":"A","data":[]}"#,
                br#"{"service":"crypto_data","messageType":"A","data":["B","ethusd","date","gdax",1.0,2.0]}"#,
                br#"{"service":"crypto_data","messageType":"A","data":["T","ethusd","date","gdax",1.0]}"#,
                br#"{"service":"crypto_data","messageType":"A","data":["T","ethusd","date","gdax",1.0,null]}"#,
                br#"{"service":"crypto_data","messageType":"A","data":["Q","ethusd","date","gdax",1.0,2.0]}"#,
                br#"{"service":"crypto_data","messageType":"A","data":["Q","ethusd","date","gdax",1.0,"2.0",2.0,1.0,2.0]}"#,
            ][..],
        ),
        (
            Service::Forex,
            4,
            &[
                br#"{"service":"fx","messageType":"A","data":["T","eurusd","date",1.0,1.0,1.0,1.0,1.0]}"#
                    .as_slice(),
                br#"{"service":"fx","messageType":"A","data":["Q","eurusd","date",1.0,1.0,1.0,1.0]}"#,
                br#"{"service":"fx","messageType":"A","data":["Q",7,"date",1.0,1.0,1.0,1.0,1.0]}"#,
            ],
        ),
        (
            Service::Boats,
            3,
            &[
                br#"{"service":"boats","messageType":"A","data":["X","date",1,"spy",1,1.0,1.0,1.0,1]}"#
                    .as_slice(),
                br#"{"service":"boats","messageType":"A","data":["Q","date",1,"spy",1,1.0,1.0,1.0]}"#,
                br#"{"service":"boats","messageType":"A","data":["T","date",1,"spy",1.0,1,"@","F",""]}"#,
                br#"{"service":"boats","messageType":"A","data":["T","date",1,"spy",1.0,1,"@","F","",4]}"#,
            ],
        ),
    ] {
        let codec = ProtocolCodec::new(service, threshold).unwrap();
        for payload in payloads {
            assert_protocol_error(&codec, payload);
        }
    }
}

#[test]
fn decodes_information_with_a_subscription_id_or_the_current_tickers() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();

    for (payload, acknowledgement) in [
        (
            br#"{"data":{"subscriptionId":61},"response":{"message":"Success","code":200},"messageType":"I"}"#.as_slice(),
            Acknowledgement::Subscribed(SubscriptionId::Number(61)),
        ),
        (
            br#"{"data":{"subscriptionId":"upstream-61"},"response":{"message":"Success","code":200},"messageType":"I"}"#.as_slice(),
            Acknowledgement::Subscribed(SubscriptionId::String("upstream-61".to_owned())),
        ),
        (
            br#"{"response":{"code":200,"message":"Success"},"data":{"thresholdLevel":"5","tickers":["ethusd","btcusd"]},"messageType":"I"}"#.as_slice(),
            Acknowledgement::Updated,
        ),
        (
            br#"{"response":{"code":200,"message":"Success"},"data":{"thresholdLevel":"5","tickers":[]},"messageType":"I"}"#.as_slice(),
            Acknowledgement::Updated,
        ),
    ] {
        assert_eq!(
            codec.decode(payload, received_at()).unwrap(),
            ReceivedMessage {
                received_at: received_at(),
                message: ServerMessage::Information(Information {
                    acknowledgement,
                    response: Response {
                        code: 200,
                        message: "Success".to_owned(),
                    },
                }),
            }
        );
    }
}

#[test]
fn decodes_heartbeat_response() {
    let codec = ProtocolCodec::new(Service::Consolidated, 6).unwrap();

    assert_eq!(
        codec
            .decode(
                br#"{"response":{"message":"HeartBeat","code":200},"messageType":"H"}"#,
                received_at(),
            )
            .unwrap(),
        ReceivedMessage {
            received_at: received_at(),
            message: ServerMessage::Heartbeat(Response {
                code: 200,
                message: "HeartBeat".to_owned(),
            }),
        }
    );
}

#[test]
fn preserves_the_complete_undocumented_update_delete_and_error_payloads() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();
    let fixtures = [
        ("U", RawMessageType::Update),
        ("D", RawMessageType::Delete),
        ("E", RawMessageType::Error),
    ];

    for (message_type, expected_type) in fixtures {
        let payload = json!({
            "service": "iex",
            "messageType": message_type,
            "data": {"vendorOwned": [1, null, {"nested": true}]},
            "response": {"code": 409, "message": "vendor detail"}
        });
        let bytes = serde_json::to_vec(&payload).unwrap();

        assert_eq!(
            codec.decode(&bytes, received_at()).unwrap(),
            ReceivedMessage {
                received_at: received_at(),
                message: ServerMessage::Raw(RawMessage {
                    message_type: expected_type,
                    payload,
                }),
            }
        );
    }
}

#[test]
fn raw_vendor_payloads_are_preserved_but_never_debug_printed() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();
    let decoded = codec
        .decode(
            br#"{"messageType":"E","authorization":"debug-vendor-secret","data":{"token":"debug-vendor-secret"}}"#,
            received_at(),
        )
        .unwrap();

    let ServerMessage::Raw(raw) = &decoded.message else {
        panic!("expected a raw vendor message");
    };
    assert_eq!(raw.payload["authorization"], "debug-vendor-secret");
    let rendered = format!("{decoded:?}");
    assert!(!rendered.contains("debug-vendor-secret"));
    assert!(!rendered.to_ascii_lowercase().contains("authorization"));
    assert!(rendered.contains("[REDACTED]"));
}

#[test]
fn vendor_response_messages_are_preserved_but_never_debug_printed() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();
    let decoded = codec
        .decode(
            br#"{"data":{"subscriptionId":61},"response":{"message":"Authorization error-secret","code":401},"messageType":"I"}"#,
            received_at(),
        )
        .unwrap();

    let ServerMessage::Information(information) = &decoded.message else {
        panic!("expected an information message");
    };
    assert_eq!(information.response.message, "Authorization error-secret");
    let rendered = format!("{decoded:?}");
    assert!(!rendered.contains("error-secret"));
    assert!(!rendered.to_ascii_lowercase().contains("authorization"));
    assert!(rendered.contains("[REDACTED]"));
}

fn assert_protocol_error(codec: &ProtocolCodec, payload: &[u8]) {
    assert!(matches!(
        codec.decode(payload, received_at()),
        Err(TiingoError::WebSocketProtocol { .. })
    ));
}

#[test]
fn rejects_partial_and_coalesced_json_inside_one_completed_websocket_message() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();
    let complete =
        br#"{"service":"iex","messageType":"A","data":["2026-08-25T14:30:00Z","spy",647.25]}"#;
    let split = complete.len() / 2;

    assert_protocol_error(&codec, &complete[..split]);
    assert_protocol_error(&codec, &complete[split..]);

    let mut coalesced = complete.to_vec();
    coalesced
        .extend_from_slice(br#"{"response":{"message":"HeartBeat","code":200},"messageType":"H"}"#);
    assert_protocol_error(&codec, &coalesced);
}

#[test]
fn rejects_invalid_json_utf8_and_non_object_envelopes_without_panicking() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();

    for payload in [
        br#"{"messageType":}"#.as_slice(),
        &[0xff, 0xfe, 0xfd],
        br#"[]"#.as_slice(),
        br#"null"#.as_slice(),
    ] {
        assert_protocol_error(&codec, payload);
    }
}

#[test]
fn rejects_unknown_or_wrongly_typed_global_message_types() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();

    for payload in [
        br#"{}"#.as_slice(),
        br#"{"messageType":7}"#.as_slice(),
        br#"{"messageType":"Z"}"#.as_slice(),
        br#"{"messageType":"AA"}"#.as_slice(),
    ] {
        assert_protocol_error(&codec, payload);
    }
}

#[test]
fn rejects_market_data_from_the_wrong_or_wrongly_typed_service() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();

    for payload in [
        br#"{"service":"cons","messageType":"A","data":["2026-08-25T14:30:00Z","spy",647.25]}"#
            .as_slice(),
        br#"{"service":7,"messageType":"A","data":["2026-08-25T14:30:00Z","spy",647.25]}"#
            .as_slice(),
        br#"{"messageType":"A","data":["2026-08-25T14:30:00Z","spy",647.25]}"#.as_slice(),
    ] {
        assert_protocol_error(&codec, payload);
    }
}

#[test]
fn rejects_arrays_that_do_not_match_the_configured_service_threshold() {
    let fixtures = [
        (
            ProtocolCodec::new(Service::Iex, 6).unwrap(),
            br#"{"service":"iex","messageType":"A","data":["Q","2026-08-25T14:30:00Z",1,"spy",1,1.0,1.0,1.0,1,null,null,0,0,0,null,null]}"#.as_slice(),
        ),
        (
            ProtocolCodec::new(Service::Iex, 0).unwrap(),
            br#"{"service":"iex","messageType":"A","data":["2026-08-25T14:30:00Z","spy",647.25]}"#.as_slice(),
        ),
        (
            ProtocolCodec::new(Service::Consolidated, 4).unwrap(),
            br#"{"service":"cons","messageType":"A","data":["2026-08-25T14:30:00Z","spy",647.25]}"#.as_slice(),
        ),
        (
            ProtocolCodec::new(Service::Consolidated, 6).unwrap(),
            br#"{"service":"cons","messageType":"A","data":["2026-08-25T14:30:00Z","spy",0.1,1,1.0,1.0,1.0,1]}"#.as_slice(),
        ),
    ];

    for (codec, payload) in fixtures {
        assert_protocol_error(&codec, payload);
    }
}

#[test]
fn rejects_wrong_market_array_lengths_and_field_types() {
    let reference = ProtocolCodec::new(Service::Iex, 6).unwrap();
    for payload in [
        br#"{"service":"iex","messageType":"A","data":{}}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":[]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["date","spy",1.0,2.0]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":[7,"spy",1.0]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["date",7,1.0]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["date","spy","1.0"]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["date","spy",null]}"#.as_slice(),
    ] {
        assert_protocol_error(&reference, payload);
    }

    let tops = ProtocolCodec::new(Service::Iex, 0).unwrap();
    for payload in [
        br#"{"service":"iex","messageType":"A","data":["X","date",1,"spy",1,1.0,1.0,1.0,1,1.0,1,0,0,0,0,0]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["Q",7,1,"spy",1,1.0,1.0,1.0,1,null,null,0,0,0,null,null]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["Q","date",1.5,"spy",1,1.0,1.0,1.0,1,null,null,0,0,0,null,null]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["Q","date",1,7,1,1.0,1.0,1.0,1,null,null,0,0,0,null,null]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["Q","date",1,"spy","1",1.0,1.0,1.0,1,null,null,0,0,0,null,null]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["Q","date",1,"spy",1,"1.0",1.0,1.0,1,null,null,0,0,0,null,null]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["Q","date",1,"spy",1,1.0,1.0,1.0,1,null,null,null,0,0,null,null]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["Q","date",1,"spy",1,1.0,1.0,1.0,1,null,null,0,null,0,null,null]}"#.as_slice(),
        br#"{"service":"iex","messageType":"A","data":["Q","date",1,"spy",1,1.0,1.0,1.0,1,null,null,0,0,null,null,null]}"#.as_slice(),
    ] {
        assert_protocol_error(&tops, payload);
    }

    let liquidity = ProtocolCodec::new(Service::Consolidated, 4).unwrap();
    for payload in [
        br#"{"service":"cons","messageType":"A","data":["date","spy","0.1",1,1.0,1.0,1.0,1]}"#
            .as_slice(),
        br#"{"service":"cons","messageType":"A","data":["date","spy",0.1,1.5,1.0,1.0,1.0,1]}"#
            .as_slice(),
        br#"{"service":"cons","messageType":"A","data":["date","spy",0.1,1,1.0,1.0,1.0,null]}"#
            .as_slice(),
    ] {
        assert_protocol_error(&liquidity, payload);
    }
}

#[test]
fn rejects_non_finite_market_numbers_instead_of_converting_them_to_null() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();
    assert_protocol_error(
        &codec,
        br#"{"service":"iex","messageType":"A","data":["date","spy",1e400]}"#,
    );
}

#[test]
fn rejects_malformed_information_and_heartbeat_fields() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();

    for payload in [
        br#"{"data":{},"response":{"message":"Success","code":200},"messageType":"I"}"#.as_slice(),
        br#"{"data":{"thresholdLevel":"6"},"response":{"message":"Success","code":200},"messageType":"I"}"#.as_slice(),
        br#"{"data":{"tickers":["spy"]},"response":{"message":"Success","code":200},"messageType":"I"}"#.as_slice(),
        br#"{"data":{"thresholdLevel":"6","tickers":"spy"},"response":{"message":"Success","code":200},"messageType":"I"}"#.as_slice(),
        br#"{"data":{"subscriptionId":-1},"response":{"message":"Success","code":200},"messageType":"I"}"#.as_slice(),
        br#"{"data":{"subscriptionId":1.5},"response":{"message":"Success","code":200},"messageType":"I"}"#.as_slice(),
        br#"{"data":{"subscriptionId":61},"response":{"message":"Success","code":"200"},"messageType":"I"}"#.as_slice(),
        br#"{"data":{"subscriptionId":61},"response":{"message":200,"code":200},"messageType":"I"}"#.as_slice(),
        br#"{"messageType":"H"}"#.as_slice(),
        br#"{"response":[],"messageType":"H"}"#.as_slice(),
    ] {
        assert_protocol_error(&codec, payload);
    }
}

#[test]
fn protocol_errors_never_echo_authorization_or_tokens() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();
    let error = codec
        .decode(
            br#"{"authorization":"error-secret","token":"error-secret","service":"wrong","messageType":"A","data":[]}"#,
            received_at(),
        )
        .unwrap_err();

    for rendered in [
        error.to_string(),
        format!("{error:?}"),
        error.payload().message,
    ] {
        assert!(!rendered.contains("error-secret"));
        assert!(!rendered.to_ascii_lowercase().contains("authorization"));
    }
}

#[test]
fn rejects_vendor_messages_above_the_shared_response_bound() {
    let codec = ProtocolCodec::new(Service::Iex, 6).unwrap();
    let oversized = format!(
        r#"{{"messageType":"E","data":"{}"}}"#,
        "x".repeat(8 * 1024 * 1024)
    );

    assert_protocol_error(&codec, oversized.as_bytes());
}
