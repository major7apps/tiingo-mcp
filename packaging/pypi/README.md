# Tiingo MCP server

`tiingo-mcp` is a [Model Context Protocol](https://modelcontextprotocol.io) (MCP) server for stock market data from [Tiingo](https://www.tiingo.com). It gives Claude and other AI assistants tools for stock prices, forex, crypto, ETF and fund data, financial news, company fundamentals, dividends, and splits.

The server is written in Rust. This package contains the prebuilt binary from the matching [GitHub release](https://github.com/major7apps/tiingo-mcp/releases), and it has no Python code or Python dependencies. Version 1 was a Python program, and version 2.0.0 replaced it.

## Use it

You need a Tiingo API key, which you can create at [api.tiingo.com](https://api.tiingo.com). Then add the server to your MCP client's configuration:

```json
{
  "mcpServers": {
    "tiingo": {
      "command": "uvx",
      "args": ["tiingo-mcp"],
      "env": { "TIINGO_API_KEY": "your-api-key-here" }
    }
  }
}
```

`uvx` keeps using the version it downloaded first. To update, run `uvx tiingo-mcp@latest --version`.

There are packages for macOS, for Linux on x86_64 and ARM64, and for Windows on x86_64. The [project README](https://github.com/major7apps/tiingo-mcp#readme) lists the tools and the other ways to install the server.
