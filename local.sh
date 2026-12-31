#!/usr/bin/env bash
# Builds and tests bigjson on this computer. macOS runs at home, the other
# systems in Docker. It publishes nothing. `./local.sh help` lists the commands.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

usage() {
  cat <<'TEXT'
Usage: ./local.sh <command>

  build      Build the page and the program for this computer
  test       Run every test on this computer: page, program, browser
  linux      Docker: build both Linux programs, run the Rust tests of one
  windows    Docker: build bigjson.exe (no test: that needs a real Windows)
  mac-intel  Build the program for Macs with an Intel chip
  all        All of it

The programs land in dist/<system>/.
TEXT
}

say() { printf '\n== %s\n' "$*"; }
stop() { printf 'local.sh: %s\n' "$*" >&2; exit 1; }

need_tools() {
  if [ "$(uname -s)" = Darwin ]; then
    xcode-select -p >/dev/null 2>&1 || stop "Apple's command line tools are missing: xcode-select --install"
  fi
  command -v rustup >/dev/null || stop 'rustup is missing: https://rustup.rs'
  command -v node >/dev/null || stop 'Node 22.12 or later is missing: https://nodejs.org'
  node -e 'const [a, b] = process.versions.node.split("."); process.exit(a > 22 || (a == 22 && b >= 12) ? 0 : 1)' \
    || stop "Node $(node --version) is too old: 22.12 or later is needed"
  rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install
}

need_docker() {
  command -v docker >/dev/null || stop 'Docker is missing: https://docs.docker.com/desktop/'
  docker info >/dev/null 2>&1 || stop 'Docker is not running. Start Docker Desktop first.'
}

# The name that the npm packages use for this computer.
here() {
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) echo darwin-arm64 ;;
    Darwin-x86_64) echo darwin-x64 ;;
    Linux-aarch64) echo linux-arm64 ;;
    Linux-x86_64) echo linux-x64 ;;
    *) stop "bigjson has no build for $(uname -s) $(uname -m)" ;;
  esac
}

# A new file and a rename, never a copy into the old file: that one may be running,
# and macOS kills a program whose file was written over after it had run once.
keep() { # <program> <system>
  mkdir -p "dist/$2"
  cp "$1" "dist/$2/bigjson.new"
  mv -f "dist/$2/bigjson.new" "dist/$2/bigjson"
}

page() {
  say 'The page'
  (cd web && npm ci && npm run build)
}

build() {
  need_tools
  page
  say 'The program'
  cargo build --release -p bigjson
  keep target/release/bigjson "$(here)"
  say "Done: ./dist/$(here)/bigjson <file.json>"
}

run_tests() {
  build
  # Some tests open 500 files at once. macOS allows 256 at first.
  ulimit -n 10240 2>/dev/null || true
  say 'Rust: form, warnings, tests'
  cargo fmt --all --check
  cargo clippy --workspace --all-targets --release -- -D warnings
  BIGJSON_REQUIRE_PAGE=1 BIGJSON_REQUIRE_NODE=1 BIGJSON_REQUIRE_PROGRAM=1 \
    cargo test --workspace --release --no-fail-fast
  say 'The page: form, types, tests'
  (cd web && npm run check && npm run typecheck && npm test)
  say 'npm and the feature documentation'
  node --test npm/test/*.test.mjs
  node docs/spec/tools/check.mjs
  say 'The page and the program together, in Chromium'
  # BIGJSON_CHROMIUM names a browser that is there already.
  [ -n "${BIGJSON_CHROMIUM:-}" ] || (cd web && npx playwright install chromium)
  (cd web && npm run contract && npm run e2e -- --project=chromium --trace off)
  say 'Every test passed.'
}

linux_one() { # <system> <arch>
  say "Linux, $1"
  docker buildx build -f Dockerfile.linux --target program \
    --build-arg "CROSS_IMAGE=messense/rust-musl-cross:$2-musl" \
    --build-arg "RUST_TARGET=$2-unknown-linux-musl" \
    --output "type=local,dest=dist/$1" .
}

linux() {
  need_docker
  linux_one linux-arm64 aarch64
  linux_one linux-x64 x86_64
  local arch
  case "$(uname -m)" in arm64 | aarch64) arch=aarch64 ;; *) arch=x86_64 ;; esac
  say "Linux, the Rust tests ($arch)"
  docker buildx build -f Dockerfile.linux --target tests --progress plain \
    --build-arg "RUST_TARGET=$arch-unknown-linux-musl" .
}

windows() {
  need_docker
  say 'Windows'
  docker buildx build -f Dockerfile.windows --output type=local,dest=dist/win32-x64 .
}

mac_intel() {
  [ "$(uname -s)" = Darwin ] || stop 'mac-intel needs a Mac'
  need_tools
  page
  say 'macOS, Intel'
  rustup target add x86_64-apple-darwin
  cargo build --release -p bigjson --target x86_64-apple-darwin
  keep target/x86_64-apple-darwin/release/bigjson darwin-x64
}

case "${1:-help}" in
  build) build ;;
  test) run_tests ;;
  linux) linux ;;
  windows) windows ;;
  mac-intel) mac_intel ;;
  all) run_tests; if [ "$(here)" = darwin-arm64 ]; then mac_intel; fi; linux; windows ;;
  help | -h | --help) usage ;;
  *) usage >&2; exit 2 ;;
esac
