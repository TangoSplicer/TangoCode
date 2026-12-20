#!/bin/sh
# Measure core line/region coverage with LLVM source-based
# coverage, and optionally gate it against the recorded
# baseline (tools/coverage-baseline.txt).
#
#   sh tools/coverage.sh           report only
#   sh tools/coverage.sh --check   report, then fail if any
#                                  file or the total dropped
#                                  below its baseline floor
#
# Needs llvm-profdata + llvm-cov: found via $LLVM_PROFDATA/
# $LLVM_COV, $LLVM_SUFFIX (e.g. -23), PATH, the rustc
# sysroot (the llvm-tools-preview component CI installs),
# or /usr/lib/llvm-*/bin. No new dependency: rustc
# instrument-coverage + LLVM. Branch coverage needs a
# nightly rustc (-Z coverage-options=branch), so on stable
# the Branches column is empty and the gate uses lines and
# regions. Test files under tests/ are excluded; inline
# #[cfg(test)] code inside each lib.rs is not separable
# this way and is counted, so production-only coverage is
# lower than these figures (docs/coverage.md).
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
CHECK=0
if [ "${1:-}" = "--check" ]; then
  CHECK=1
elif [ -n "${1:-}" ]; then
  echo "usage: sh tools/coverage.sh [--check]" >&2
  exit 2
fi

find_llvm_tool() {
  # $1 = tool name, $2 = explicit override (may be empty)
  if [ -n "$2" ]; then
    echo "$2"
    return
  fi
  if command -v "$1${LLVM_SUFFIX:-}" >/dev/null 2>&1; then
    command -v "$1${LLVM_SUFFIX:-}"
    return
  fi
  if command -v "$1" >/dev/null 2>&1; then
    command -v "$1"
    return
  fi
  sysroot=$(rustc --print sysroot 2>/dev/null || true)
  host=$(rustc -vV 2>/dev/null | sed -n 's/^host: //p')
  if [ -n "$sysroot" ] && [ -n "$host" ] && [ -x "$sysroot/lib/rustlib/$host/bin/$1" ]; then
    echo "$sysroot/lib/rustlib/$host/bin/$1"
    return
  fi
  for candidate in /usr/lib/llvm-*/bin/"$1"; do
    if [ -x "$candidate" ]; then
      echo "$candidate"
    fi
  done | sort -V | tail -n 1
}

PROFDATA=$(find_llvm_tool llvm-profdata "${LLVM_PROFDATA:-}")
COV=$(find_llvm_tool llvm-cov "${LLVM_COV:-}")
if [ -z "$PROFDATA" ] || [ -z "$COV" ]; then
  echo "llvm-profdata/llvm-cov not found: install LLVM or the" >&2
  echo "rustup llvm-tools-preview component, or set" >&2
  echo "LLVM_PROFDATA/LLVM_COV (docs/coverage.md)" >&2
  exit 2
fi
echo "coverage tools: $PROFDATA, $COV"

WORK="${TMPDIR:-/tmp}/tangocode-coverage"
rm -rf "$WORK"
mkdir -p "$WORK/prof"
RUSTFLAGS="-C instrument-coverage" \
LLVM_PROFILE_FILE="$WORK/prof/%p-%m.profraw" \
CARGO_TARGET_DIR="$WORK/target" \
  cargo test --all-targets --quiet
"$PROFDATA" merge -sparse "$WORK"/prof/*.profraw \
  -o "$WORK/merged.profdata"
BINS=$(find "$WORK/target/debug" \( -path '*/build/*/out/*' -o -path '*/deps/*' \) \
  -type f -executable ! -name '*.d' ! -name '*.rlib' ! -name '*.so' | sort)
ARGS=""
for b in $BINS; do
  if [ -z "$ARGS" ]; then ARGS="$b"; else ARGS="$ARGS -object $b"; fi
done
# shellcheck disable=SC2086
"$COV" report $ARGS -instr-profile="$WORK/merged.profdata" \
  -ignore-filename-regex='\.cargo|rustc|/tests/' | tee "$WORK/report.txt"

if [ "$CHECK" -eq 1 ]; then
  # Baseline rows: <filename> <line-floor-%> <region-floor-%>.
  # llvm-cov columns: Filename Regions Missed Cover
  # Functions Missed Executed Lines Missed Cover ...
  awk '
    FNR == NR {
      if ($1 ~ /^#/ || NF < 3) next
      line_floor[$1] = $2; region_floor[$1] = $3; order[++count] = $1
      next
    }
    {
      name = $1
      if (name in line_floor) {
        region = $4; sub(/%/, "", region)
        line = $10; sub(/%/, "", line)
        seen[name] = 1
        if (line + 0 < line_floor[name] || region + 0 < region_floor[name]) {
          printf "FAIL %s: lines %s%% (floor %s%%), regions %s%% (floor %s%%)\n", \
            name, line, line_floor[name], region, region_floor[name]
          failed = 1
        } else {
          printf "ok   %s: lines %s%% (floor %s%%), regions %s%% (floor %s%%)\n", \
            name, line, line_floor[name], region, region_floor[name]
        }
      }
    }
    END {
      for (i = 1; i <= count; i++) {
        if (!(order[i] in seen)) {
          printf "FAIL %s: missing from coverage report\n", order[i]
          failed = 1
        }
      }
      if (failed) {
        print "coverage gate FAILED: coverage dropped below the recorded baseline"
        print "if this is a deliberate, measured change, update"
        print "tools/coverage-baseline.txt and docs/coverage.md together"
        exit 1
      }
      print "coverage gate passed"
    }
  ' tools/coverage-baseline.txt "$WORK/report.txt"
fi
