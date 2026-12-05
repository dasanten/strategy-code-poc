#!/usr/bin/env bash
# like waitquiet.sh, but ignores the nightly year run (its cargo test process lives for an hour)
need=${1:-30}; shift; quiet=0
while [ $quiet -lt $need ]; do
  n=$(powershell -NoProfile -Command "@(Get-CimInstance Win32_Process -Filter \"name='cargo.exe' or name='rustc.exe'\" | ? { \$_.CommandLine -notmatch 'nightly-year|npc_slow::game_year' }).Count" | tr -d '\r')
  if [ "$n" = "0" ]; then quiet=$((quiet+10)); else quiet=0; fi
  sleep 10
done
echo "quiet at $(date +%H:%M:%S)"; "$@"
