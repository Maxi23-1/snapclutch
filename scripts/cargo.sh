#!/bin/bash
# Local helper: one build at a time on a shared computer, with few threads and low priority.
# Usage: bash scripts/cargo.sh <cargo arguments>, or: bash scripts/cargo.sh raw <any program that builds>
LOCK=/tmp/snapclutch-cargo.lock
# First come, first served: everybody takes a ticket and waits for the older ones that are still alive.
QUEUE=/tmp/snapclutch-queue
mkdir -p "$QUEUE"
TICKET="$QUEUE/$(date +%s%N)-$$"
touch "$TICKET"
trap 'rm -f "$TICKET"' EXIT
trap 'exit 143' INT TERM
first() {
  local ticket
  for ticket in "$QUEUE"/*; do
    [ "$ticket" = "$TICKET" ] && return 0
    kill -0 "${ticket##*-}" 2>/dev/null && return 1
    rm -f "$ticket"
  done
}
until first && mkdir "$LOCK" 2>/dev/null; do
  owner=$(cat "$LOCK/pid" 2>/dev/null)
  if [ -n "$owner" ] && ! kill -0 "$owner" 2>/dev/null; then rm -rf "$LOCK"; continue; fi
  sleep 2
done
echo $$ > "$LOCK/pid"
trap 'rm -rf "$LOCK"; rm -f "$TICKET"' EXIT
# Low priority, and wait up to a minute while memory is short: other projects build on this computer too.
[ -r /proc/$$/winpid ] && powershell -NoProfile -Command "
  (Get-Process -Id $(cat /proc/$$/winpid)).PriorityClass = 'BelowNormal'
  for (\$i = 0; \$i -lt 12 -and (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory -lt 1200000; \$i++) { Start-Sleep 5 }"
export PATH="$HOME/.cargo/bin:$(cygpath "$LOCALAPPDATA")/Temp/yd-cmake/cmake/data/bin:$PATH"
export CARGO_TARGET_DIR="${SNAPCLUTCH_TARGET:-$(cygpath -m "$LOCALAPPDATA")/snapclutch-target}"
export CARGO_BUILD_JOBS="${SNAPCLUTCH_JOBS:-5}" CMAKE_BUILD_PARALLEL_LEVEL=4 CARGO_TERM_COLOR=never CARGO_TERM_PROGRESS_WHEN=never CARGO_INCREMENTAL=0
if [ "$1" = raw ]; then shift; "$@"; else cargo "$@"; fi
