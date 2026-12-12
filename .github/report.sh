#!/usr/bin/env bash
# Publishes the meaningful part of a failed step's log as one GitHub
# annotation. Job-log downloads are unreachable from most API clients, so
# without this a CI failure cannot be read from outside the runner.
# Usage: report.sh <log> <title> [error|notice]
set -euo pipefail
log=${1:?log file}
title=${2:?step name}
level=${3:-error}
[ -s "$log" ] || exit 0

clean=$(mktemp)
body=$(mktemp)
trap 'rm -f "$clean" "$body"' EXIT
sed 's/\x1b\[[0-9;]*m//g' "$log" | tr -d '\r' > "$clean"

# Start a little before the first error so context survives (cargo-audit
# prints its whole report above the final "error:" line), then drop cargo's
# per-crate progress noise, which otherwise crowds the errors out.
n=$(grep -n -m1 -E '^error(\[|:)' "$clean" | cut -d: -f1 || true)
lines=$(wc -l < "$clean")
if [ -n "$n" ]; then
  start=$((n > 30 ? n - 30 : 1))
else
  start=$((lines > 40 ? lines - 40 : 1))
fi
tail -n +"$start" "$clean" |
  grep -v -E '^[[:space:]]*(Compiling|Checking|Downloading|Downloaded|Fresh|Locked)[[:space:]]' \
  >"$body" || true
[ -s "$body" ] || tail -n 40 "$clean" >"$body"

# GitHub truncates long annotation messages, so keep the head where errors are.
text=$(cat "$body")
if [ ${#text} -gt 3600 ]; then
  text="${text:0:3400}"$'\n'"… (truncated; the full log is in the job log)"
fi
enc=$(printf '%s' "$text" | awk '{ gsub(/%/,"%25"); printf "%s%%0A", $0 }')
printf '::%s title=%s::%s\n' "$level" "$title" "$enc"
