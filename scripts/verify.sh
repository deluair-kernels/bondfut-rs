#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -d .github/workflows ]] && [[ -n "$(find .github/workflows \( -iname '*.yml' -o -iname '*.yaml' \) -print -quit)" ]]; then
  echo "Hosted workflows prohibited" >&2
  exit 1
fi
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  if git ls-files | grep -E '(^|/)(\.status|\.prompt\.txt|\.runner\.sh|\.run\.log|\.events\.jsonl|\.last\.md|[^/]*\.DONE)$|^\.github/workflows/.*\.ya?ml$'; then
    exit 1
  fi
fi
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --release
cargo build --release --bins
[[ "$(target/release/bondfut factor ZF 2024-03-01 2028-05-31 0.03625)" == "0.9135000" ]]
[[ "$(target/release/bondfut basis 2004-08-25 2004-09-10 360 96.30 0.5342465753424658 0.6986301369863014 0.849220 113.31 0.021 | tail -1)" == "0.0748818000,0.0740049315,0.0008768685,0.0207962545,96.9237483370" ]]
clang -O3 -ffp-contract=off -Wall -Wextra -Werror benchmarks/reference.c -o target/reference
export UV_CACHE_DIR="${UV_CACHE_DIR:-$PWD/target/uv-cache}"
uv run --no-project --python 3.12 --with scipy --with numpy benchmarks/check.py
