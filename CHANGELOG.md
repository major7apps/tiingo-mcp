# Changelog

## 2.4.0 (2026-12-24)

### Added

- Five tools, for 43 in total: `get_supported_tickers`, `check_tiingo_connection`, `get_forex_metadata`, `get_crypto_top_of_book` and `get_news_bulk_files`.
- Live subscriptions for crypto, forex and BOATS, next to IEX and consolidated stocks.
- `isin` in `search_tiingo_assets`, `legacy` in the three forex price tools, `include_raw_exchange_data` in `get_crypto_quote` and `get_crypto_prices`, and `columns` in `get_iex_market_snapshot`.
- `columns`, `limit` and `offset` in `get_bulk_eod_prices`.
- Seven prompts: `watchlist-snapshot`, `monitor-live-prices`, `dividend-income-review`, `news-briefing`, `compare-fund-fees`, `crypto-yield-comparison` and `find-symbol`.
- Server instructions that tell a model which tool to choose, suggestions for guide names and prompt arguments, and titles for tools, prompts and resources.
- Cache hints and the server's name in results for clients that use MCP 2026-07-28.

### Changed

- Every tool has a new description that says what it returns, when to use it, which similar tool to use instead and what its limits are. Every input has a description too.
- `get_bulk_eod_prices` returns 10,000 rows at a time and the total number of rows. Before, it returned all rows at once, which some clients could not receive.
- `after_sequence` in `poll_market_data_subscription` confirms the events that a client has read, so the server can drop them. A client that keeps polling can follow a fast feed for the full 30 minutes. A cursor that points to dropped events returns an error with the oldest sequence that is still available.
- The five older prompts use exact date ranges and the consolidated feed for current stock prices. They check `period` and `earnings_date`, and they compare stocks without a recommendation.
- An unknown guide name returns a resource error that lists the guides.
- The server announces only the features that it has. It no longer announces logging, a UI extension or list changes.
- The Rust library API of this crate changed. It exists for the server and its tests, and it can change in any release.
- The size limit for responses from Tiingo is 16 MiB. It was 8 MiB, which was too small for the IEX snapshot of every ticker.

### Fixed

- `update_market_data_subscription` works again. Tiingo closed the connection after every update.
- A result that is too large no longer breaks the connection to clients with a message limit of 10 MiB. Large results have only the structured content, and larger ones return the error `response_too_large`.
- Clients that check results against the output schema, such as TypeScript SDK 1.x, now receive the error message of a failed call. Before, they showed a schema error.
- Errors about a wrong input name the input and the expected format.
- Stopping a subscription during an update no longer drops the events that arrived before the stop.
- Wrong facts in the guides, including the news limit, crypto metadata and the codes of fundamental metrics.

### Security

- `get_news_bulk_files` leaves out Tiingo's download links, because they contain the API key. `get_supported_tickers` downloads a public file and never sends the key.

### Dependencies

- Updated rmcp to 3.17.0 and all other crates to their latest versions that support Rust 1.88. Added zip 9.7.3.

## 2.3.5 (2026-12-22)

### Changed

- `tools/call` requests with an explicit `"arguments": null` now return a `-32602` error. Omitting `arguments` works as before.
- `tools/list` requests with a cursor now return a `-32602` error instead of the full list. The server never issues cursors.

### Dependencies

- Updated rmcp to 3.16.0, tokio to 1.54.2, anyhow to 1.0.105, rand to 0.10.5 and chrono to 0.4.46.

## 2.3.4 (2026-12-12)

### Security

- Updated url to 2.5.9 to fix RUSTSEC-2026-0592.
- Updated serde_json to 1.0.157 to fix RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659.

### Dependencies

- Updated rmcp to 3.12.0, bytes to 1.12.2, rand to 0.10.4 and clap to 4.6.10.
- Replaced yanked releases of serde, serde_core, serde_derive and pin-project-lite.

## 2.3.3 (2026-11-21)

- Updated guidance for 24x5 consolidated equities, BOATS, previous-close rollover, explicit bar volume, and permanent identifiers for fundamentals.

## 2.3.2 (2026-11-21)

### Dependencies

- Updated rmcp from 3.8.0 to 3.10.0.

## 2.3.1 (2026-11-06)

### Dependencies

- Updated tokio from 1.53.2 to 1.54.1 to fix RUSTSEC-2026-0386.
- Updated rustls-webpki from 0.103.15 to 0.103.16 to fix RUSTSEC-2026-0382.
- Updated rmcp from 3.5.1 to 3.8.0, schemars from 1.2.2 to 1.2.3, and serde_json from 1.0.151 to 1.0.154.

### Distribution

- Built aarch64 macOS artifacts on the `macos-15` runner because GitHub no longer starts `macos-14` runners.

## 2.3.0 (2026-10-17)

### REST request controls

- Added optional EOD columns/sorting, as-reported financial statements/date sorting, daily-fundamental sorting, and exact/delisted/limited asset search.
- Added IEX history after-hours and gap filling, BOATS gap filling, bounded ticker filters for IEX/consolidated/BOATS snapshots, and crypto exchange/current-quote interval filters.
- Accepted validated positive minute/hour interval multiples and crypto/Crypto Yield day multiples while preserving existing intervals, required inputs, omitted defaults, results and the 38-tool surface.

### Reliability

- Classified malformed WebSocket wire frames and invalid UTF-8 as terminal protocol failures during active and acknowledgement receives, preserving recovery after abrupt transport loss.
- Returned the actual startup state when a worker terminates before publication, retaining its handle if terminal-session pruning removes the registry entry.
- Described optional REST controls, bounds, mutually exclusive filters, and custom interval syntax in MCP tool discovery and field metadata.
- Used Tiingo's explicit comma-separated path for filtered IEX snapshots while preserving the omitted all-market route.
- Stopped reading full error-body diagnostic prefixes promptly and redacted credentials crossing the truncation boundary.

### Dependencies

- Updated rustls from 0.23.45 to 0.23.46 to fix RUSTSEC-2026-0346, RUSTSEC-2026-0347, RUSTSEC-2026-0348, and RUSTSEC-2026-0349.
- Updated rmcp from 3.5.0 to 3.5.1 and tokio from 1.53.1 to 1.53.2.

### Verification and documentation

- Added deterministic regressions and ignored actual-stdio REST/subscription-update cases with declared finite budgets; terminal failures, empty acknowledged streams, entitlement and skipped operations are reported separately.
- Refreshed official request-control and exclusion guidance as of 2026-10-04, including Small Exchange REST availability, deferred upstream WebSocket families and ambiguous vendor controls. These changes do not assert new live access or independent price accuracy.

## 2.2.0 (2026-10-04)

### Distribution

- Added Homebrew formula generation and a Windows MSI installer to the release build. The Homebrew formula is published in this repository using the release workflow's GitHub token.
- Added checks that install release artifacts and verify the installed server's version and MCP tool discovery.
- Kept Cargo, install scripts, direct binary downloads, desktop bundles, and manual MCP configuration available.

### Documentation

- Added installation instructions by platform and clearer steps for configuring MCP clients.
- Updated the README and package descriptions to explain the Tiingo MCP server's stock market and financial data tools in plain language.

## 2.1.1 (2026-09-30)

### Dependencies

- Updated rustls from 0.23.43 to 0.23.45 to fix RUSTSEC-2026-0285, and replaced the yanked chacha20 0.10.1 with 0.10.2.
- Updated rmcp from 3.1.4 to 3.5.0, and replaced the deprecated `ServerInfo` and `ClientInfo` aliases with `ServerConfig` and `ClientConfig`.
- Updated clap, rand, reqwest, and thiserror, and updated all other dependencies to their latest versions that support Rust 1.88.

### Documentation

- Rewrote the README in plain language, and added steps to download, verify, and install the prebuilt release binaries. The install commands now download the latest release instead of a fixed version.

## 2.1.0 (2026-08-26)

### API surface

- Added 17 REST tools for bulk EOD refresh, lifecycle metadata, all-market IEX and batch forex quotes, consolidated equity and BOATS, funds, Search, Crypto Yield, and cross-ticker corporate actions while preserving the original 17 tool names, required inputs, omission behavior, and results; four optional `columns` fields are the only approved legacy descriptor additions.
- Added four finite MCP lifecycle tools for bounded upstream IEX and consolidated-equity WebSocket subscriptions; MCP transport remains stdio.
- Documented source-dated entitlement boundaries for IEX agreement levels, consolidated and BOATS sessions, fund fees, fundamentals, corporate actions, Search, Crypto Yield, and vendor-supplied lifecycle metadata.

### Data integrity and safety

- Preserved raw and adjusted EOD OHLCV plus `divCash` and `splitFactor` in typed bulk output, with explicit history-refresh tickers for dividends and non-unit splits.
- Added bounded WebSocket queues, cursor polling, explicit data-gap failures, finite reconnect/liveness/expiry behavior, duplicate and out-of-order flags, partial-update inventory reconciliation, and cancellation-safe worker shutdown.
- Added socket-level 8-MiB frame/message limits, linear exact-size poll admission, sanitized terminal error classifications, structural upstream-ID redaction, and dependency-trace credential isolation.

### Documentation and testing

- Added focused architecture, API-surface, and quality references with mechanical root-link, embedded-resource, public-count, and discovered-tool documentation checks.
- Expanded deterministic REST, RMCP, WebSocket protocol/lifecycle, cancellation, EOF, credential-redaction, consistency, and latency coverage while keeping quota-consuming live checks ignored by default.

## 2.0.2 (2026-08-25)

### Dependencies

- Updated `actions/checkout` and `actions/upload-artifact` to their current major versions.
- Updated `rand` from 0.9 to 0.10 and removed the superseded transitive dependency versions.

### Testing

- Raised overall line coverage from 84.79% to 93.25% and added a 93% stable-CI floor.
- Added end-to-end route, query, text, and structured-response checks for all 17 MCP tools, bringing the MCP tool layer to 100% line coverage.
- Added deterministic MCP consistency and latency checks plus an ignored, one-request live EOD accuracy check.
- Enforced Cargo offline mode for the MSRV and stable test suites after dependency installation.

## 2.0.1 (2026-08-25)

### Maintenance

- Added weekly Dependabot version updates for Cargo and GitHub Actions.
- Made `AGENTS.md` the harness-neutral repository guide while retaining `CLAUDE.md` as a symlink.

## 2.0.0 (2026-08-24)

### Breaking changes

- Replaced the server implementation with a native Rust binary built on RMCP.
- Changed installation and launch to the direct `tiingo-mcp` command; the legacy Python-package and `uvx` contract has been deliberately removed.
- Kept stdio as the MCP transport for 2.0. Streamable HTTP and WebSocket work remains a separate expansion.

### Distribution

- Added cargo-dist shell and PowerShell installers plus native artifacts for Apple Silicon and Intel macOS, ARM64 and x86-64 Linux, and x86-64 Windows.
- Added target-specific MCPB desktop bundles with path-free binary configuration and secure API-key prompting.
- Added Rust 1.88, stable-toolchain, dependency-policy, native-build, version, and MCPB validation gates.

### Protocol and correctness

- Preserved the 17 tools, three fixed resources, one guide template, five prompts, and compatible input schemas.
- Added structured MCP tool results while retaining the JSON text content expected by older clients.
- Corrected recoverable failures to use MCP tool-error semantics and sanitized error content.
- Bounded transient retries to three total attempts, enforced same-origin requests and an 8 MiB response limit, and redacted credentials from all errors.
- Updated crypto quotes to Tiingo's current prices route.
- Corrected stale resource facts and replaced timeless plan guarantees with source-dated capability guidance.
- Corrected stock, earnings, and forex prompts so they request supported metadata and do not infer unsupported conclusions.

## 1.1.0 (2026-04-13)

### Resources (4)

Static reference data exposed as MCP resources — no API calls consumed.

- `tiingo://capabilities` — server capabilities, asset classes, rate limits, plan restrictions
- `tiingo://fundamentals/definitions` — curated reference of 20 fundamental metrics
- `tiingo://guide/date-formats` — date formats, resample frequencies, sort options
- `tiingo://guide/{asset_class}` — per-asset-class usage guide (stocks, forex, crypto, news, fundamentals, corporate-actions)

### Prompts (5)

Reusable analysis workflow templates that guide LLMs through multi-step financial analysis.

- `analyze-stock` — comprehensive single-stock analysis (metadata, prices, fundamentals, news)
- `compare-stocks` — side-by-side comparison of two tickers
- `crypto-market-overview` — crypto market snapshot with 7-day trends
- `earnings-report-analysis` — earnings report analysis with price reaction and news sentiment
- `forex-pair-analysis` — currency pair trend and volatility analysis

## 1.0.0 (2026-04-13)

Initial release.

### Tools (17)

- **EOD Stocks**: `get_stock_metadata`, `get_stock_prices`
- **IEX Real-Time**: `get_realtime_price`, `get_intraday_prices`
- **Forex**: `get_forex_quote`, `get_forex_prices`
- **Crypto**: `get_crypto_quote`, `get_crypto_prices`, `get_crypto_metadata`
- **News**: `get_news`
- **Fundamentals**: `get_fundamentals_definitions`, `get_financial_statements`, `get_daily_fundamentals`, `get_company_meta`
- **Corporate Actions**: `get_dividends`, `get_dividend_yield`, `get_splits`

### Features

- Full async implementation with httpx
- Automatic retries on transient errors
- Structured error handling (401, 403, 404, 429, 5xx)
- Publishable as a Python package and installable via `uvx tiingo-mcp`
- stdio and HTTP transport support
