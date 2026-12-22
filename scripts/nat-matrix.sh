#!/usr/bin/env bash
# The NAT test matrix (there is no CI; run it before a release that touches
# networking): two real clients and the real server, each client behind an
# emulated NAT (warpzone_core::natsim) — every pair of full-cone, restricted,
# port-restricted and symmetric NAT over IPv4, IPv6 stateful firewalls,
# dual-stack, IPv4-only meets IPv6-only, late STUN, and the relay fallback.
# Runs as a normal user (no namespaces, no nftables). Needs ::1 and 127/8 on lo.
# Usage: scripts/nat-matrix.sh [test-name-filter]
set -euo pipefail
cd "$(dirname "$0")/.."
. tools/env.sh
out=$(mktemp)
trap 'rm -f "$out"' EXIT
status=0
cargo test -p warpzone-server --test nat_matrix -- --nocapture --test-threads 8 "$@" >"$out" 2>&1 || status=$?
printf "%-56s %s\n" case path
grep -h '^NAT-MATRIX ' "$out" | sed 's/^NAT-MATRIX //' | sort
grep -E '^test result|panicked|FAILED' "$out" || true
exit $status
