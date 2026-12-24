use chrono::{Days, Months, NaiveDate};
use rmcp::{
    ErrorData,
    model::{GetPromptRequestParams, GetPromptResult, Prompt, PromptArgument, PromptMessage, Role},
};
use serde_json::{Map, Value};

use super::compatibility_descriptor_meta;

type Arguments = Map<String, Value>;

struct Argument {
    name: &'static str,
    description: &'static str,
    required: bool,
    /// Values offered by argument completion. An empty list means any value is possible.
    suggestions: &'static [&'static str],
}

struct Definition {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    arguments: &'static [Argument],
    text: fn(&Arguments, NaiveDate) -> Result<String, ErrorData>,
}

const fn required(name: &'static str, description: &'static str) -> Argument {
    Argument {
        name,
        description,
        required: true,
        suggestions: &[],
    }
}

const fn optional(name: &'static str, description: &'static str) -> Argument {
    Argument {
        required: false,
        ..required(name, description)
    }
}

const fn with_suggestions(argument: Argument, suggestions: &'static [&'static str]) -> Argument {
    Argument {
        suggestions,
        ..argument
    }
}

const PERIODS: &[&str] = &[
    "1 week", "1 month", "3 months", "6 months", "1 year", "5 years",
];
const NEWS_PERIODS: &[&str] = &["1 day", "1 week", "2 weeks", "1 month", "3 months"];
const CRYPTO_PAIRS: &[&str] = &["btcusd", "ethusd", "solusd"];
const FOREX_PAIRS: &[&str] = &[
    "eurusd", "gbpusd", "usdjpy", "usdchf", "audusd", "usdcad", "nzdusd", "xauusd",
];
const ASSET_TYPES: &[&str] = &["stock", "fund", "crypto", "forex"];

const PROMPTS: [Definition; 12] = [
    Definition {
        name: "analyze-stock",
        title: "Analyze a stock",
        description: "Report on one stock: company details, current price, 30-day trend, valuation and news.",
        arguments: &[
            required(
                "ticker",
                "Stock ticker symbol, for example AAPL. Write share classes with a hyphen, as in BRK-A.",
            ),
            with_suggestions(
                optional(
                    "include_news",
                    "Set to false to leave out news, for example when your Tiingo plan has no news access. The default is true.",
                ),
                &["true", "false"],
            ),
        ],
        text: analyze_stock,
    },
    Definition {
        name: "compare-stocks",
        title: "Compare two stocks",
        description: "Compare two stocks on price change, valuation and dividend yield, without picking a winner.",
        arguments: &[
            required("ticker1", "First stock ticker symbol, for example AAPL."),
            required("ticker2", "Second stock ticker symbol, for example MSFT."),
            with_suggestions(
                optional(
                    "period",
                    "How far back to compare prices, as a number and a unit, for example 6 months. The default is 3 months.",
                ),
                PERIODS,
            ),
        ],
        text: compare_stocks,
    },
    Definition {
        name: "crypto-market-overview",
        title: "Crypto market overview",
        description: "Summarize current prices, 24-hour changes and 7-day trends for crypto pairs.",
        arguments: &[with_suggestions(
            optional(
                "tickers",
                "Comma-separated crypto pairs, up to 100, for example btcusd,ethusd. The default is btcusd,ethusd,solusd.",
            ),
            CRYPTO_PAIRS,
        )],
        text: crypto_market_overview,
    },
    Definition {
        name: "earnings-report-analysis",
        title: "Review an earnings report",
        description: "Review one earnings report: the reported figures, the price reaction and the news around it.",
        arguments: &[
            required("ticker", "Stock ticker symbol, for example NVDA."),
            required(
                "earnings_date",
                "Date the company reported its results, as YYYY-MM-DD, for example 2026-11-18.",
            ),
        ],
        text: earnings_report_analysis,
    },
    Definition {
        name: "forex-pair-analysis",
        title: "Analyze a currency pair",
        description: "Report the current rate, trend and volatility of one currency pair or metal.",
        arguments: &[
            with_suggestions(
                required(
                    "pair",
                    "Currency pair or metal, for example eurusd, usdjpy or xauusd. EUR/USD also works.",
                ),
                FOREX_PAIRS,
            ),
            with_suggestions(
                optional(
                    "period",
                    "How far back to look, as a number and a unit, for example 3 months. The default is 1 month.",
                ),
                PERIODS,
            ),
        ],
        text: forex_pair_analysis,
    },
    Definition {
        name: "watchlist-snapshot",
        title: "Watchlist snapshot",
        description: "Show the current price and daily change for a list of US stocks and ETFs in one table.",
        arguments: &[required(
            "tickers",
            "Comma-separated stock or ETF tickers, up to 100, for example AAPL,MSFT,SPY.",
        )],
        text: watchlist_snapshot,
    },
    Definition {
        name: "monitor-live-prices",
        title: "Monitor live prices",
        description: "Follow live prices with a subscription: start it, poll it, change its symbols and stop it.",
        arguments: &[
            required(
                "symbols",
                "Comma-separated symbols, up to 100, that match the service, for example AAPL,MSFT or btcusd,ethusd.",
            ),
            with_suggestions(
                optional(
                    "service",
                    "Live feed to use: consolidated, iex or boats for US stocks, crypto for crypto pairs, or forex for currency pairs. The default is consolidated.",
                ),
                &["consolidated", "crypto", "forex", "iex", "boats"],
            ),
        ],
        text: monitor_live_prices,
    },
    Definition {
        name: "dividend-income-review",
        title: "Review dividend income",
        description: "Review the dividends that stocks, ETFs or funds paid over a period, with their latest yield.",
        arguments: &[
            required(
                "tickers",
                "Comma-separated stock, ETF or fund tickers, up to 10, for example KO,SPY.",
            ),
            with_suggestions(
                optional(
                    "period",
                    "How far back to add up dividends, as a number and a unit, for example 5 years. The default is 1 year.",
                ),
                PERIODS,
            ),
        ],
        text: dividend_income_review,
    },
    Definition {
        name: "news-briefing",
        title: "News briefing",
        description: "Summarize recent financial news for chosen tickers or for the whole market, with sources.",
        arguments: &[
            optional(
                "tickers",
                "Comma-separated tickers, for example AAPL,MSFT. Leave it out for general market news.",
            ),
            with_suggestions(
                optional(
                    "period",
                    "How far back to look, as a number and a unit, for example 1 day. Paid Tiingo plans cover about the last three months. The default is 1 week.",
                ),
                NEWS_PERIODS,
            ),
        ],
        text: news_briefing,
    },
    Definition {
        name: "compare-fund-fees",
        title: "Compare fund fees",
        description: "Compare the expense ratios, sales charges and share classes of mutual funds and ETFs.",
        arguments: &[required(
            "tickers",
            "Comma-separated mutual fund or ETF tickers, 2 to 10, for example VFIAX,SPY.",
        )],
        text: compare_fund_fees,
    },
    Definition {
        name: "crypto-yield-comparison",
        title: "Compare crypto lending rates",
        description: "Compare supply and borrow rates for one token across on-chain lending pools.",
        arguments: &[
            optional(
                "asset",
                "Token to compare, for example usdc or dai. The default is usdc.",
            ),
            optional(
                "platforms",
                "Comma-separated platform codes to limit the comparison, for example aavev2. Leave it out for all platforms.",
            ),
        ],
        text: crypto_yield_comparison,
    },
    Definition {
        name: "find-symbol",
        title: "Find a symbol",
        description: "Find the right Tiingo symbol and dataset from a name, a partial ticker or an ISIN.",
        arguments: &[
            required(
                "query",
                "Company, fund or coin name, partial ticker, currency pair or ISIN, for example Berkshire Hathaway or US0378331005.",
            ),
            with_suggestions(
                optional(
                    "asset_type",
                    "Kind of asset to look for: stock, fund, crypto or forex. Leave it out when you are not sure.",
                ),
                ASSET_TYPES,
            ),
        ],
        text: find_symbol,
    },
];

pub fn list() -> Vec<Prompt> {
    PROMPTS
        .iter()
        .map(|definition| {
            let arguments = definition
                .arguments
                .iter()
                .map(|argument| {
                    PromptArgument::new(argument.name)
                        .with_description(argument.description)
                        .with_required(argument.required)
                })
                .collect();
            Prompt::new(
                definition.name,
                Some(definition.description),
                Some(arguments),
            )
            .with_title(definition.title)
            .with_meta(compatibility_descriptor_meta())
        })
        .collect()
}

/// Return the completion values for a prompt argument, or an error when either name is unknown.
pub fn suggestions(prompt: &str, argument: &str) -> Result<&'static [&'static str], ErrorData> {
    definition(prompt)?
        .arguments
        .iter()
        .find(|candidate| candidate.name == argument)
        .map(|argument| argument.suggestions)
        .ok_or_else(|| invalid(format!("{prompt} has no argument named {argument}")))
}

fn definition(name: &str) -> Result<&'static Definition, ErrorData> {
    PROMPTS
        .iter()
        .find(|definition| definition.name == name)
        .ok_or_else(|| ErrorData::invalid_params("prompt not found", None))
}

fn invalid(message: String) -> ErrorData {
    ErrorData::invalid_params(message, None)
}

/// Read a trimmed string, or `None` when the argument was omitted.
fn string<'a>(arguments: &'a Arguments, name: &str) -> Result<Option<&'a str>, ErrorData> {
    match arguments.get(name) {
        None => Ok(None),
        Some(Value::String(value)) if !value.trim().is_empty() => Ok(Some(value.trim())),
        Some(_) => Err(invalid(format!("{name} must be a non-empty string"))),
    }
}

fn required_string<'a>(arguments: &'a Arguments, name: &str) -> Result<&'a str, ErrorData> {
    string(arguments, name)?.ok_or_else(|| invalid(format!("{name} is required")))
}

fn boolean(arguments: &Arguments, name: &str, default: bool) -> Result<bool, ErrorData> {
    match arguments.get(name) {
        None => Ok(default),
        Some(Value::Bool(value)) => Ok(*value),
        Some(Value::String(value)) if value == "true" => Ok(true),
        Some(Value::String(value)) if value == "false" => Ok(false),
        _ => Err(invalid(format!("{name} must be true or false"))),
    }
}

/// Write a stock symbol the way Tiingo does, with a hyphen before the share class.
fn stock_symbol(name: &str, value: &str) -> Result<String, ErrorData> {
    let symbol = value.trim().to_ascii_uppercase().replace('.', "-");
    let valid = |character: char| character.is_ascii_alphanumeric() || character == '-';
    if symbol.is_empty() || !symbol.chars().all(valid) {
        return Err(invalid(format!(
            "{name} must be a ticker symbol such as AAPL or BRK-A, but it contains {value:?}. Use the find-symbol prompt to look up a name"
        )));
    }
    Ok(symbol)
}

/// Write a crypto or currency pair the way Tiingo does, in lowercase and without a slash.
fn pair_symbol(name: &str, value: &str) -> Result<String, ErrorData> {
    let symbol = value.trim().to_ascii_lowercase().replace('/', "");
    if symbol.is_empty()
        || !symbol
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return Err(invalid(format!(
            "{name} must be a pair such as btcusd or eurusd, but it contains {value:?}"
        )));
    }
    Ok(symbol)
}

/// Read a comma-separated list and convert every item with `symbol`.
fn symbols(
    name: &str,
    value: &str,
    limits: std::ops::RangeInclusive<usize>,
    symbol: fn(&str, &str) -> Result<String, ErrorData>,
) -> Result<Vec<String>, ErrorData> {
    let mut values = Vec::new();
    for item in value.split(',').filter(|item| !item.trim().is_empty()) {
        let item = symbol(name, item)?;
        if !values.contains(&item) {
            values.push(item);
        }
        if values.len() > *limits.end() {
            break;
        }
    }
    if !limits.contains(&values.len()) {
        return Err(invalid(format!(
            "{name} must list {} to {} different symbols separated by commas",
            limits.start(),
            limits.end()
        )));
    }
    Ok(values)
}

fn json_array(values: &[String]) -> String {
    serde_json::to_string(values).expect("strings serialize")
}

struct Period {
    label: String,
    start: NaiveDate,
}

fn period(
    arguments: &Arguments,
    default: &'static str,
    today: NaiveDate,
) -> Result<Period, ErrorData> {
    let words = string(arguments, "period")?
        .unwrap_or(default)
        .split_whitespace()
        .collect::<Vec<_>>();
    let label = words.join(" ");
    let start = match words[..] {
        [number, unit] => number.parse::<u32>().ok().and_then(|number| match unit {
            "day" | "days" => today.checked_sub_days(Days::new(number.into())),
            "week" | "weeks" => today.checked_sub_days(Days::new(u64::from(number) * 7)),
            "month" | "months" => today.checked_sub_months(Months::new(number)),
            "year" | "years" => today.checked_sub_months(Months::new(number.checked_mul(12)?)),
            _ => None,
        }),
        _ => None,
    };
    let oldest = today - Months::new(100 * 12);
    match start {
        Some(start) if (oldest..today).contains(&start) => Ok(Period { label, start }),
        _ => Err(invalid(format!(
            "period must be a number and a unit in days, weeks, months or years, such as 3 months, and at most 100 years, but it is {label:?}"
        ))),
    }
}

fn days_before(date: NaiveDate, days: u64) -> NaiveDate {
    date - Days::new(days)
}

/// Shared closing rules. `lookup` tells the model how to check a symbol in this dataset.
fn rules(lookup: &str) -> String {
    format!(
        "Rules:\n\
         - Use only figures that the tools return, and give the date of each figure. Do not fill gaps from memory.\n\
         - An error with kind entitlement (HTTP 403) means the user's Tiingo plan does not include that dataset. Name the dataset, leave out that section, and continue with the other steps.\n\
         - An error with kind not_found, or an empty list, usually means a wrong symbol or a date range without data. {lookup} If there is still no data, say so.\n\
         - An error with kind rate_limit means the user's Tiingo request limit is used up. Stop calling tools and report what you have.\n\
         - Report facts only. Do not advise the user to buy, sell or hold anything."
    )
}

const STOCK_LOOKUP: &str = "Check the symbol with search_tiingo_assets and try once more.";
const CRYPTO_LOOKUP: &str = "Check the pair with get_crypto_metadata and try once more.";
const FOREX_LOOKUP: &str = "Check the pair with get_forex_metadata and try once more.";

pub fn get(request: GetPromptRequestParams) -> Result<GetPromptResult, ErrorData> {
    render(request, chrono::Utc::now().date_naive())
}

/// Build a prompt whose date ranges end on `today`.
pub fn render(
    request: GetPromptRequestParams,
    today: NaiveDate,
) -> Result<GetPromptResult, ErrorData> {
    let definition = definition(&request.name)?;
    let arguments = request.arguments.unwrap_or_default();
    let text = (definition.text)(&arguments, today)?;
    Ok(
        GetPromptResult::new(vec![PromptMessage::new_text(Role::User, text)])
            .with_description(definition.description),
    )
}

fn analyze_stock(arguments: &Arguments, today: NaiveDate) -> Result<String, ErrorData> {
    let ticker = stock_symbol("ticker", required_string(arguments, "ticker")?)?;
    let start = days_before(today, 30);
    let news = if boolean(arguments, "include_news", true)? {
        format!(
            "6. Call get_news with tickers={ticker}, start_date={start} and limit=20 to identify reported catalysts and market-moving events. Check publishedDate, and ignore articles from before {start}."
        )
    } else {
        "6. Do not fetch news, because include_news is false.".to_owned()
    };
    Ok(format!(
        "Analyze the stock {ticker} with Tiingo data. Today is {today}.\n\n\
         Steps:\n\
         1. Call get_stock_metadata with ticker={ticker} for the company name, exchange, description and the dates that Tiingo covers.\n\
         2. Call get_company_meta with tickers={ticker} to retrieve sector and industry.\n\
         3. Call get_equity_realtime_snapshot with ticker={ticker} for the current price from the 24x5 consolidated feed. tngoLast is the latest price and prevClose is the previous close.\n\
         4. Call get_stock_prices with ticker={ticker} and start_date={start} for end-of-day prices. Compare dates with adjClose, because it accounts for splits and dividends.\n\
         5. Call get_daily_fundamentals with ticker={ticker} and start_date={start} for marketCap, peRatio, pbRatio and enterpriseVal.\n\
         {news}\n\n\
         Write a report with these sections:\n\
         - **Company Overview**: Name, exchange, sector, industry and what the company does.\n\
         - **Price Trend**: Current price, highest and lowest price, and percentage change over the last 30 days.\n\
         - **Valuation Snapshot**: Latest P/E ratio, market cap and other metrics.\n\
         - **Recent Catalysts**: Reported news or events if news was fetched; do not infer causes absent evidence.\n\
         - **Summary**: One paragraph that restates the main findings.\n\n\
         {}",
        rules(STOCK_LOOKUP)
    ))
}

fn compare_stocks(arguments: &Arguments, today: NaiveDate) -> Result<String, ErrorData> {
    let ticker1 = stock_symbol("ticker1", required_string(arguments, "ticker1")?)?;
    let ticker2 = stock_symbol("ticker2", required_string(arguments, "ticker2")?)?;
    if ticker1 == ticker2 {
        return Err(invalid(format!(
            "ticker1 and ticker2 must be different stocks, but both are {ticker1}"
        )));
    }
    let Period { label, start } = period(arguments, "3 months", today)?;
    let weekly = if start < days_before(today, 366) {
        " and resample_freq=weekly"
    } else {
        ""
    };
    let recent = days_before(today, 14);
    let yield_start = days_before(today, 60);
    Ok(format!(
        "Compare {ticker1} and {ticker2} over the past {label}, from {start} to {today}, with Tiingo data.\n\n\
         Steps:\n\
         1. Call get_equity_realtime_snapshot with tickers=[\"{ticker1}\",\"{ticker2}\"] for the current prices from the 24x5 consolidated feed.\n\
         2. Call get_stock_prices for each ticker with start_date={start}{weekly}. Calculate the price change with adjClose, because it accounts for splits and dividends.\n\
         3. Call get_daily_fundamentals for each ticker with start_date={recent} for the latest peRatio and marketCap.\n\
         4. Call get_dividend_yield for each ticker with start_date={yield_start}. The newest reading is often about three weeks old, so give its date.\n\n\
         Write a comparison with these parts:\n\
         - A table with current price, price change over the period in percent, P/E ratio, market cap and dividend yield.\n\
         - Price change: which stock rose more or fell less, and by how much.\n\
         - Valuation: which P/E ratio is lower. State that a lower ratio alone does not show that a stock is cheap.\n\
         - Income: the difference in dividend yield.\n\
         - **Neutral summary**: List the figures that favor {ticker1}, the figures that favor {ticker2}, and the figures that are similar or missing. Do not pick a winner.\n\n\
         {}",
        rules(STOCK_LOOKUP)
    ))
}

fn crypto_market_overview(arguments: &Arguments, today: NaiveDate) -> Result<String, ErrorData> {
    let tickers = string(arguments, "tickers")?.unwrap_or("btcusd,ethusd,solusd");
    let pairs = symbols("tickers", tickers, 1..=100, pair_symbol)?;
    let tickers = pairs.join(",");
    let list = json_array(&pairs);
    let start = days_before(today, 7);
    Ok(format!(
        "Give an overview of these crypto pairs with Tiingo data: {tickers}. Today is {today} in UTC.\n\n\
         Steps:\n\
         1. Call get_crypto_quote with tickers={tickers}. It returns price bars for the current day, so the close of the newest bar is the current price. It does not return bid or ask prices.\n\
         2. Call get_crypto_prices with tickers={tickers}, start_date={start} and resample_freq=4hour for the last 7 days.\n\
         3. If the user wants bid and ask prices, call get_crypto_top_of_book with tickers={list}. The best bid and best ask can come from different exchanges, so the bid can be higher than the ask.\n\n\
         Write an overview with these parts:\n\
         - **Current Prices**: The latest price of each pair and the time of its bar.\n\
         - **24-Hour Change**: The percentage change from the bar that is 24 hours older.\n\
         - **7-Day Trend**: The percentage change over 7 days, and the highest and lowest price.\n\
         - **Volume**: The sum of volumeNotional over the last 24 hours, in the quote currency.\n\
         - **Summary**: One paragraph that describes the moves. Do not claim a market mood that the figures do not show.\n\n\
         Name every requested pair that is missing from the results, because Tiingo leaves out unknown pairs without an error.\n\n\
         {}",
        rules(CRYPTO_LOOKUP)
    ))
}

fn earnings_report_analysis(arguments: &Arguments, today: NaiveDate) -> Result<String, ErrorData> {
    let ticker = stock_symbol("ticker", required_string(arguments, "ticker")?)?;
    let value = required_string(arguments, "earnings_date")?;
    let date = value.parse::<NaiveDate>().map_err(|_| {
        invalid(format!(
            "earnings_date must be a date in YYYY-MM-DD format, such as 2026-11-18, but it is {value:?}"
        ))
    })?;
    // The user's calendar can be one day ahead of UTC.
    if date > today + Days::new(1) {
        return Err(invalid(format!(
            "earnings_date must be a past date, because the report on {date} is not published yet"
        )));
    }
    let statements_start = date
        .checked_sub_months(Months::new(16))
        .ok_or_else(|| invalid("earnings_date is too far in the past".to_owned()))?;
    let prices_start = days_before(date, 14);
    let prices_end = date + Days::new(14);
    let news_start = days_before(date, 7);
    let news_end = date + Days::new(7);
    Ok(format!(
        "Analyze the earnings report that {ticker} published around {date}, with Tiingo data. Today is {today}.\n\n\
         Steps:\n\
         1. Call get_financial_statements with ticker={ticker}, start_date={statements_start} and end_date={date}. Dates are fiscal period ends, so the report covers the newest quarter in the result. Quarter 0 is an annual report. The range also holds the same quarter one year earlier.\n\
         2. Call get_stock_prices with ticker={ticker}, start_date={prices_start} and end_date={prices_end} for the price reaction.\n\
         3. Call get_news with tickers={ticker}, start_date={news_start}, end_date={news_end} and limit=50. Tiingo plans cover about three months of news, and a request for older dates returns the oldest articles available, so ignore every article whose publishedDate is outside this range.\n\n\
         Write a review with these sections:\n\
         - **Financial Results**: Revenue (revenue), net income (netinc), diluted EPS (epsDil) and margins, compared with the same quarter one year earlier.\n\
         - **Expectations Context**: Do not label the result a beat or miss unless an article supplies an explicit consensus comparison.\n\
         - **Price Reaction**: How the price moved in the two weeks before and after {date}.\n\
         - **News Coverage**: What the articles reported, with source and date.\n\
         - **Outlook**: Company guidance that the articles quote. Leave this section out if they quote none.\n\n\
         {}",
        rules(STOCK_LOOKUP)
    ))
}

fn forex_pair_analysis(arguments: &Arguments, today: NaiveDate) -> Result<String, ErrorData> {
    let pair = pair_symbol("pair", required_string(arguments, "pair")?)?;
    let Period { label, start } = period(arguments, "1 month", today)?;
    let first = NaiveDate::from_ymd_opt(2020, 1, 1).expect("the date is valid");
    let start = start.max(first);
    Ok(format!(
        "Analyze the currency pair {pair} over the past {label} with Tiingo data. Today is {today}.\n\n\
         Steps:\n\
         1. Call get_forex_quote with ticker={pair} for the current bidPrice, askPrice and midPrice.\n\
         2. Call get_forex_prices with ticker={pair}, start_date={start} and resample_freq=1day for daily open, high, low and close rates. Tiingo's forex history starts on 2020-01-01, and forex data has no volume.\n\
         3. If a call returns kind entitlement, try it once more with legacy=true, because some accounts can only use the older feed.\n\n\
         Write an analysis with these sections:\n\
         - **Current Rate**: The bid, the ask, the spread and the mid price.\n\
         - **Trend over {label}**: The percentage change from {start}, and the highest and lowest rate with their dates.\n\
         - **Volatility**: The average daily range (high minus low) in percent, and the widest day.\n\
         - **Notable Moves**: The largest daily moves. State that price history alone cannot establish their cause.\n\
         - **Summary**: One paragraph that restates the figures, without a forecast.\n\n\
         {}",
        rules(FOREX_LOOKUP)
    ))
}

fn watchlist_snapshot(arguments: &Arguments, _today: NaiveDate) -> Result<String, ErrorData> {
    let tickers = required_string(arguments, "tickers")?;
    let tickers = json_array(&symbols("tickers", tickers, 1..=100, stock_symbol)?);
    Ok(format!(
        "Show a snapshot of this watchlist with Tiingo data: {tickers}.\n\n\
         Steps:\n\
         1. Call get_equity_realtime_snapshot once with tickers={tickers}. It uses the 24x5 consolidated feed, which runs from Sunday 8:00 PM to Friday 8:00 PM ET. Outside those hours it returns the last known values.\n\
         2. Compare the returned tickers with the list, without regard to upper and lower case. Tiingo leaves out unknown symbols without an error. Look up each missing symbol with search_tiingo_assets and suggest the correct one.\n\n\
         Write the result like this:\n\
         - A table with ticker, tngoLast, change and percentage change from prevClose, day low and high, volume and timestamp. Sort it by percentage change, largest first.\n\
         - Below the table, name the largest gain, the largest fall and the number of tickers that rose and fell.\n\
         - Mark a value as missing when it is null. Point out any timestamp that is older than the others.\n\n\
         {}",
        rules(STOCK_LOOKUP)
    ))
}

fn monitor_live_prices(arguments: &Arguments, _today: NaiveDate) -> Result<String, ErrorData> {
    let service = string(arguments, "service")?.unwrap_or("consolidated");
    let symbol: fn(&str, &str) -> Result<String, ErrorData> = match service {
        "crypto" | "forex" => pair_symbol,
        _ => stock_symbol,
    };
    let (level, hours) = match service {
        "consolidated" => (
            6,
            "Level 6 sends reference prices. The feed runs from Sunday 8:00 PM to Friday 8:00 PM ET.",
        ),
        "iex" => (
            6,
            "Level 6 sends reference prices from IEX during US market hours.",
        ),
        "boats" => (
            3,
            "Level 3 sends quotes and trades from the Blue Ocean overnight venue, from 8:00 PM to 3:59 AM ET, Sunday through Thursday. It needs a separate BOATS add-on.",
        ),
        "crypto" => (
            5,
            "Level 5 sends trades from each exchange, at all hours. Level 2 also sends quotes.",
        ),
        "forex" => (
            4,
            "Level 4 sends bid, ask and mid prices from the FX Interbank feed. Currency markets close at the weekend.",
        ),
        _ => {
            return Err(invalid(format!(
                "service must be consolidated, iex, boats, crypto or forex, but it is {service:?}"
            )));
        }
    };
    let list = symbols(
        "symbols",
        required_string(arguments, "symbols")?,
        1..=100,
        symbol,
    )?;
    let list = json_array(&list);
    Ok(format!(
        "Follow live prices for {list} with a Tiingo subscription.\n\n\
         Steps:\n\
         1. Start: call start_market_data_subscription with service={service}, symbols={list} and threshold_level={level}. {hours} Keep the returned id.\n\
         2. Poll: call poll_market_data_subscription with subscription_id set to that id, after_sequence=0 and max_wait_ms=5000. After each poll, set after_sequence to the sequence of the last event you received. If no events came back, keep the same value.\n\
         3. Report: after each poll, give the latest price of each symbol, its change since the first price you saw, and the event time. Skip symbols without new events. An empty poll means that no new events arrived, not that something failed. Check state, because no events arrive while it is reconnecting.\n\
         4. Update: if the user adds or removes symbols, call update_market_data_subscription with add_symbols or remove_symbols and continue polling with the same id.\n\
         5. Stop: call stop_market_data_subscription with the id when the user asks, or after 10 polls unless the user asked for more. Always stop the subscription before you finish, because it uses bandwidth and one of 8 slots.\n\n\
         If a poll returns a final state, do not poll that id again:\n\
         - failed with terminalError=entitlement: the user's Tiingo plan does not include this feed. Name the feed and stop.\n\
         - failed with another terminalError: report it, then start again once.\n\
         - expired or data_gap: some events may be missing. Start again and tell the user about the gap.\n\n\
         Tiingo accepts unknown symbols without an error and never sends data for them. If a symbol stays silent while its market is open, tell the user to check it.\n\n\
         Report facts only. Do not advise the user to buy, sell or hold anything."
    ))
}

fn dividend_income_review(arguments: &Arguments, today: NaiveDate) -> Result<String, ErrorData> {
    let tickers = required_string(arguments, "tickers")?;
    let tickers = symbols("tickers", tickers, 1..=10, stock_symbol)?;
    let list = json_array(&tickers);
    let names = tickers.join(", ");
    let Period { label, start } = period(arguments, "1 year", today)?;
    let yield_start = days_before(today, 60);
    Ok(format!(
        "Review the dividend income of {names} over the past {label}, from {start} to {today}, with Tiingo data.\n\n\
         Steps:\n\
         1. Call get_dividends for each ticker with start_date={start} and end_date={today}. Dates filter by exDate. distribution is the amount per share.\n\
         2. If get_dividends returns kind entitlement, call get_stock_prices for that ticker with start_date={start} and columns=[\"date\",\"divCash\"] instead. Each row with divCash above 0 is a dividend on its ex-date.\n\
         3. Call get_dividend_yield for each ticker with start_date={yield_start}. The newest reading is often about three weeks old, so use the last row and give its date.\n\
         4. Call get_equity_realtime_snapshot with tickers={list} for current prices. Mutual funds are not in this feed.\n\n\
         Write a review with these parts:\n\
         - A table with ticker, dividends per share over the period, number of payments, payment frequency, last ex-date, latest trailing yield with its date, and current price.\n\
         - Changes: payments that were higher, lower, missing or irregular compared with earlier ones.\n\
         - Income: if the user gave share counts, multiply them by the dividends per share. If not, show the income per 100 shares.\n\
         - A statement that past dividends do not guarantee future ones.\n\n\
         An empty list from get_dividends can also mean that the company pays no dividend.\n\n\
         {}",
        rules(STOCK_LOOKUP)
    ))
}

fn news_briefing(arguments: &Arguments, today: NaiveDate) -> Result<String, ErrorData> {
    let tickers = string(arguments, "tickers")?
        .map(|tickers| symbols("tickers", tickers, 1..=100, stock_symbol))
        .transpose()?;
    let Period { label, start } = period(arguments, "1 week", today)?;
    let (subject, filter) = match tickers {
        Some(tickers) => {
            let tickers = tickers.join(",");
            (tickers.clone(), format!("tickers={tickers}, "))
        }
        None => ("the whole market".to_owned(), String::new()),
    };
    Ok(format!(
        "Write a news briefing about {subject} for the past {label}, from {start} to {today}, with Tiingo news.\n\n\
         Steps:\n\
         1. Call get_news with {filter}start_date={start}, sort_by=publishedDate and limit=50. Leave out end_date, because Tiingo stops at the start of the end day and would drop the articles from today.\n\
         2. Check publishedDate and drop every article from before {start}. Tiingo plans cover about three months of news, and a request for older dates returns the oldest articles available.\n\
         3. If all 50 articles are inside the range, call get_news again with the same values and offset=50, one time.\n\
         4. Do not use the tags filter to choose a topic, because Tiingo ignores it. Choose articles by title and description instead.\n\n\
         Write the briefing like this:\n\
         - Start with the three to five most important stories, one or two sentences each.\n\
         - Then group the other stories by ticker or topic. Combine articles that report the same event.\n\
         - Give the source, the date and the link of every story.\n\
         - Separate what an article reports from opinions that it quotes. Do not claim that a story moved a price unless an article says so.\n\n\
         News needs a Tiingo plan that includes the News API. An empty list means that no article matched.\n\n\
         {}",
        rules(STOCK_LOOKUP)
    ))
}

fn compare_fund_fees(arguments: &Arguments, _today: NaiveDate) -> Result<String, ErrorData> {
    let tickers = required_string(arguments, "tickers")?;
    let tickers = symbols("tickers", tickers, 2..=10, stock_symbol)?.join(", ");
    Ok(format!(
        "Compare the fees of these funds with Tiingo data: {tickers}.\n\n\
         Steps:\n\
         1. Call get_fund_metadata for each ticker for the fund name, shareClass, netExpense and otherShareClasses.\n\
         2. Call get_fund_fee_metrics for each ticker and use the row with the newest prospectusDate for grossExpense, managementFee, 12b1, feeWaiver, frontLoad, backLoad and redemption fees.\n\
         3. Expense ratios are decimals, so 0.0014 means 0.14 percent.\n\n\
         Write a comparison with these parts:\n\
         - A table with ticker, name, share class, net and gross expense ratio, 12b-1 fee, front and back load, and prospectus date.\n\
         - The yearly cost of the net expense ratio on an investment of 10,000 in each fund.\n\
         - Fee waivers: point out each fund whose gross expense ratio is above its net expense ratio, because the waiver can end.\n\
         - Share classes: name other share classes of the same fund that have a lower expense ratio.\n\
         - Trend: whether the net expense ratio rose or fell between prospectus dates.\n\
         - A statement that fees are only one difference between funds.\n\n\
         Fund fee data is limited to Tiingo's enterprise and institutional customers, so kind entitlement is common here. If every call returns it, say so and stop.\n\n\
         {}",
        rules(STOCK_LOOKUP)
    ))
}

fn crypto_yield_comparison(arguments: &Arguments, _today: NaiveDate) -> Result<String, ErrorData> {
    let code = |name: &str, value: &str| {
        let code = value.trim().to_ascii_lowercase();
        let valid = |character: char| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
        };
        if code.chars().all(valid) {
            Ok(code)
        } else {
            Err(invalid(format!(
                "{name} must contain only letters, digits, underscores, hyphens and periods, but it contains {value:?}"
            )))
        }
    };
    let asset = code("asset", string(arguments, "asset")?.unwrap_or("usdc"))?;
    let filter = match string(arguments, "platforms")? {
        Some(platforms) => {
            let codes = platforms
                .split(',')
                .filter(|item| !item.trim().is_empty())
                .map(|item| code("platforms", item))
                .collect::<Result<Vec<_>, _>>()?;
            if !(1..=100).contains(&codes.len()) {
                return Err(invalid(
                    "platforms must contain 1 to 100 platform codes separated by commas".into(),
                ));
            }
            format!(" with platform_codes={}", json_array(&codes))
        }
        None => String::new(),
    };
    Ok(format!(
        "Compare lending rates for {asset} across crypto lending pools with Tiingo data.\n\n\
         Steps:\n\
         1. Call get_crypto_yield_pools{filter}. Choose the pools whose supplyRateDenomination or borrowRateDenomination is {asset}, without regard to upper and lower case. Bridged versions such as {asset}_e are different tokens, so list them separately.\n\
         2. If no pool matches a platform, call get_crypto_yield_platforms to see the valid platform codes.\n\
         3. Call get_crypto_yield_ticks with pool_codes set to the chosen codes, 20 at most, for the latest reading of each pool.\n\
         4. To show a trend, call get_crypto_yield_metrics for the two or three largest pools with resample_freq=1day, end_date set to the date of the latest reading, and start_date set to 30 days before it. Do not end the range today, because recent dates return an empty list.\n\n\
         Write a comparison with these parts:\n\
         - A table with platform, pool code, supply rate, variable borrow rate, total supply, available liquidity and the date of the reading. Sort it by supply rate, highest first.\n\
         - Rates are decimals, so 0.0026 means 0.26 percent.\n\
         - Trend: how the rates of the largest pools changed.\n\
         - A clear note about the age of the readings. They can be weeks old, so they are not current rates.\n\
         - A statement that a higher rate can come with a higher risk, which this data does not measure.\n\n\
         {}",
        rules(
            "Check the codes with get_crypto_yield_platforms and get_crypto_yield_pools and try once more."
        )
    ))
}

/// An ISIN has a two-letter country code, nine letters or digits, and a check digit.
fn is_isin(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 12
        && bytes[..2].iter().all(u8::is_ascii_alphabetic)
        && bytes[2..11].iter().all(u8::is_ascii_alphanumeric)
        && bytes[11].is_ascii_digit()
}

fn find_symbol(arguments: &Arguments, _today: NaiveDate) -> Result<String, ErrorData> {
    let query = required_string(arguments, "query")?;
    if query.chars().count() > 256 || query.chars().any(char::is_control) {
        return Err(invalid(
            "query must be one line of at most 256 characters".to_owned(),
        ));
    }
    let asset_type = string(arguments, "asset_type")?;
    if let Some(value) = asset_type.filter(|value| !ASSET_TYPES.contains(value)) {
        return Err(invalid(format!(
            "asset_type must be stock, fund, crypto or forex, but it is {value:?}"
        )));
    }
    let crypto = "call get_crypto_metadata with tickers set to likely pairs in lowercase, such as btcusd for Bitcoin in US dollars. If you cannot guess the pair, ask the user for the coin's ticker.";
    let forex = "call get_forex_metadata and look for the pair in the returned list. Pairs are lowercase, such as eurusd, and metals look like xauusd. To check one known pair, pass it as tickers=[\"eurusd\"].";
    let by_name = format!(
        "1. Call search_tiingo_assets with query={query:?} and limit=10. It covers stocks, ETFs and mutual funds only.\n\
         2. If nothing fits, search again with include_delisted=true, and then with a shorter part of the name. To list every ticker that starts with certain letters, call get_supported_tickers with ticker_prefix."
    );
    let steps = match asset_type {
        _ if is_isin(query) => format!(
            "1. Call search_tiingo_assets with isin={}. This is an ISIN, and an ISIN sent as query finds nothing.",
            query.to_ascii_uppercase()
        ),
        Some("stock" | "fund") => by_name,
        Some("crypto") => format!("1. To find the pair, {crypto}"),
        Some("forex") => format!("1. To find the pair, {forex}"),
        _ => format!(
            "{by_name}\n\
             3. If the user may mean a cryptocurrency, {crypto}\n\
             4. If the user may mean a currency pair or a metal, {forex}"
        ),
    };
    Ok(format!(
        "Find the Tiingo symbol for {query:?}.\n\n\
         Steps:\n\
         {steps}\n\n\
         Write the answer like this:\n\
         - Give the best match first, with its symbol, name, asset type and permaTicker if there is one. Then list other close matches.\n\
         - If more than one match fits equally well, ask the user to choose. Do not guess.\n\
         - If isActive is false, say that the asset is delisted. Its permaTicker works in place of the ticker in get_stock_prices, get_financial_statements and get_daily_fundamentals.\n\
         - Name the tools that fit the match. Stocks and ETFs: get_equity_realtime_snapshot and get_stock_prices. Mutual funds: get_stock_prices and get_fund_metadata. Crypto: get_crypto_quote and get_crypto_prices. Currency pairs and metals: get_forex_quote and get_forex_prices.\n\n\
         Tiingo has no CUSIP search, no options and no licensed index values such as the S&P 500 index. If nothing matches, say so and do not invent a symbol."
    ))
}
