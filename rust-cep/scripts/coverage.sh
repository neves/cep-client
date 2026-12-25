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

# Collect only the exact executables produced for this run (no stale binaries).
BINS_FILE="$OUT_DIR/bins.txt"
cargo test --offline --tests --no-run --message-format=json \
  | python3 -c '
import json, sys
seen = set()
for line in sys.stdin:
    try:
        msg = json.loads(line)
    except json.JSONDecodeError:
        continue
    if msg.get("reason") == "compiler-artifact" and msg.get("executable"):
        exe = msg["executable"]
        if exe not in seen:
            seen.add(exe)
            print(exe)
' > "$BINS_FILE"

cargo test --offline --tests

"$PROFDATA" merge -sparse "$OUT_DIR"/*.profraw -o "$OUT_DIR/coverage.profdata"

OBJECTS=()
while IFS= read -r bin; do
  [[ -n "$bin" && -x "$bin" ]] && OBJECTS+=("--object" "$bin")
done < "$BINS_FILE"
if [[ -x "$ROOT/target/debug/cep" ]]; then
  OBJECTS+=("--object" "$ROOT/target/debug/cep")
fi

IGNORE_REGEX='(/\.cargo/|/tmp/cargo-home/|rustc/|/tests/|build\.rs|examples/)'

"$COV" report \
  --instr-profile="$OUT_DIR/coverage.profdata" \
  --ignore-filename-regex="$IGNORE_REGEX" \
  "${OBJECTS[@]}"

"$COV" export --summary-only \
  --instr-profile="$OUT_DIR/coverage.profdata" \
  --ignore-filename-regex="$IGNORE_REGEX" \
  "${OBJECTS[@]}" \
  | python3 -c '
import json, sys

data = json.load(sys.stdin)["data"][0]
min_total_lines = 98.0
errors = []

total_lines = data["totals"]["lines"]["percent"]
if total_lines < min_total_lines:
    errors.append(f"TOTAL lines {total_lines:.2f}% < {min_total_lines:.2f}%")

for f in data["files"]:
    name = f["filename"]
    if "crates/cep-core/" in name:
        for metric in ("regions", "functions", "lines"):
            missed = f["summary"][metric]["count"] - f["summary"][metric]["covered"]
            if missed > 0:
                pct = f["summary"][metric]["percent"]
                errors.append(f"{name}: {metric} {pct:.2f}% ({missed} missed)")

if errors:
    print("Cobertura abaixo do mínimo exigido:", file=sys.stderr)
    for e in errors:
        print(f"  - {e}", file=sys.stderr)
    sys.exit(1)

print(f"Cobertura OK: cep-core 100.00%, total lines {total_lines:.2f}% (>= {min_total_lines:.2f}%)")
'
