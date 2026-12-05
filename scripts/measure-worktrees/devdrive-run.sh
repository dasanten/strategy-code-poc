#!/usr/bin/env bash
# T128.4 (#1707): one run of T128.1's (a) fresh, age, (b) reuse and (c) edit, on C: and on the Dev
# Drive V: side by side, each phase on one drive right after the other, after 30 s with no build.
# Usage (from this folder on C:): bash devdrive-run.sh <n> <c|v: which drive goes first>
# Needs the clone V:/csp/repo on this branch and the caches copied to V:/csp (see #1707).
set -u
C=$(cd "$(dirname "$0")" && pwd)
V=V:/csp/repo/scripts/measure-worktrees
n=$1; first=${2:-c}
export TIP=${TIP:-07979e68} OLD=${OLD:-e290d85e}
c() { TAG=m1707-c LOG=V:/csp/logs/c bash "$C/measure.sh" "$@"; }
v() { TAG=m1707-v LOG=V:/csp/logs/v bash "$C/devdrive-env.sh" bash "$V/measure.sh" "$@"; }
if [ "$first" = c ]; then order="c v"; else order="v c"; fi
for ph in fresh age reuse edit; do
  for s in $order; do bash "$C/waitbuild.sh" 30 true; $s $ph "$n"; done
done
