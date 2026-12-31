#!/usr/bin/env bash
# Builds and tests bigjson on this computer. macOS runs at home, the other
# systems in Docker. It publishes nothing. `./local.sh help` lists the commands.
set -euo pipefail
unset CDPATH
cd "$(dirname "${BASH_SOURCE[0]}")"
# `clean` deletes below this folder. Through a link this would be the folder of the link.
if [ ! -f Dockerfile.linux ] || [ ! -f crates/bigjson/Cargo.toml ]; then
  echo "local.sh: $PWD is not the folder of bigjson. Start the script there, not through a link." >&2
  exit 1
fi
# A Cargo setting of this computer may name another folder.
export CARGO_TARGET_DIR="$PWD/target"

usage() {
  cat <<'TEXT'
Usage: ./local.sh <command>

  build      Build the page and the program for this computer
  build-all  Build the programs for macOS, Linux and Windows, without a test
  test       Run the tests on this computer: page, program, browser
  retest     Run only the parts that failed the last time
  linux      Docker: build both Linux programs, run the Rust tests of one
  windows    Docker: build bigjson.exe (no test: that needs a real Windows)
  mac-intel  Build the program for Macs with an Intel chip
  all        build-all, and the tests of `test` and `linux`
  clean      Delete what the builds leave behind, and keep dist/

The programs land in dist/<system>/.
TEXT
}

# Docker builds in a builder of its own. So `clean` can delete what Docker keeps
# for bigjson, and nothing of another project.
BUILDER=bigjson-local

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
  command -v cargo >/dev/null || stop 'cargo is not on the PATH. Open a new terminal, or add ~/.cargo/bin to the PATH.'
  rustup show active-toolchain >/dev/null 2>&1 || rustup toolchain install
}

need_docker() {
  command -v docker >/dev/null || stop 'Docker is missing: https://docs.docker.com/desktop/'
  docker info >/dev/null 2>&1 || stop 'Docker is not running. Start Docker Desktop first.'
  docker buildx inspect "$BUILDER" >/dev/null 2>&1 \
    || docker buildx create --name "$BUILDER" --driver docker-container >/dev/null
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

# Builds the program, and prints where Cargo has put it. That is not always
# target/release: a Cargo setting of this computer may name a target.
compiled() {
  cargo build --release -p bigjson --message-format=json-render-diagnostics | node -e '
    let text = "";
    process.stdin.on("data", (part) => (text += part)).on("end", () => {
      const parts = text.split("\n").filter((line) => line.startsWith("{")).map((line) => JSON.parse(line));
      const program = parts.find((part) => part.executable && part.target.name === "bigjson");
      if (program) console.log(program.executable);
    });'
}

build() {
  need_tools
  page
  say 'The program'
  local program
  program=$(compiled)
  keep "$program" "$(here)"
  say "Done: ./dist/$(here)/bigjson <file.json>"
}

# What failed the last time, for `retest`. A line for each: a part, and for the Rust
# tests also what Cargo is to run. Always a whole group of them: some faults show only
# beside the other tests.
FAILED=dist/failed-tests
RUST_LOG_FILE=dist/rust-tests.log

form() {
  say 'Rust: form, warnings'
  cargo fmt --all --check && cargo clippy --workspace --all-targets --release -- -D warnings
}

rust() { # <what Cargo is to run>
  say "Rust: tests ($*)"
  BIGJSON_REQUIRE_PAGE=1 BIGJSON_REQUIRE_NODE=1 BIGJSON_REQUIRE_PROGRAM=1 \
    cargo test --release --no-fail-fast "$@" 2>&1 | tee -a "$RUST_LOG_FILE"
}

web() {
  say 'The page: form, types, tests'
  (cd web && npm run check && npm run typecheck && npm test)
}

# BIGJSON_CHROMIUM names a browser that is there already.
chromium() {
  [ -n "${BIGJSON_CHROMIUM:-}" ] || (cd web && npx playwright install chromium)
}

docs() {
  say 'npm and the feature documentation'
  # One of the last ones wants the browser too, and is left out without it.
  node --test npm/test/*.test.mjs && node docs/spec/tools/check.mjs \
    && chromium && node --test docs/spec/tools/*.test.mjs
}

contract() {
  say 'The page and the program together'
  (cd web && npm run contract)
}

browser() { # [again]
  local only=''
  # Playwright keeps the names of those that failed. An old list would hide the others.
  if [ "${1:-}" != again ]; then
    rm -f target/e2e-results/.last-run.json
  elif grep -q '"failedTests": \[$' target/e2e-results/.last-run.json 2>/dev/null; then
    only=--last-failed
  fi
  say 'The page and the program together, in Chromium'
  chromium && (cd web && npm run e2e -- --project=chromium --trace off $only)
}

# Goes on after a part that fails, so that one run finds all of it.
part() { # <part> [what of it]
  "$@" || printf '%s\n' "$*" >>"$FAILED.new"
}

begin_tests() {
  build
  export BIGJSON_BIN="$PWD/dist/$(here)/bigjson"
  # Some tests open 500 files at once. macOS allows 256 at first.
  ulimit -n 10240 2>/dev/null || true
  mkdir -p dist
  : >"$FAILED.new"
  : >"$RUST_LOG_FILE"
}

# The names stand far above the last line of Cargo, so they come again.
end_tests() { # <what to say when nothing has failed>
  mv -f "$FAILED.new" "$FAILED"
  if [ ! -s "$FAILED" ]; then
    rm -f "$FAILED"
    say "$1"
    return
  fi
  if grep -q '^rust ' "$FAILED"; then
    say "Rust tests that failed (all of it: $RUST_LOG_FILE)"
    grep -E '^(test .* FAILED|error.*)$' "$RUST_LOG_FILE" || true
    printf '\n'
    grep -A 3 "^thread '.*panicked at" "$RUST_LOG_FILE" || true
  fi
  say 'What failed. To run only this again: ./local.sh retest'
  sed 's/^/  /' "$FAILED"
  exit 1
}

run_tests() {
  begin_tests
  part form
  if ! rust --workspace; then
    # Cargo lists the groups at its end. Without that list it has not come so far.
    sed -n 's/^    `\(-p .*\)`$/rust \1/p' "$RUST_LOG_FILE" | grep . >>"$FAILED.new" \
      || echo 'rust --workspace' >>"$FAILED.new"
  fi
  part web
  part docs
  part contract
  part browser
  end_tests 'Every test passed.'
}

run_failed_tests() {
  if [ ! -s "$FAILED" ]; then
    say 'Nothing failed the last time. All tests: ./local.sh test'
    return
  fi
  begin_tests
  local line
  while IFS= read -r line <&3; do
    case "$line" in
      browser*) part browser again ;;
      # Each word is an argument.
      *) part $line ;;
    esac
  done 3<"$FAILED"
  end_tests 'What had failed passes now. All tests: ./local.sh test'
}

linux_one() { # <system> <arch>
  say "Linux, $1"
  docker buildx build --builder "$BUILDER" -f Dockerfile.linux --target program \
    --build-arg "CROSS_IMAGE=messense/rust-musl-cross:$2-musl" \
    --build-arg "RUST_TARGET=$2-unknown-linux-musl" \
    --output "type=local,dest=dist/$1" .
}

linux_programs() {
  need_docker
  linux_one linux-arm64 aarch64
  linux_one linux-x64 x86_64
}

linux_tests() {
  need_docker
  local arch
  case "$(uname -m)" in arm64 | aarch64) arch=aarch64 ;; *) arch=x86_64 ;; esac
  say "Linux, the Rust tests ($arch)"
  docker buildx build --builder "$BUILDER" -f Dockerfile.linux --target tests --progress plain \
    --build-arg "RUST_TARGET=$arch-unknown-linux-musl" .
}

windows() {
  need_docker
  say 'Windows'
  docker buildx build --builder "$BUILDER" -f Dockerfile.windows --output type=local,dest=dist/win32-x64 .
}

mac_one() { # <system> <arch>
  say "macOS, $1"
  rustup target add "$2-apple-darwin"
  cargo build --release -p bigjson --target "$2-apple-darwin"
  keep "target/$2-apple-darwin/release/bigjson" "$1"
}

mac_intel() {
  [ "$(uname -s)" = Darwin ] || stop 'mac-intel needs a Mac'
  need_tools
  page
  mac_one darwin-x64 x86_64
}

# What `build` leaves out: the other kind of Mac, on a Mac, then Linux and Windows.
others() {
  case "$(here)" in
    darwin-arm64) mac_one darwin-x64 x86_64 ;;
    darwin-x64) mac_one darwin-arm64 aarch64 ;;
  esac
  linux_programs
  windows
}

programs() {
  say 'The programs'
  du -h dist/*/bigjson dist/*/bigjson.exe
  say 'To free the disk, and keep the programs: ./local.sh clean'
}

clean() {
  say 'Clean'
  rm -rf target web/dist web/node_modules
  if command -v docker >/dev/null; then
    if ! docker info >/dev/null 2>&1; then
      stop 'Docker is not running, so what it keeps for bigjson is still there. Start it and run this again.'
    fi
    if docker buildx inspect "$BUILDER" >/dev/null 2>&1; then docker buildx rm "$BUILDER"; fi
  fi
  say 'Done. The programs in dist/ are still there.'
}

case "${1:-help}" in
  build) build ;;
  build-all) need_docker; build; others; programs ;;
  test) run_tests ;;
  retest) run_failed_tests ;;
  linux) linux_programs; linux_tests ;;
  windows) windows ;;
  mac-intel) mac_intel ;;
  all) need_docker; run_tests; others; linux_tests; programs ;;
  clean) clean ;;
  help | -h | --help) usage ;;
  *) usage >&2; exit 2 ;;
esac
