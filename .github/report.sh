#!/usr/bin/env bash
# Puts the tail of a failed step's log into one GitHub error annotation.
# Downloading job logs goes through a host that is not reachable from every
# API client, so without this a CI failure would be unreadable from outside
# the runner. Exits quietly when there is no log to report.
set -euo pipefail
log=${1:?log file}
title=${2:?step name}
[ -s "$log" ] || exit 0
body=$(tail -c 6000 "$log" | tr -d '\r' | awk '{ gsub(/%/,"%25"); printf "%s%%0A", $0 }')
printf '::error title=%s::%s\n' "$title" "$body"
