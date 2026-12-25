#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if ! cargo audit --version >/dev/null 2>&1; then
  echo "cargo-audit não encontrado. Instale com:" >&2
  echo "  brew install cargo-audit" >&2
  echo "  # ou:" >&2
  echo "  cargo install --locked cargo-audit" >&2
  exit 1
fi

exec cargo audit --file Cargo.lock "$@"
