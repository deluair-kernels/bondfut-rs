#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -d .github/workflows ]] && [[ -n "$(find .github/workflows \( -iname '*.yml' -o -iname '*.yaml' \) -print -quit)" ]]; then
  echo "Hosted workflows prohibited" >&2
  exit 1
fi
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  if git ls-files | grep -Ei '(^|/)(\.status|\.prompt\.txt|\.runner\.sh|\.events\.jsonl|\.last\.md|[^/]*\.(DONE|log|dta)|target/.*|__pycache__/.*)$|^\.github/workflows/.*\.ya?ml$'; then
    exit 1
  fi
  git diff --check
fi
export RUSTFLAGS="-C target-cpu=native"
export CFLAGS="-O3 -mcpu=native -ffp-contract=off -pthread"
if [[ "$(uname -m)" == x86_64 ]]; then
  export CFLAGS="-O3 -march=native -ffp-contract=off -pthread"
fi
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release --bins
[[ "$(target/release/bondfut factor ZF 2024-03-01 2028-05-31 0.03625)" == "0.9135000" ]]
[[ "$(target/release/bondfut basis 2004-08-25 2004-09-10 360 96.30 0.5342465753424658 0.6986301369863014 0.849220 113.31 0.021 | tail -1)" == "0.0748818000,0.0740049315,0.0008768685,0.0207962545,96.9237483370" ]]
target/release/bondfut options examples/exercise.json
clang $CFLAGS -Wall -Wextra -Werror benchmarks/reference.c -o target/reference
python=/tmp/sota-venv/bin/python
[[ -x "$python" ]] || python=python3
"$python" benchmarks/check.py
"$python" benchmarks/snapshot.py "$@"
