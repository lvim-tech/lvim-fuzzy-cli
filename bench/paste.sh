#!/bin/bash
# PASTE: 1500 characters sent at once into the query: time until it settles, CPU ticks and write syscalls.   BIN_DIR=... bench/paste.sh
# The measuring scripts run the tool in an isolated tmux (its own server socket) with the home and XDG directories in a throwaway
# directory, so nothing of the user's is read or written. BIN_DIR is the directory with the built binaries (default: ./target/release).
here=$(cd "$(dirname "$0")/.." && pwd)
B=${BIN_DIR:-$here/target/release}
S=${BENCH_DIR:-${TMPDIR:-/tmp}/lvim-bench-$$}
mkdir -p "$S"/home "$S"/cfg/lvim-plugins "$S"/state "$S"/data "$S"/cache "$S"/run "$S"/work; chmod 700 "$S"/run
export HOME=$S/home XDG_CONFIG_HOME=$S/cfg XDG_STATE_HOME=$S/state XDG_DATA_HOME=$S/data XDG_CACHE_HOME=$S/cache XDG_RUNTIME_DIR=$S/run
unset TMUX TMUX_PANE ZELLIJ NVIM NVIM_APPNAME
export PATH=$B:$PATH
T="tmux -S $S/tmux.sock -f /dev/null"
$T kill-server 2>/dev/null
seq 1 200000 > "$S/big.txt"
$T new-session -d -s p1 -x 120 -y 40 -c "$S/work" "lvim-fuzzy-cli < $S/big.txt"
sleep 2
p=""; for pp in /proc/[0-9]*; do [ "$(readlink $pp/exe 2>/dev/null)" = "$B/lvim-fuzzy-cli" ] && p=${pp#/proc/}; done
[ -z "$p" ] && { echo "lvim-fuzzy-cli not found in $B"; $T kill-server; exit 1; }
txt=$(head -c 1500 /dev/zero | tr '\0' 'a')
a=$(awk '{print $14+$15}' /proc/$p/stat); w1=$(awk '/^syscw/{print $2}' /proc/$p/io)
s=$(date +%s%N); last=""
$T send-keys -t p1 -l "$txt"
for i in $(seq 1 200); do sleep 0.05; c=$(awk '{print $14+$15}' /proc/$p/stat); [ "$c" = "$last" ] && [ $i -gt 6 ] && break; last=$c; done
e=$(date +%s%N); b=$(awk '{print $14+$15}' /proc/$p/stat); w2=$(awk '/^syscw/{print $2}' /proc/$p/io)
echo "paste 1500 chars: settled after ~$(( (e-s)/1000000 )) ms; cpu ticks=$((b-a)); write syscalls=$((w2-w1))"
$T kill-server
