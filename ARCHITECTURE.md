# Architecture

`tiingo-mcp` is a native Rust server built on the official [RMCP SDK](https://github.com/modelcontextprotocol/rust-sdk). This server exposes MCP over stdio only. Tiingo REST and WebSocket connections are upstream data transports; they do not add an MCP WebSocket or Streamable HTTP transport.

## Dependency map

```text
src/main.rs
  -> src/lib.rs (stdio lifecycle)
     -> src/mcp/ (RMCP tools, resources, prompts)
        -> src/client/ (bounded Tiingo REST boundary)
           -> family clients (EOD, IEX, equity, BOATS, funds, ...)
        -> src/websocket/registry.rs (finite subscription ownership)
           -> registry/worker.rs (socket lifecycle and queue)
              -> websocket/protocol.rs (Tiingo frames and messages)

src/config.rs -> REST client and WebSocket registry
src/error.rs  -> REST, WebSocket, and MCP error mapping
```

Dependencies point from the protocol boundary toward focused client/runtime modules. Family clients validate inputs and map typed arguments to exact Tiingo paths and query names; they do not own authentication, retries, or response limits. The WebSocket registry owns workers; MCP tools never own sockets directly.

## Configuration and credentials

`Config::from_env` reads `TIINGO_API_KEY` once during server construction. `TiingoServer::from_env` gives the REST client and market-data registry the credential they need, then both retain it privately. REST authorization headers and upstream WebSocket subscribe frames are created only at their transport boundaries. Credentials and upstream subscription IDs are redacted from debug output, logs, retained events, MCP results, and sanitized errors.

Discovery, resources, and prompts do not require a credential. A Tiingo data call without one returns a configuration tool error.

## REST boundary

All REST families use `TiingoClient::get_bytes` through either `get_json` or `get_csv`. This one boundary:

- joins paths against the configured Tiingo origin and rejects cross-origin routes;
- adds the sensitive authorization header;
- permits no more than three total attempts for safe transient failures;
- caps `Retry-After` and exponential backoff at 30 seconds;
- streams and bounds the decoded response to 16 MiB before parsing, because the all-market IEX snapshot is about 11.2 MB; and
- maps 401 to authentication, 403 to entitlement, 404 to not-found, and retryable failures to sanitized MCP tool errors.

Optional REST controls are validated by family clients and forwarded only when supplied. Existing omission behavior is unchanged. Explicit ticker batches use the existing snapshot routes with a bounded query filter; date sorting, as-reported statements, exchange filters, search controls and validated interval multiples do not add tools. See [API_SURFACE.md](API_SURFACE.md#approved-rest-controls) for the exact input-schema extensions.

Two routes need extra care because Tiingo's response could mislead or expose a secret. The connection check reads the message, because `/api/test/` answers a wrong key with HTTP 200. The bulk news list keeps only its documented fields without `url`, because that link contains the API key.

`get_supported_tickers` is the only request to another host. It downloads one fixed public address on `apimedia.tiingo.com` with a separate HTTP client that refuses redirects, and it never sends the API key. The same 16 MiB limit applies to the download and to the unpacked CSV file.

Error responses retain only a bounded diagnostic prefix. Reading stops as soon as that prefix is full, including when the remainder stalls. API-key redaction precedes publication and does not expose a key cut by the prefix boundary.

Bulk EOD refresh is the intentional CSV consumer. It parses `/tiingo/daily/prices?format=csv` into typed JSON while preserving raw and adjusted OHLCV, `divCash`, and `splitFactor`. A non-unit split factor or positive cash dividend marks the ticker for a full historical reseed from `/tiingo/daily/{ticker}/prices`.

## Upstream WebSocket lifecycle

The four MCP lifecycle tools expose finite interactions with five Tiingo WebSockets: IEX, consolidated equity, crypto, forex and BOATS:

```text
start -> validate -> connect -> subscribe -> initial I acknowledgement -> active
active -> poll -> active
active -> update symbols -> I reply with the current tickers -> active
active -> stop / expiry / data_gap / terminal error -> cancel -> close -> join
active -> transport or 75-second liveness failure -> bounded reconnect -> active/error
```

`start` accepts 1 to 100 explicit symbols and at most eight process-local sessions. It generates a 32-character lowercase hexadecimal local ID and waits no more than five seconds for the initial `I` acknowledgement. `Service` in `websocket/protocol.rs` holds the endpoint, the valid threshold levels and the default level of each service:

| Service | Levels | Default | Symbols sent as |
| --- | --- | --- | --- |
| `iex` | 0, 5, 6 | 6 | uppercase tickers |
| `consolidated` | 4, 6 | 6 | uppercase tickers |
| `crypto` | 2, 5 | 5 | lowercase pairs |
| `forex` | 4, 5, 6 | 4 | lowercase pairs |
| `boats` | 3 | 3 | lowercase tickers |

Another level fails before any connection, with an error that lists the valid levels. IEX levels 0 and 5 require explicit direct-agreement confirmation. All services share one symbol rule: ASCII letters, digits and interior hyphens, up to 32 characters. A connector built with `with_endpoints` for tests connects only to the endpoints it was given, so a test cannot reach Tiingo by accident. Publication samples the actual state from the retained session handle after acknowledgement, even if terminal-session pruning has removed its registry entry; an already-terminal worker is not reported as active. An acknowledgement and a bounded poll with no events establish connection acceptance, not market-data delivery.

Subscribe and unsubscribe commands always carry `thresholdLevel` and `tickers`, and never a `subscriptionId`. Tiingo applies a command to the connection that sent it, and closes the connection if the command carries the ID. Two kinds of successful `I` reply exist. The reply to the first subscribe of a connection has a `subscriptionId`. The reply to a later command has `thresholdLevel` and the full current `tickers`, and only this kind confirms an update. The ID is kept for one reason: to redact it from events, errors and logs. An update waits up to five seconds for each reply, sends removals before additions, and holds back events that arrive during the wait until the reply is processed.

The concrete WebSocket client applies 8-MiB frame and reassembled-message limits before protocol parsing, including during initial and update acknowledgements. Capacity failures, malformed wire frames and invalid UTF-8 are terminal protocol failures and do not reconnect, whether received while active or awaiting initial, update or recovery acknowledgement. A reset without a closing handshake remains a recoverable transport failure.

Each session has a 2,048-event, 8-MiB queue. `after_sequence` in a poll confirms that the client has every event up to that number. When a new event would exceed either bound, the session first drops confirmed events, oldest first. If the event still does not fit, the session ends as `data_gap`. Events that were not confirmed are never dropped, and a cursor beyond the newest event confirms only events that have already arrived. A client that keeps polling can therefore follow a fast feed for the whole lifetime of the session. A poll with a cursor older than the dropped events fails with a validation error that names the oldest sequence still available. Polling uses a local arrival cursor and returns at most 256 events, 1 MiB, or five seconds of wait. Byte admission serializes the fixed envelope once and each candidate event once, while retaining exact JSON-size accounting. Reusing a cursor returns the same events. Cancelling a poll cancels only that request.

Events retain vendor time and local receive time. Arrival sequence is authoritative. Duplicate and decreasing vendor timestamps are preserved and flagged as `duplicate` and `outOfOrder` rather than discarded or reordered. Both flags use their own tracking state, so dropping confirmed events does not change them. Timestamps are compared per symbol, so crypto quotes from different exchanges can be flagged `outOfOrder`. Duplicate fingerprints use a recent-observation window bounded to 2,048 entries and 8 MiB, so the tracking state remains finite; a recurrence after its fingerprint has aged out is treated as a new observation.

Recoverable transport/liveness failures reconnect after exactly 250, 500, 1,000, 2,000, and 4,000 milliseconds. Each attempt creates a fresh connection and subscribes again with the current symbols. Authentication, entitlement and malformed-protocol failures do not reconnect. Terminal polls retain only the sanitized `authentication`, `entitlement`, `transport`, or `protocol` classification; upstream rejection text is discarded. Heartbeats and data refresh the 75-second liveness deadline.

A session expires after 30 minutes absolute lifetime or five minutes without a registry call. Updates may add or remove symbols; changing threshold requires stop/start. When a multi-leg update partially applies before a failure, the sanitized tool error includes `appliedSymbols` so the caller can resynchronize with the inventory used by reconnect; an empty applied inventory is terminal and never reconnects. Stop is idempotent and performs best-effort unsubscribe, socket close, cancellation, and join.

## Process ownership and I/O

The registry owns every worker `JoinHandle`. A failed or cancelled start cleans up its unpublished worker. Stop awaits cleanup, and `run_stdio_with` shuts down and joins the whole registry whenever initialization fails, the service is cancelled, or stdin closes.

A tool result stays below 9 MiB, because MCP clients built on the TypeScript SDK close the connection when one message passes 10 MiB. A result that would pass the limit with both copies of its data keeps only the structured content, and a larger one becomes a `response_too_large` error.

Stdout is reserved for MCP protocol bytes. Tracing and diagnostics go to stderr. The dependency `log` bridge is disabled so a dependency trace target cannot emit raw WebSocket frames around the application's redaction boundary. Closing stdin must terminate promptly without diagnostic or credential noise on stdout.

See [API_SURFACE.md](API_SURFACE.md) for routes and access classes and [QUALITY.md](QUALITY.md) for the tests that enforce these boundaries.
