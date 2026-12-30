#!/usr/bin/env bash
set -euo pipefail

INTERVAL=2
PROCESS_NAME="pastepaw-rust"
DEFAULT_LOG_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/pastepaw-rust/mem-logs"
OUTPUT=""
SUMMARY_FILE=""
MAX_SAMPLES=0

usage() {
    cat <<'EOF'
Usage: monitor-memory.sh [options]

Continuously sample a process's total physical memory (VmRSS, VmHWM, PSS,
Intel i915 DRM resident system RAM, and PSS+GPU total) into a CSV file.

Options:
  -i, --interval <sec>     Sampling interval in seconds (default: 2)
  -o, --output <path>      CSV output path
                           (default: ~/.local/state/pastepaw-rust/mem-logs/pastepaw-mem-<timestamp>.csv)
  -p, --process <name>     Exact process name for pgrep -x (default: pastepaw-rust)
  -n, --samples <count>    Stop after <count> collected samples (default: 0 = unlimited)
  -s, --summary <csv>      Print summary statistics for an existing CSV file and exit
  -h, --help               Show this help message
EOF
}

print_summary() {
    local csv="$1"
    if [[ ! -f "$csv" ]]; then
        echo "error: summary file not found: $csv" >&2
        return 1
    fi
    awk -F, -v path="$csv" '
        NR == 1 { next }
        NF < 9 { next }
        {
            n++
            elapsed = $2
            rss = $4 + 0; hwm = $5 + 0; pss = $6 + 0; gpu = $7 + 0; tot = $8 + 0
            if (n == 1) {
                t0 = $1; e0 = elapsed
                sr = minr = maxr = rss
                sp = minp = maxp = pss
                sg = ming = maxg = gpu
                st = mint = maxt = tot
                maxhwm = hwm
            } else {
                if (rss < minr) minr = rss; if (rss > maxr) maxr = rss
                if (pss < minp) minp = pss; if (pss > maxp) maxp = pss
                if (gpu < ming) ming = gpu; if (gpu > maxg) maxg = gpu
                if (tot < mint) mint = tot; if (tot > maxt) maxt = tot
                if (hwm > maxhwm) maxhwm = hwm
            }
            t1 = $1; e1 = elapsed
            er = rss; ep = pss; eg = gpu; et = tot
        }
        END {
            printf "\n=== Memory Summary: %s ===\n", path
            if (n == 0) {
                print "Samples:    0 (no data collected)"
                exit 0
            }
            printf "Samples:    %d  (elapsed: %ds, %s -> %s)\n", n, e1 - e0, t0, t1
            printf "RSS (MiB):  start=%6.1f  min=%6.1f  max=%6.1f  end=%6.1f\n", sr, minr, maxr, er
            printf "PSS (MiB):  start=%6.1f  min=%6.1f  max=%6.1f  end=%6.1f\n", sp, minp, maxp, ep
            printf "GPU (MiB):  start=%6.1f  min=%6.1f  max=%6.1f  end=%6.1f\n", sg, ming, maxg, eg
            printf "Total(P+G): start=%6.1f  min=%6.1f  max=%6.1f  end=%6.1f\n", st, mint, maxt, et
            printf "HWM peak:   %6.1f MiB\n", maxhwm
        }
    ' "$csv"
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        -i|--interval)
            INTERVAL="${2:?missing value for $1}"
            shift 2
            ;;
        -o|--output)
            OUTPUT="${2:?missing value for $1}"
            shift 2
            ;;
        -p|--process)
            PROCESS_NAME="${2:?missing value for $1}"
            shift 2
            ;;
        -n|--samples)
            MAX_SAMPLES="${2:?missing value for $1}"
            shift 2
            ;;
        -s|--summary)
            SUMMARY_FILE="${2:?missing value for $1}"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

if [[ -n "$SUMMARY_FILE" ]]; then
    print_summary "$SUMMARY_FILE"
    exit 0
fi

if [[ ! "$INTERVAL" =~ ^[0-9]+(\.[0-9]+)?$ ]] || ! awk -v v="$INTERVAL" 'BEGIN{exit !(v > 0)}'; then
    echo "error: interval must be a positive number: $INTERVAL" >&2
    exit 2
fi

if [[ ! "$MAX_SAMPLES" =~ ^[0-9]+$ ]]; then
    echo "error: samples must be a non-negative integer: $MAX_SAMPLES" >&2
    exit 2
fi

if [[ -z "$OUTPUT" ]]; then
    OUTPUT="$DEFAULT_LOG_DIR/${PROCESS_NAME}-mem-$(date +%Y%m%d-%H%M%S).csv"
fi

mkdir -p "$(dirname "$OUTPUT")"
if [[ ! -s "$OUTPUT" ]]; then
    echo "timestamp,elapsed_s,pid,rss_mib,hwm_mib,pss_mib,gpu_mib,total_mib,threads" > "$OUTPUT"
fi

start_epoch="$(date +%s)"
last_pid=""
waiting=false
collected=0
summarized=false

finish() {
    if [[ "$summarized" == false ]]; then
        summarized=true
        print_summary "$OUTPUT"
    fi
}
trap 'finish; exit 0' INT TERM

echo "[monitor] process=$PROCESS_NAME interval=${INTERVAL}s output=$OUTPUT" >&2

read_gpu_mib() {
    local pid="$1"
    local out
    out="$(awk '
        FNR == 1 { cid = "" }
        /^drm-client-id:/ { cid = $2 }
        /^drm-resident-system0:/ {
            if (cid != "" && !seen[cid]++) {
                v = $2 + 0
                if ($3 == "MiB") v *= 1024
                else if ($3 == "GiB") v *= 1048576
                else if ($3 == "B") v /= 1024
                sum_kib += v
            }
        }
        END { printf "%.1f", sum_kib / 1024 }
    ' /proc/"$pid"/fdinfo/* 2>/dev/null || true)"
    out="$(printf '%s' "$out" | tail -n 1)"
    [[ -n "$out" ]] && printf '%s' "$out" || printf '0.0'
}

while true; do
    pid="$(pgrep -x "$PROCESS_NAME" 2>/dev/null | head -n 1 || true)"
    if [[ -z "$pid" || ! -r "/proc/$pid/status" ]]; then
        if [[ "$waiting" == false ]]; then
            echo "[monitor] waiting for '$PROCESS_NAME'..." >&2
            waiting=true
            last_pid=""
        fi
        sleep "$INTERVAL"
        continue
    fi

    if [[ "$pid" != "$last_pid" ]]; then
        exe="$(readlink -f "/proc/$pid/exe" 2>/dev/null || echo "unknown")"
        echo "[monitor] attached pid=$pid exe=$exe" >&2
        last_pid="$pid"
        waiting=false
    fi

    status_vals="$(awk '
        /^VmRSS:/   { rss = $2 }
        /^VmHWM:/   { hwm = $2 }
        /^Threads:/ { thr = $2 }
        END {
            if (rss != "" && hwm != "" && thr != "")
                printf "%.1f %.1f %d", rss / 1024, hwm / 1024, thr
        }
    ' "/proc/$pid/status" 2>/dev/null || true)"

    pss="$(awk '/^Pss:/{printf "%.1f", $2 / 1024}' "/proc/$pid/smaps_rollup" 2>/dev/null || true)"
    if [[ -z "$status_vals" || -z "$pss" ]]; then
        sleep "$INTERVAL"
        continue
    fi

    read -r rss hwm threads <<< "$status_vals"
    gpu="$(read_gpu_mib "$pid")"
    [[ -n "$gpu" ]] || gpu="0.0"
    total="$(awk -v p="$pss" -v g="$gpu" 'BEGIN{printf "%.1f", p + g}')"
    ts="$(date --iso-8601=seconds)"
    elapsed="$(( $(date +%s) - start_epoch ))"

    row="${ts},${elapsed},${pid},${rss},${hwm},${pss},${gpu},${total},${threads}"
    echo "$row" >> "$OUTPUT"
    echo "$row"
    collected=$((collected + 1))

    if [[ "$MAX_SAMPLES" -gt 0 && "$collected" -ge "$MAX_SAMPLES" ]]; then
        finish
        exit 0
    fi

    sleep "$INTERVAL"
done
