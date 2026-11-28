#!/bin/sh
# STARTUP: the time of `lvim-fuzzy-cli --version` (everything before the first frame that does not need a terminal).
#   BIN_DIR=... bench/startup.sh
here=$(cd "$(dirname "$0")/.." && pwd)
B=${BIN_DIR:-$here/target/release}
if command -v hyperfine >/dev/null 2>&1; then
    hyperfine -N --warmup 2 "$B/lvim-fuzzy-cli --version"
else
    i=0; s=$(date +%s%N)
    while [ $i -lt 50 ]; do "$B/lvim-fuzzy-cli" --version >/dev/null; i=$((i + 1)); done
    e=$(date +%s%N); echo "lvim-fuzzy-cli --version: $(( (e - s) / 50000 )) us (mean of 50; install hyperfine for the full figures)"
fi
