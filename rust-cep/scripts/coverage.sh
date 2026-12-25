#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${COVERAGE_DIR:-$ROOT/target/coverage}"
mkdir -p "$OUT_DIR"
rm -f "$OUT_DIR"/*.profraw "$OUT_DIR"/coverage.profdata

# Locate LLVM 23 tools (Apple xcrun llvm-profdata expects an older profraw version).
if [[ -n "${LLVM_BIN:-}" ]]; then
  BIN_DIR="$LLVM_BIN"
elif [[ -x /opt/homebrew/opt/llvm/bin/llvm-profdata ]]; then
  BIN_DIR="/opt/homebrew/opt/llvm/bin"
elif [[ -x /opt/homebrew/Cellar/llvm/23.1.6/bin/llvm-profdata ]]; then
  BIN_DIR="/opt/homebrew/Cellar/llvm/23.1.6/bin"
else
  BIN_DIR="$(dirname "$(command -v llvm-profdata)")"
fi

PROFDATA="$BIN_DIR/llvm-profdata"
COV="$BIN_DIR/llvm-cov"

export RUSTFLAGS="${RUSTFLAGS:-} -C instrument-coverage"
export LLVM_PROFILE_FILE="$OUT_DIR/coverage-%p-%m.profraw"

echo "Usando LLVM em: $BIN_DIR"
"$PROFDATA" --version | head -n 1

cd "$ROOT"
TEST_OUTPUT="$(cargo test --offline --no-run --message-format=short 2>&1 || true)"
cargo test --offline --tests

"$PROFDATA" merge -sparse "$OUT_DIR"/*.profraw -o "$OUT_DIR/coverage.profdata"

# Collect instrumented test binaries and the compiled `cep` binary
OBJECTS=()
while IFS= read -r bin; do
  [[ -n "$bin" && -x "$bin" ]] && OBJECTS+=("--object" "$bin")
done < <(
  find "$ROOT/target/debug/deps" "$ROOT/target/debug/build" -maxdepth 4 -type f -perm +111 \
    \( -name 'cep-*' -o -name 'cep_tests-*' -o -name 'server_tests-*' \) \
    ! -name '*.d' 2>/dev/null | sort -u
)
if [[ -x "$ROOT/target/debug/cep" ]]; then
  OBJECTS+=("--object" "$ROOT/target/debug/cep")
fi

"$COV" report \
  --instr-profile="$OUT_DIR/coverage.profdata" \
  --ignore-filename-regex='(/\.cargo/|/tmp/cargo-home/|rustc/|/tests/|build\.rs|examples/)' \
  "${OBJECTS[@]}"
