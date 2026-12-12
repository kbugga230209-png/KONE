#!/usr/bin/env bash
# Publishes the meaningful part of a failed step's log as one or more GitHub
# annotations. Job-log downloads are unreachable from most API clients, so
# without this a CI failure cannot be read from outside the runner.
# Usage: report.sh <log> <title> [error|notice]
#   error  - diagnostics of a failed step: from just before the first "error"
#            line, progress noise removed, head kept if GitHub would truncate.
#   notice - the whole file (e.g. a lockfile diff), chunked so nothing is lost.
set -euo pipefail
log=${1:?log file}
title=${2:?step name}
level=${3:-error}
[ -s "$log" ] || exit 0

clean=$(mktemp)
body=$(mktemp)
trap 'rm -f "$clean" "$body"' EXIT
sed 's/\x1b\[[0-9;]*m//g' "$log" | tr -d '\r' >"$clean"

if [ "$level" = notice ]; then
  start=1
else
  n=$(grep -n -m1 -E '^error(\[|:)' "$clean" | cut -d: -f1 || true)
  lines=$(wc -l <"$clean")
  if [ -n "$n" ]; then
    start=$((n > 30 ? n - 30 : 1))
  else
    start=$((lines > 40 ? lines - 40 : 1))
  fi
fi
tail -n +"$start" "$clean" |
  grep -v -E '^[[:space:]]*(Compiling|Checking|Downloading|Downloaded|Fresh|Locked)[[:space:]]' \
  >"$body" || true
[ -s "$body" ] || tail -n 40 "$clean" >"$body"
text=$(cat "$body")

if [ "$level" != notice ] && [ ${#text} -gt 3600 ]; then
  text="${text:0:3400}"$'\n'"… (truncated; the full log is in the job log)"
fi

# Workflow-command annotations get truncated by GitHub when too long, so a
# large notice is emitted as several annotations instead of one. Chunks break
# on line boundaries: each annotation is self-terminating, so joining the
# decoded chunks must reproduce the original bytes exactly.
chunks=0
while [ -n "$text" ] && [ "$chunks" -lt 10 ]; do
  if [ ${#text} -le 3000 ]; then
    chunk=$text
    text=""
  else
    head_part=${text:0:3000}
    if [[ $head_part == *$'\n'* ]]; then
      chunk=${head_part%$'\n'*}
      text=${text:${#chunk} + 1}
    else
      chunk=$head_part
      text=${text:3000}
    fi
  fi
  chunks=$((chunks + 1))
  enc=$(printf '%s' "$chunk" | awk '{ gsub(/%/,"%25"); printf "%s%%0A", $0 }')
  printf '::%s title=%s::%s\n' "$level" "$title" "$enc"
done
