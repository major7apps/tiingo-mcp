#!/usr/bin/env bash
# Print the MCP Registry server.json for a published release.
# The checksums come from the release's own MCPB bundles.
set -euo pipefail

tag="${1:?usage: server-json.sh <release-tag>}"
repo="major7apps/tiingo-mcp"

gh release view "$tag" --repo "$repo" --json tagName,assets | jq --arg repo "$repo" '
  (.tagName | ltrimstr("v")) as $version
  | [.assets[] | select(.name | endswith(".mcpb"))] as $bundles
  | if ($bundles | length) != 5 then
      error("expected 5 MCPB bundles, found \($bundles | length)")
    else . end
  | {
      "$schema": "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json",
      name: "io.github.\($repo)",
      title: "Tiingo MCP",
      description: "Tiingo API data: stock prices, forex, crypto, ETFs, news, fundamentals, and dividends.",
      repository: { url: "https://github.com/\($repo)", source: "github" },
      version: $version,
      packages: ($bundles | map({
        registryType: "mcpb",
        identifier: .url,
        version: $version,
        fileSha256: (.digest | ltrimstr("sha256:")),
        transport: { type: "stdio" },
        environmentVariables: [{
          name: "TIINGO_API_KEY",
          description: "API key issued by Tiingo",
          isRequired: true,
          isSecret: true
        }]
      }))
    }'
