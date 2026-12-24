#!/usr/bin/env bash
# Build PyPI wheels from the binaries in a published release. Nothing is
# compiled here, and the wheels contain no Python code.
set -euo pipefail

usage="usage: wheels.sh <release-tag> <output-directory>"
tag="${1:?$usage}"
mkdir -p "${2:?$usage}"
out="$(cd "$2" && pwd)"
repo="major7apps/tiingo-mcp"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

version="${tag#v}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "expected a stable release tag such as v2.3.5, got $tag" >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# build_wheel <target> <archive-extension> <executable> <platform-tag>...
build_wheel() {
  local target="$1" extension="$2" executable="$3"
  shift 3
  local archive="tiingo-mcp-$target.$extension"
  local root="$work/$target"
  local data="tiingo_mcp-$version.data" info="tiingo_mcp-$version.dist-info"
  local platforms platform file digest

  gh release download "$tag" --repo "$repo" --pattern "$archive" --dir "$work"
  gh attestation verify "$work/$archive" --repo "$repo" > /dev/null

  mkdir -p "$root/archive" "$root/wheel/$data/scripts" "$root/wheel/$info/licenses"
  if [[ "$extension" == zip ]]; then
    unzip -q "$work/$archive" -d "$root/archive"
  else
    tar -xJf "$work/$archive" -C "$root/archive" --strip-components 1
  fi
  install -m 755 "$root/archive/$executable" "$root/wheel/$data/scripts/"
  install -m 644 "$root/archive/LICENSE" "$root/wheel/$info/licenses/"

  cat - "$here/README.md" > "$root/wheel/$info/METADATA" <<METADATA
Metadata-Version: 2.4
Name: tiingo-mcp
Version: $version
Summary: Tiingo MCP server for stock market data, forex, crypto, news, and fundamentals
Author: Major 7 Apps
License-Expression: MIT
License-File: LICENSE
Keywords: mcp,tiingo,finance,market-data,stock-market
Classifier: Programming Language :: Rust
Requires-Python: >=3.8
Project-URL: Repository, https://github.com/$repo
Project-URL: Changelog, https://github.com/$repo/blob/main/CHANGELOG.md
Description-Content-Type: text/markdown; charset=UTF-8

METADATA

  {
    printf 'Wheel-Version: 1.0\nGenerator: tiingo-mcp-wheels\nRoot-Is-Purelib: false\n'
    for platform in "$@"; do
      printf 'Tag: py3-none-%s\n' "$platform"
    done
  } > "$root/wheel/$info/WHEEL"

  (
    cd "$root/wheel"
    find "$data" "$info" -type f | LC_ALL=C sort | while read -r file; do
      digest="$(openssl dgst -sha256 -binary "$file" | basenc --base64url | tr -d '=')"
      printf '%s,sha256=%s,%s\n' "$file" "$digest" "$(stat -c %s "$file")"
    done > "$root/RECORD"
    printf '%s/RECORD,,\n' "$info" >> "$root/RECORD"
    mv "$root/RECORD" "$info/RECORD"

    platforms="$(IFS=.; echo "$*")"
    rm -f "$out/tiingo_mcp-$version-py3-none-$platforms.whl"
    zip -qrXD "$out/tiingo_mcp-$version-py3-none-$platforms.whl" "$data" "$info"
  )
}

build_wheel aarch64-apple-darwin tar.xz tiingo-mcp macosx_11_0_arm64
build_wheel x86_64-apple-darwin tar.xz tiingo-mcp macosx_10_12_x86_64
build_wheel x86_64-pc-windows-msvc zip tiingo-mcp.exe win_amd64
# The Linux binaries are static, so they run on both glibc and musl systems.
build_wheel aarch64-unknown-linux-musl tar.xz tiingo-mcp \
  manylinux2014_aarch64 manylinux_2_17_aarch64 musllinux_1_1_aarch64
build_wheel x86_64-unknown-linux-musl tar.xz tiingo-mcp \
  manylinux2014_x86_64 manylinux_2_17_x86_64 musllinux_1_1_x86_64
