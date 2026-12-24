# Quality gates

Release quality means the exact committed head passes deterministic local gates, the matching CI head passes both toolchains and all native targets, and no quota-consuming test is inferred from offline evidence.

## Local release gate

Run from the repository root:

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --locked
cargo llvm-cov --all-targets --all-features --locked --fail-under-lines 93 --summary-only
cargo build --release --locked
cargo deny check all
dist plan
```

`cargo run --quiet -- --version` is the local CLI smoke. The dependency and build commands stay locked. A logged network, protocol, or build error is a failure even if its command exits zero.

## CI contract

The Rust matrix runs 1.88.0 (the MSRV) and stable. Both run strict Clippy and release builds. MSRV runs the full locked offline suite; stable additionally runs formatting, the full locked offline suite under `cargo llvm-cov`, a 93% line-coverage floor, and `cargo deny check all`.

Native artifact jobs build and validate the binary and MCPB bundle on:

- `aarch64-apple-darwin`
- `x86_64-apple-darwin`
- `aarch64-unknown-linux-musl`
- `x86_64-unknown-linux-musl`
- `x86_64-pc-windows-msvc`

The native jobs also build cargo-dist release artifacts. They install the generated Homebrew formula on macOS, the shell installer on Linux, and the MSI on Windows. Each installation must match the freshly built binary and pass the stdio process tests, including version output, MCP initialization, and discovery of all 43 tools. Windows CI also uninstalls the MSI and checks that the executable was removed.

`TIINGO_MCP_TEST_BINARY` selects an installed executable for `tests/stdio_process.rs`. Without that variable, the tests use the binary built by Cargo. Installer tests use local artifacts and do not require a Tiingo key or a published release.

Release preparation also requires `dist plan`. A pull request is ready only when CodeRabbit has given an actual approval and every required check, including all five native/MCPB jobs, is green on that exact head.

See [packaging/README.md](packaging/README.md) for Homebrew publication setup and Windows installer checks. A successful formula build does not prove that the Homebrew tap is published. MSI upgrade behavior requires an older installed version and a newer installer; the normal CI installation check alone does not prove an upgrade.

## Contract and direct-test expectations

- `tests/client_http.rs` exercises authentication, retries, redaction, same-origin enforcement, decoded response bounds, JSON/CSV behavior, prompt return from a full stalled error prefix and secrets crossing its truncation boundary.
- `tests/client_market_routes.rs` and `tests/client_data_routes.rs` assert literal Tiingo paths and queries for every REST family.
- `tests/mcp_tools.rs` calls the real in-memory RMCP boundary and checks JSON text, structured data, validation, consistency, and deterministic latency. Discovery tests require control descriptions and bounds in both tool text and field metadata. The REST parity inputs and tools are described only in field metadata, and one test checks their wording rules. `tests/mcp_rest_controls.rs` asserts exact new query names, explicit false values, bounds and unchanged omitted defaults.
- `tests/websocket_protocol.rs` covers official message/frame shapes and malformed or unknown input.
- `tests/websocket_lifecycle.rs` covers validation, queue limits, cursor replay, data gaps, reconnects, liveness, expiry, redaction, cancellation, and worker cleanup with controlled clocks/sockets. Raw opcode/UTF-8 regressions cover active, initial, update and recovery receive paths while retaining abrupt-disconnect recovery. Registry regressions hold startup publication until the worker is terminal and require the returned state even after terminal-session pruning removes its entry.
- `tests/websocket_logging.rs` runs a child process against a concrete mock socket with dependency trace logging requested and proves credentials and upstream subscription IDs never reach stdout or stderr.
- `tests/mcp_protocol.rs` checks the wire output of the binary for protocol versions 2025-11-25 and 2026-07-28: capabilities, cache hints, server identity, error codes, argument errors, and completion.
- `tests/mcp_guidance.rs` checks that the server instructions, prompts, and guides name only real tools and arguments, and that a guide or the capabilities resource covers every tool.
- `tests/mcp_resources.rs`, `tests/mcp_prompts.rs`, and `tests/project_docs.rs` enforce reference validity and the public resource/document surface.
- `tests/stdio_process.rs` proves initialization, cancellation, EOF shutdown, and stdout purity in a child process. `tests/live_mcp.rs` adds deterministic classified-error checks and ignored actual-stdio REST/subscription-update cases.

`tests/contract/baseline/v1-mcp.json` is the immutable 17-tool parity oracle. `tests/mcp_contract.rs` applies only named correctness/additive deltas, verifies the exact optional REST controls and broader interval domains listed in [API_SURFACE.md](API_SURFACE.md#approved-rest-controls), preserves the original 17 names, required inputs, omission behavior and results, and separately requires 43 tools, three fixed resources, one resource template, and twelve prompts. The v1 guides and prompt texts are approved rewrites: the test stores a digest of each frozen text, and it checks that the new text keeps every v1 section and tool. The frozen baseline remains immutable.

Every new REST route/query, MCP tool call, WebSocket frame/parser branch, and lifecycle transition begins with a deterministic failing test. New client, MCP, and runtime code receives direct coverage; aggregate coverage alone is insufficient.

## Offline and live evidence

The normal suite is deterministic, local, and credential-free. Mock HTTP servers and controlled WebSocket connectors provide exact response, timing, failure, and entitlement fixtures.

Ignored live tests are read-only, require a nonempty `TIINGO_API_KEY`, and consume quota or bandwidth. Run them only with explicit authorization. Use fixed tickers, dates, small filters, and finite waits. Treat a documented 403 as entitlement evidence, not a product failure. Never use bulk or all-market operations as routine smoke tests, and never force reconnect/flood behavior against Tiingo.

`L` in [API_SURFACE.md](API_SURFACE.md) means bounded read-only live-testable, not that each operation has a dedicated ignored case. The declared case/tool inventory in `tests/support/live_cases.rs` is shared by executable cases and documentation checks, and [API_SURFACE.md](API_SURFACE.md#checked-in-ignored-live-smokes) records its names and budgets. Avoid a second hand-maintained expected-tool mapping.

The ignored `live_mcp_bounded_rest_end_to_end` case starts the actual stdio binary and calls 37 REST tools once each with ticker/date/code filters where supported, excluding bulk EOD and vendor metadata. Its budget is 37 logical calls, up to 111 HTTP attempts with the configured three-attempt policy, and a ten-second outer timeout per call. Four ignored cases named `live_mcp_<service>_subscription_update_end_to_end`, for `iex`, `consolidated`, `crypto` and `forex`, each run one start/update/poll/stop lifecycle at the default level of the service. Each makes two updates on the same connection, with a one-event/1000-ms poll after each update and ten seconds per call. BOATS has no live case, because it needs an add-on. Stop and process cleanup run after failures too. Inventory additions are not live evidence and require separate approval before execution.

Live reports distinguish returned data, a successful acknowledgement with no delivered events, HTTP 403 entitlement, skipped dependent operations and terminal failure. A terminal poll is never counted as success. Do not infer that a skipped downstream operation was denied, or that an acknowledged empty stream delivered data. Record actual logical calls separately from allowed retry budgets; exact wire attempt counts require instrumentation.

Fixture accuracy means literal fields survive the Tiingo-to-MCP boundary and documented invariants hold. A live response from Tiingo is consistency/shape evidence, not independent price accuracy. Any independent-price accuracy claim requires a separately sourced, contemporaneous comparison with the source and observation time recorded.

## Performance evidence

Warm deterministic paths before sampling. Report a latency distribution as `count`, `min`, `p50`, `p95`, and `max`, with the operation, fixture/live class, and timeout or threshold. State whether the first call was included; three samples give only a small observed distribution. Do not present a single timing as a distribution or compare differently scoped process trees/workloads.

## Credential and protocol safety

Tests must prove that API keys, authorization headers, upstream subscription IDs, and token-bearing error details never appear in debug output, dependency trace logs, retained events, MCP text, structured content, or stdout. Only MCP protocol bytes go to stdout; diagnostics go to stderr. Recoverable failures keep sanitized legacy JSON text and set MCP `isError: true`; terminal WebSocket state exposes only a sanitized classification.

## Documentation freshness

Changes to registered tools, routes, access language, lifecycle bounds, commands, CI, resources, templates, or prompts update the matching root references in the same change. `AGENTS.md` remains a map. `tests/project_docs.rs` resolves root links, preserves the `CLAUDE.md` symlink, parses embedded JSON, and requires each discovered tool exactly once in the README and [API_SURFACE.md](API_SURFACE.md) tool tables.

Entitlement and beta statements are source-dated. Review [API_SURFACE.md](API_SURFACE.md), capabilities, and guides against official Tiingo sources when behavior changes or before release; do not promise plan-tier access from an old observation.
