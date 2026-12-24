# Packaging and distribution

Tiingo MCP uses cargo-dist 0.32.0 to build release archives, install scripts, a Homebrew formula, and a Windows MSI. The MCPB packaging script adds a desktop bundle for each supported target.

Cargo installation, direct binary downloads, and manual MCP client configuration remain supported. Installers add the executable; they do not change client settings or collect a Tiingo API key. Desktop bundles ask for the key through the host's extension settings.

## Build and verify installers

Run the release checks in [QUALITY.md](../QUALITY.md), then run:

```bash
dist plan
cargo publish --dry-run --locked
```

The distribution plan must include the existing native archives and scripts, `tiingo-mcp.rb`, and `tiingo-mcp-x86_64-pc-windows-msvc.msi`. MSI builds require Windows and WiX v3. Keep the `upgrade-guid` and `path-guid` values in `Cargo.toml` stable so Windows can update an existing installation.

The release workflow contains custom MCPB packaging, upload steps, and restricted job permissions. Review those steps when regenerating cargo-dist files. `allow-dirty = ["ci"]` preserves the customized workflow.

## Publish the Homebrew formula

This repository also serves as the Homebrew tap. Stable releases update `Formula/tiingo-mcp.rb` on the default branch after uploading the release artifacts. The formula uses versioned download URLs and checksums from that release.

The publication job uses the repository's built-in `GITHUB_TOKEN` with `contents: write`. It does not need a personal access token, a separate repository, or Actions variables. Keep publication restricted to stable releases and ordinary pushes. If branch protection later blocks the bot's push, review and merge the generated formula through a pull request.

If the default branch changes during publication, the job rebases its formula commit and makes up to three push attempts. A rebase conflict or repeated rejection fails publication; review the branch and rerun the failed job or merge the release's generated formula through a pull request.

Release notes include the Homebrew commands only after formula publication succeeds or confirms the formula is already current. Skipped or failed publication leaves those instructions out. Check the publication job before announcing Homebrew support.

After a stable release, verify a public installation:

```bash
brew tap major7apps/tiingo-mcp https://github.com/major7apps/tiingo-mcp
brew install major7apps/tiingo-mcp/tiingo-mcp
tiingo-mcp --version
```

Verify MCP initialization from the installed executable. Check the formula's version, download URLs, and checksums against the matching release. Verify updates with `brew update` and `brew upgrade major7apps/tiingo-mcp/tiingo-mcp`, and removal with `brew uninstall major7apps/tiingo-mcp/tiingo-mcp`.

The explicit URL is needed because the repository is not named `homebrew-tiingo-mcp`. Homebrew remembers the URL after the first `brew tap` command. See [Homebrew's tap documentation](https://docs.brew.sh/Taps).

An official `homebrew/core` formula requires a source build and acceptance by Homebrew's maintainers. The [source formula and submission guide](homebrew-core/README.md) record the verified candidate, remaining checks, and eligibility requirements. The repository tap remains available while the project works toward Homebrew's [acceptance requirements](https://docs.brew.sh/Package-Acceptance-Policy).

Keep the install script available for Linux. The release binaries cover x86_64 and ARM64 Linux with static musl linking; Linux Homebrew installation needs its own verification before it is advertised.

## Publish to the MCP Registry

The [MCP Registry](https://registry.modelcontextprotocol.io) lists the server as `io.github.major7apps/tiingo-mcp`. After a stable release, the release workflow calls `.github/workflows/mcp-registry.yml`, which builds `server.json` from the release's five MCPB bundles and publishes it. The registry checks ownership through GitHub's OIDC token, so the job needs no stored secret.

A failed registry job does not affect the release. To retry it, or to list an existing release, run the workflow by hand:

```bash
gh workflow run mcp-registry.yml -f tag=v2.3.5
```

Preview the generated file with `bash packaging/mcp-registry/server-json.sh v2.3.5`. A published registry version cannot be replaced.

## Publish to PyPI

Several MCP directories still tell people to run `uvx tiingo-mcp` or `pip install tiingo-mcp`, which installed the Python version before 2.0.0. Publishing the Rust binary under the same [PyPI](https://pypi.org/project/tiingo-mcp/) name makes those commands install the current server, and it stops anyone else from registering the name.

After a stable release, the release workflow starts `.github/workflows/pypi.yml`. It puts the binaries from the release archives into one wheel per platform, installs each wheel on its own system, and publishes them. PyPI checks the repository through GitHub's OIDC token, so the job needs no stored secret.

The PyPI run is separate from the release run, so check it after each release. To retry it, or to publish an existing release, run the workflow by hand:

```bash
gh workflow run pypi.yml -f tag=v2.3.5
```

Build the wheels locally with `bash packaging/pypi/wheels.sh v2.3.5 <output-directory>`. The script needs Linux and a signed-in GitHub CLI. A published PyPI version cannot be replaced. PyPI shows [pypi/README.md](pypi/README.md) as the project description.

## Keep the directory listings current

[Glama](https://glama.ai/mcp/servers/major7apps/tiingo-mcp) builds its own container from settings saved on its site (Admin > Dockerfile), not from this repository. Update them there if the way to install or start the server changes. They kept the old Python commands after 2.0.0, so the builds there failed until this was fixed on 2026-12-24.

| Setting | Value |
|---|---|
| Build steps | `["apt-get update && apt-get install -y --no-install-recommends xz-utils","curl --proto '=https' --tlsv1.2 -LsSf https://github.com/major7apps/tiingo-mcp/releases/latest/download/tiingo-mcp-installer.sh \| TIINGO_MCP_INSTALL_DIR=/usr/local sh"]` |
| CMD arguments | `["mcp-proxy","--","tiingo-mcp"]` |
| Placeholder parameters | `{"TIINGO_API_KEY":"your_tiingo_api_key_here"}` |

Auto-Release on Glama follows GitHub releases. After a release, check that Admin > Releases shows the new version. If it doesn't, use **Sync Server** under Admin > Repository, then **Build** under Admin > Dockerfile, and create the release from that build.

[MCP Market](https://mcpmarket.com/server/tiingo) and [LobeHub](https://lobehub.com/mcp/major7apps-tiingo-mcp) keep a copy of the README. Use **Sync Now** on MCP Market's edit page and **Refresh Metadata** on LobeHub after the README changes.

## Verify the Windows installer

The MSI installs the executable and offers PATH setup. Use a new terminal to check that `tiingo-mcp --version` works after installation. Also test MCP initialization, installation over an older MSI, and removal through Windows Settings.

The existing PowerShell script and ZIP archive remain available for users who want a different installation directory or do not want an MSI installation.

## Release documentation

Keep the version synchronized in `Cargo.toml`, `Cargo.lock`, and `mcpb/manifest.json`. Follow [AGENTS.md](../AGENTS.md) for version selection and release authorization.

Verify public installation methods before announcing them in the README. Keep download links on `releases/latest/` and `releases/latest/download/`.

Publishing a crate, PyPI wheel, tag, GitHub release, desktop bundle, or Homebrew formula requires release authorization. A successful local build is preparation for publication.
