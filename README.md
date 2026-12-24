# Tiingo MCP server for stock market data

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![CI](https://github.com/major7apps/tiingo-mcp/actions/workflows/ci.yml/badge.svg)](https://github.com/major7apps/tiingo-mcp/actions/workflows/ci.yml)

[![Tiingo MCP server quality and maintenance score on Glama](https://glama.ai/mcp/servers/major7apps/tiingo-mcp/badges/card.svg)](https://glama.ai/mcp/servers/major7apps/tiingo-mcp)

`tiingo-mcp` is a Rust [Model Context Protocol](https://modelcontextprotocol.io) (MCP) server for stock market data from [Tiingo](https://www.tiingo.com). Use it with Claude Code, Claude Desktop, or another MCP client to request stock prices, forex rates, crypto prices, fund data, financial news, and company fundamentals.

The server exposes 43 tools, and it also provides three fixed resources, one resource template, and twelve prompts. The tools cover these areas:

- End of day (EOD) stock prices, intraday IEX prices, and consolidated and overnight (BOATS) equity prices
- Forex, crypto, Crypto Yield, and mutual fund and ETF fees
- Search, news, fundamentals, and corporate actions such as dividends and splits
- Live prices for stocks, crypto and forex through short subscriptions with fixed limits

Prebuilt binaries are available for macOS, Linux, and Windows, so you can install the server without Rust. You need a Tiingo API key, and access to each dataset depends on the features enabled for your key.

## Install Tiingo MCP

The release installers, MCPB bundles, and the crates.io and PyPI packages all install the same server with the 43 tools documented below. Choose one installation method, then [configure your MCP client](#configure-your-mcp-client). The desktop bundle includes the client configuration.

| System or use | Installation method |
|---|---|
| macOS | [Homebrew](#homebrew-on-macos), or the [install script](#install-script) |
| Linux | [Install script](#install-script) |
| Windows | [Windows installer](#windows-installer), or the [PowerShell script](#install-script) |
| Claude Desktop | [Desktop bundle](#claude-desktop-bundle-mcpb) |
| Any system with [uv](https://docs.astral.sh/uv/) | [uvx](#run-with-uvx) |
| Rust developers | [Cargo](#install-from-cratesio-with-cargo) |
| Custom installation | [Download and install a binary](#prebuilt-binary) |

### Homebrew on macOS

Install with:

```bash
brew tap major7apps/tiingo-mcp https://github.com/major7apps/tiingo-mcp
brew install major7apps/tiingo-mcp/tiingo-mcp
tiingo-mcp --version
```

The first command adds this repository to Homebrew. You only need to run it once. Homebrew downloads the binary for your Mac.

To update, run `brew update` followed by `brew upgrade major7apps/tiingo-mcp/tiingo-mcp`. To remove the server, run `brew uninstall major7apps/tiingo-mcp/tiingo-mcp`.

The formula is maintained in this repository. It is not yet available from Homebrew's central `homebrew/core` repository. The [source formula and submission guide](packaging/homebrew-core/README.md) describe the path to an official formula.

### Run with uvx

If you use [uv](https://docs.astral.sh/uv/), you can run the server without installing it first:

```bash
uvx tiingo-mcp --version
```

The [PyPI package](https://pypi.org/project/tiingo-mcp/) contains the same prebuilt binary as the GitHub release, and it needs no Rust or Python code. In your client's configuration, set `command` to `uvx` and `args` to `["tiingo-mcp"]`. To update, run `uvx tiingo-mcp@latest --version`.

### Windows installer

Download `tiingo-mcp-x86_64-pc-windows-msvc.msi` from the [latest GitHub release](https://github.com/major7apps/tiingo-mcp/releases/latest). Open the installer and follow the installation steps. The installer adds the binary directory to `PATH` by default.

Open a new terminal after installation and run:

```powershell
tiingo-mcp --version
```

Install a newer MSI to update the server. You can remove it through Windows Settings under Installed apps.

### Install script

The install script detects your platform and downloads the matching prebuilt binary from the latest GitHub release. It installs into Cargo's binary directory, which is `~/.cargo/bin` unless you set `CARGO_HOME`. You don't need Rust installed to use it.

On macOS or Linux, run:

```bash
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/major7apps/tiingo-mcp/releases/latest/download/tiingo-mcp-installer.sh | sh
```

On Windows, run this in PowerShell:

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://github.com/major7apps/tiingo-mcp/releases/latest/download/tiingo-mcp-installer.ps1 | iex"
```

Follow the installer's instructions to update your `PATH`, or open a new terminal. Run `tiingo-mcp --version` to check the installation, then [configure your MCP client](#configure-your-mcp-client). To update a script installation, run the same install command again.

### Prebuilt binary

You can download a prebuilt binary yourself if you'd rather not pipe a script into your shell. Each [GitHub release](https://github.com/major7apps/tiingo-mcp/releases/latest) has one archive per platform, and each archive holds the `tiingo-mcp` binary with the README, changelog, and license.

| Platform | Archive |
|---|---|
| macOS on Apple silicon | `tiingo-mcp-aarch64-apple-darwin.tar.xz` |
| macOS on Intel | `tiingo-mcp-x86_64-apple-darwin.tar.xz` |
| Linux on x86_64 | `tiingo-mcp-x86_64-unknown-linux-musl.tar.xz` |
| Linux on ARM64 | `tiingo-mcp-aarch64-unknown-linux-musl.tar.xz` |
| Windows on x86_64 | `tiingo-mcp-x86_64-pc-windows-msvc.zip` |

The Linux binaries use static linking with musl.

On macOS or Linux, set `TARGET` to the name from the table and run these commands. They download the archive and its checksum, check the archive against the checksum, and copy the binary to `~/.local/bin`.

```bash
TARGET=aarch64-apple-darwin
BASE=https://github.com/major7apps/tiingo-mcp/releases/latest/download

curl -LO "$BASE/tiingo-mcp-$TARGET.tar.xz"
curl -LO "$BASE/tiingo-mcp-$TARGET.tar.xz.sha256"
shasum -a 256 -c "tiingo-mcp-$TARGET.tar.xz.sha256"

tar -xJf "tiingo-mcp-$TARGET.tar.xz"
mkdir -p ~/.local/bin
install -m 755 "tiingo-mcp-$TARGET/tiingo-mcp" ~/.local/bin/
~/.local/bin/tiingo-mcp --version
```

You can use `sha256sum -c` in place of `shasum -a 256 -c` on Linux. If `~/.local/bin` isn't on your `PATH`, add it, or copy the binary to another directory that is. If you download the archive with a web browser on macOS, macOS may block the binary the first time it runs. You can clear the block with `xattr -d com.apple.quarantine ~/.local/bin/tiingo-mcp`.

On Windows, download `tiingo-mcp-x86_64-pc-windows-msvc.zip` and extract `tiingo-mcp.exe` to a folder such as `%LOCALAPPDATA%\Programs\tiingo-mcp`. Then add that folder to your user `PATH`, or put the full path to `tiingo-mcp.exe` in your MCP client's configuration. To check the download, compare the output of `Get-FileHash tiingo-mcp-x86_64-pc-windows-msvc.zip` with the value in the matching `.sha256` file.

The release workflow also publishes GitHub build attestations. If you have the GitHub CLI, you can confirm that an archive was built by this repository's release workflow:

```bash
gh attestation verify "tiingo-mcp-$TARGET.tar.xz" -R major7apps/tiingo-mcp
```

### Claude Desktop bundle (MCPB)

An MCPB bundle is a single file that a desktop MCP host, such as Claude Desktop, can install as an extension. Each release has one bundle per platform, named `tiingo-mcp-<target>.mcpb`, where `<target>` is one of the platform names in the table above. Download the bundle for your system, open it with your host's extension installer, and enter your Tiingo API key when the host asks for it. The bundle includes the binary and its MCP configuration, so you don't need to install the binary or set a path separately.

### Install from crates.io with Cargo

If you have Rust 1.88 or newer, you can build and install the latest release from crates.io:

```bash
cargo install tiingo-mcp --locked
```

To install the current development version from a local checkout, run:

```bash
cargo install --path . --locked
```

## Configure your MCP client

You need a Tiingo API key, which you can create at [api.tiingo.com](https://api.tiingo.com). The data you can access depends on the features enabled for your key, as described in [Access and quota](#access-and-quota).

Homebrew, MSI, Cargo, and the install scripts install the server executable. You choose which MCP clients can use it and supply the API key in each client's settings. If you installed a desktop bundle, use the host's extension settings instead.

Add the server to your MCP client's configuration:

```json
{
  "mcpServers": {
    "tiingo": {
      "command": "tiingo-mcp",
      "args": [],
      "env": { "TIINGO_API_KEY": "your-api-key-here" }
    }
  }
}
```

If `tiingo-mcp` isn't on the `PATH` that your client sees, set `command` to the full path of the binary.

You can also use a full path to keep separate installations for different clients. The server reads `TIINGO_API_KEY` and `RUST_LOG` from the environment supplied by the client.

In Claude Code, you can add the server with one command:

```bash
claude mcp add tiingo --env TIINGO_API_KEY=your-api-key-here -- tiingo-mcp
```

You can also start the server directly to check that it runs:

```bash
TIINGO_API_KEY=your-api-key-here tiingo-mcp
```

The server talks to its MCP client over stdio, which means the client starts it as a child process and exchanges messages through standard input and output. The subscription tools open WebSocket connections to Tiingo, but the server itself does not offer an MCP WebSocket or Streamable HTTP transport.

The server writes only MCP protocol messages to stdout, and it writes diagnostic logs to stderr. It exits when stdin closes. You can control the log level with the `RUST_LOG` environment variable, e.g., `RUST_LOG=debug`.

## Tools

The server keeps the 17 tools from releases before 2.1.0 compatible. Their names, required inputs, default behavior, and results are unchanged, except that very large results have only structured content. Optional filters and ordering controls extend those inputs; [API_SURFACE.md](API_SURFACE.md#approved-rest-controls) lists the precise compatibility changes.

### Stocks (EOD and security metadata)

| Tool | Description |
|---|---|
| `get_stock_metadata` | Name, exchange, description, and EOD date range for one ticker |
| `get_stock_prices` | Historical raw and adjusted EOD prices and volume, with dividends, splits, optional columns and sorting |
| `get_bulk_eod_prices` | The latest EOD prices for all tickers, in pages of 10,000 rows with optional columns, and a list of tickers whose history needs a refresh |
| `get_ticker_metadata` | Listing and security details supplied by Tiingo's data vendor |
| `get_supported_tickers` | The stocks, ETFs, and mutual funds that Tiingo covers, filtered by exchange, asset type, currency, or ticker prefix, in pages of up to 1,000 rows |

### IEX prices

| Tool | Description |
|---|---|
| `get_realtime_price` | Current IEX top of book price for one ticker, with optional after hours data |
| `get_intraday_prices` | Intraday IEX price history for one ticker, with columns, after hours and gap filling options |
| `get_iex_market_snapshot` | Current IEX snapshot for 1–100 selected tickers, or every ticker when the filter is omitted, with optional columns |

### Consolidated equity prices (24x5)

| Tool | Description |
|---|---|
| `get_equity_realtime_snapshot` | Current consolidated snapshot for one ticker, 1–100 selected tickers, or every ticker |
| `get_equity_intraday_prices` | Consolidated intraday history, with options for interval, after hours data, gap filling, and columns |

For consolidated OHLCV bars, call `get_equity_intraday_prices` with these arguments.

```json
{"ticker":"AAPL","start_date":"2026-08-03","end_date":"2026-08-04","resample_freq":"5min","columns":["open","high","low","close","volume"]}
```

### Overnight BOATS prices (beta add-on, 8pm to 3:59am ET)

| Tool | Description |
|---|---|
| `get_boats_snapshot` | Current BOATS snapshot for one ticker, 1–100 selected tickers, or every ticker |
| `get_boats_prices` | BOATS overnight history, with interval, gap filling and columns; after hours flag preserves the overnight window |

### Mutual fund and ETF data

| Tool | Description |
|---|---|
| `get_fund_metadata` | Fee metadata for a mutual fund or ETF |
| `get_fund_fee_metrics` | Current and historical fee metrics for a mutual fund or ETF |

### Search (early beta)

| Tool | Description |
|---|---|
| `search_tiingo_assets` | Search by ticker or name, with exact matches, delisted assets and a result limit of 1–100, or look up one ISIN |

### Connection check

| Tool | Description |
|---|---|
| `check_tiingo_connection` | Check that the server can reach Tiingo and that Tiingo accepts your API key |

### Crypto Yield

| Tool | Description |
|---|---|
| `get_crypto_yield_platforms` | List of crypto lending platforms, with optional filters |
| `get_crypto_yield_pools` | Metadata for lending pools, filtered by pool or platform |
| `get_crypto_yield_ticks` | Latest metric values for lending pools |
| `get_crypto_yield_metrics` | Historical Crypto Yield rate metrics for one lending pool |

### Forex (beta)

| Tool | Description |
|---|---|
| `get_forex_quote` | Current best bid and ask for one currency pair |
| `get_forex_quotes` | Current best bid and ask for 1 to 100 currency pairs |
| `get_forex_prices` | Historical forex prices |
| `get_forex_metadata` | The currency pairs and metals that Tiingo covers, with an optional ticker filter |

### Crypto

| Tool | Description |
|---|---|
| `get_crypto_quote` | Current prices for one or more crypto tickers, with exchange and interval filters and optional data for each exchange |
| `get_crypto_prices` | Historical crypto prices, with exchange and interval filters and optional data for each exchange |
| `get_crypto_top_of_book` | Best bid and ask across exchanges for 1 to 100 crypto tickers; Tiingo marks this endpoint as deprecated, and the best bid can be above the best ask |
| `get_crypto_metadata` | The crypto pairs that Tiingo covers, with base and quote currency |

### Financial news

| Tool | Description |
|---|---|
| `get_news` | Search financial news articles by ticker, source, or date |
| `get_news_bulk_files` | List the files in Tiingo's bulk news archive, without the download links, which contain your API key |

### Company fundamentals

| Tool | Description |
|---|---|
| `get_fundamentals_definitions` | Definitions of Tiingo's fundamental metrics |
| `get_financial_statements` | Income statements, balance sheets and cash flow statements, with as-reported filings and date sorting |
| `get_daily_fundamentals` | Daily market and valuation metrics, with optional columns and sorting |
| `get_company_meta` | Company sector, industry, and location, with optional columns |

### Corporate actions

| Tool | Description |
|---|---|
| `get_distributions_by_ex_date` | Distributions across all tickers, optionally for one ex-date, including announced events |
| `get_dividends` | Dividend and distribution history for one ticker |
| `get_dividend_yield` | Dividend yield history for one ticker |
| `get_splits` | Split history for one ticker |
| `get_splits_by_ex_date` | Splits across all tickers, optionally for one ex-date, including announced and cancelled events |

### Live market data subscriptions

The subscription tools let a client read live prices for a limited time from five feeds: consolidated US stocks, IEX, crypto, forex, and BOATS. First, the client starts a subscription. Second, it polls for new events, and it can add or remove symbols while the subscription is active. Third, it stops the subscription.

Each subscription holds up to 2,048 events or 8 MiB. When a poll passes `after_sequence`, it confirms the events up to that number, and the server can then drop them to make room. If events that were not confirmed fill the queue, the subscription closes with the state `data_gap`, so the client never loses events without knowing. To keep reading after that, start a new subscription. A subscription also closes after 30 minutes, or after five minutes with no calls from the client. The start result reports the state at publication; check it before proceeding. A successful upstream acknowledgement does not prove that market events were delivered.

| Tool | Description |
|---|---|
| `start_market_data_subscription` | Start one subscription to the `consolidated`, `iex`, `crypto`, `forex`, or `boats` feed |
| `poll_market_data_subscription` | Read new events after a sequence number, with a limit on count and wait time; the result's `state` shows whether the subscription is still open |
| `update_market_data_subscription` | Add or remove symbols on an active subscription; if part of the update fails, the result lists the symbols that are active in `appliedSymbols` |
| `stop_market_data_subscription` | Close the subscription and release its resources, and it's safe to call more than once |

## REST request options

Optional controls are omitted from the Tiingo request unless you supply them, so existing defaults remain unchanged. Use `columns` to narrow EOD output and `sort` to order EOD or daily fundamental rows; prefix a field with `-` for descending order. Financial statements accept only `sort="date"` or `sort="-date"`. Set `as_reported=true` to request filings as released with publication dates; omitted or false requests return the latest revisions with fiscal-period dates.

Snapshot `tickers` accepts an array of 1–100 symbols. For consolidated equity and BOATS, choose either the existing single `ticker` or the new `tickers` array. Omitting both keeps the all-market behavior. Crypto `exchanges` accepts an array of exchange identifiers for current or historical prices. Search supports `exact_ticker_match`, `include_delisted`, and `limit` from 1 to 100.

Search also accepts `isin` instead of `query`, for example `US0378331005`. Give exactly one of the two, and don't combine `isin` with the other search options, because Tiingo doesn't document what they do together. Forex quotes and prices accept `legacy`. If you leave it out, Tiingo uses FX Interbank, its consolidated feed, and `legacy=true` selects the older feed. Crypto quotes and prices accept `include_raw_exchange_data=true`, which adds the data of each exchange. The IEX snapshot accepts `columns`. Set it when you ask for every ticker, because the full record of every ticker is too large for one result.

Intraday intervals accept positive whole-number minutes or hours, such as `45min` and `4hour`. IEX history uses those units only. Consolidated equity and BOATS use them too, and forex also accepts `1day`; Crypto and Crypto Yield also accept day multiples such as `2day`. EOD intervals remain `daily`, `weekly`, `monthly`, and `annually`.

IEX history accepts `after_hours` and `force_fill`; BOATS history also accepts `force_fill`. Tiingo’s BOATS `after_hours` flag does not extend its 8pm–3:59am ET history window. See [the full request contract](API_SURFACE.md#approved-rest-controls) for query names, validation and exclusions.

## Keeping a local EOD price cache

You can keep a local copy of EOD price history with two tools. First, load each ticker's full history once with `get_stock_prices`. Second, call `get_bulk_eod_prices` each day to get the latest prices for all tickers. It returns 10,000 rows at a time, so raise `offset` until it reaches `totalRows`, or set `columns` and a higher `limit` to get more rows in one call. `historyRefreshTickers` is complete on every page. The bulk result keeps raw and adjusted prices in separate fields, with `splitFactor` and `divCash` for each row.

A split or dividend changes a ticker's adjusted history. So if a row has `splitFactor` other than 1 or `divCash` greater than 0, reload that ticker's full history with `get_stock_prices`.

## Access and quota

Tiingo decides which data your key can reach, based on the features enabled for your account, and this project can't promise access based on a plan name. An HTTP 401 error means Tiingo rejected your API key. An HTTP 403 error means the key is valid, but your account doesn't include the data you asked for.

Equity and fundamentals guidance was refreshed on **2026-11-21**. The broader access guidance was reviewed against official documentation on **2026-12-24** (`sources_as_of`); it does not guarantee the features enabled for a particular account.

Some data has extra rules:

- IEX subscriptions use data level 6 by default, which gives reference prices. You can request levels 0 or 5 only if you confirm that you have a direct market data agreement with IEX.
- Use 24x5 Consolidated for derived US equity reference prices and liquidity estimates from Sunday 8pm through Friday 8pm ET on all self-serve plans. Overnight bars begin in July 2026. Use level 6 for reference prices or level 4 for liquidity estimates.
- Use BOATS for venue-native overnight data from 8pm to 3:59am ET with the separate BOATS entitlement. BOATS subscriptions need the BOATS Real-time add-on. At 8pm ET prevClose switches to the current trading day's adjusted official close. Until available, prevClose uses the last trade before 8pm and prevDate is null.
- Fund fee data needs enterprise or institutional access. Fundamentals, corporate actions, and Crypto Yield depend on your account's features, and Search is in early beta. The ticker metadata from `get_ticker_metadata` comes from a data vendor and may be missing, so a 404 error from it doesn't mean you should try a different endpoint.

Every REST call uses API quota and bandwidth, and every live subscription uses bandwidth. The one exception is `get_supported_tickers`, which downloads a public file of about 0.8 MB from another Tiingo host. It needs no API key and never sends yours. To reduce use, request only the tickers and dates you need. The bulk and all ticker tools return large responses, so call them only when you need all of that data.

## Resources

The server includes reference documents that clients can read without calling the Tiingo API.

| Resource | Description |
|----------|-------------|
| `tiingo://capabilities` | The datasets that the server covers, what each one needs from a Tiingo plan, and what each error means |
| `tiingo://fundamentals/definitions` | Names and meanings of common fundamental metrics |
| `tiingo://guide/date-formats` | Date format, bar intervals, history limits, and sort options |
| `tiingo://guide/{asset_class}` | A guide for one dataset: which tool to use, symbol formats, workflows, and common mistakes |

The guides are `corporate-actions`, `crypto`, `crypto-yield`, `forex`, `fundamentals`, `funds`, `market-data`, `news`, `search`, and `stocks`.

## Prompts

Each prompt gives the model a list of steps with real dates, and it says what to do when your plan does not include a dataset or when a result is empty. Arguments in parentheses are optional.

| Prompt | Arguments | Description |
|--------|-----------|-------------|
| `analyze-stock` | `ticker`, (`include_news`) | Company details, current price, 30-day trend, valuation, and news for one stock |
| `compare-stocks` | `ticker1`, `ticker2`, (`period`) | Price change, valuation, and dividend yield of two stocks, without picking a winner |
| `crypto-market-overview` | (`tickers`) | Current prices, 24-hour changes, and 7-day trends for crypto pairs |
| `earnings-report-analysis` | `ticker`, `earnings_date` | Reported figures, price reaction, and news around one earnings report |
| `forex-pair-analysis` | `pair`, (`period`) | Current rate, trend, and volatility of a currency pair or metal |
| `watchlist-snapshot` | `tickers` | Current price and daily change for a list of US stocks and ETFs |
| `monitor-live-prices` | `symbols`, (`service`) | Live prices from a subscription that the model starts, polls, updates, and stops |
| `dividend-income-review` | `tickers`, (`period`) | Dividends that were paid over a period, with the latest yield |
| `news-briefing` | (`tickers`), (`period`) | Recent news for chosen tickers or for the whole market, with sources |
| `compare-fund-fees` | `tickers` | Expense ratios, sales charges, and share classes of mutual funds and ETFs |
| `crypto-yield-comparison` | (`asset`), (`platforms`) | Supply and borrow rates for one token across lending pools |
| `find-symbol` | `query`, (`asset_type`) | The right symbol and dataset for a name, a partial ticker, or an ISIN |

Write a `period` as a number and a unit, such as `3 months`. Clients that support argument completion can suggest guide names and common argument values.

## Results and errors

Each successful tool call returns the result twice, once as JSON text for older clients and once as MCP structured content. Many clients close the connection when one message passes 10 MiB. So a result that would pass 9 MiB with both copies has only the structured content, and a result that is too large by itself returns the error `response_too_large` with advice on how to ask for less. When a call fails in a way the client can handle, the server returns an MCP tool error with a short JSON message, and it removes the API key and any sensitive details from that message.

When a subscription fails, `poll_market_data_subscription` returns the state `failed` and reports one of four reasons in `terminalError`, which are `authentication`, `entitlement`, `transport`, or `protocol`. The server doesn't pass along Tiingo's original error text. A subscription that closes for another reason, such as `data_gap`, `expired`, or `stopped`, reports that state and has no `terminalError`.

The server retries a request only when the failure is temporary and a retry is safe, and it rejects REST responses larger than 16 MiB and WebSocket messages larger than 8 MiB. Malformed WebSocket frames and invalid UTF-8 terminate the subscription as a protocol failure; abrupt transport loss can reconnect. Error-body reading stops once its bounded diagnostic prefix is full. It never includes the API key or the authorization header in errors that the client can see.

## Development

To build and check the project, clone the repository and run the same checks that CI runs:

```bash
git clone https://github.com/major7apps/tiingo-mcp.git
cd tiingo-mcp

cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --locked
cargo llvm-cov --all-targets --all-features --locked --fail-under-lines 93 --summary-only
cargo build --release --locked
cargo deny check all
```

The normal test suite runs against local mock servers, so it doesn't need a Tiingo key. The live tests are marked as ignored, because they call the real Tiingo API and use quota or bandwidth. Run them only with explicit approval and a `TIINGO_API_KEY`. Record data delivery, acknowledgement without data, entitlement denial, skipped operations and terminal failure separately. A passing entitlement-aware test does not mean every represented tool returned data. The [live inventory](API_SURFACE.md#checked-in-ignored-live-smokes) includes actual stdio cases for bounded REST and subscription updates; their presence does not establish live success.

For more detail on how the project is built and tested, see [ARCHITECTURE.md](ARCHITECTURE.md), [API_SURFACE.md](API_SURFACE.md), and [QUALITY.md](QUALITY.md).

## License

[MIT](LICENSE)

## Links

- [Tiingo API documentation](https://www.tiingo.com/documentation/general/overview)
- [Model Context Protocol](https://modelcontextprotocol.io)
- [RMCP, the Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk)
- [Tiingo MCP on Glama](https://glama.ai/mcp/servers/major7apps/tiingo-mcp), where you can see the tools and their quality score
- [Source repository](https://github.com/major7apps/tiingo-mcp)
