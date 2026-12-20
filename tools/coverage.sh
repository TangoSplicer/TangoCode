#!/bin/sh
# Measure core line coverage with LLVM source-based coverage.
# Needs llvm-profdata + llvm-cov on PATH (or LLVM_SUFFIX=-23).
# No new dependency: rustc instrument-coverage + system LLVM.
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
SUF="${LLVM_SUFFIX:-}"
WORK="${TMPDIR:-/tmp}/tangocode-coverage"
rm -rf "$WORK"
mkdir -p "$WORK/prof"
RUSTFLAGS="-C instrument-coverage" \
LLVM_PROFILE_FILE="$WORK/prof/%p-%m.profraw" \
CARGO_TARGET_DIR="$WORK/target" \
  cargo test --all-targets --quiet
"llvm-profdata$SUF" merge -sparse "$WORK"/prof/*.profraw \
  -o "$WORK/merged.profdata"
BINS=$(find "$WORK/target/debug/build" -path '*/out/*' -type f -executable | sort)
ARGS=""
for b in $BINS; do
  if [ -z "$ARGS" ]; then ARGS="$b"; else ARGS="$ARGS -object $b"; fi
done
# shellcheck disable=SC2086
"llvm-cov$SUF" report $ARGS -instr-profile="$WORK/merged.profdata" \
  -ignore-filename-regex='\.cargo|rustc'
