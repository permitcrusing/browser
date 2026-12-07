#!/usr/bin/env bash
set -euo pipefail

browser=$1
destination=$2
workspace=$(mktemp -d)
pid=
cleanup() {
  if [[ -n $pid ]]; then kill "$pid" 2>/dev/null || true; fi
  rm -r -- "$workspace"
}
trap cleanup EXIT

for theme in light dark; do
  export XDG_DATA_HOME="$workspace/$theme"
  profile="$XDG_DATA_HOME/ROUTE Browser/profiles/profile-default"
  mkdir -p "$profile"
  printf '%s' "$theme" > "$profile/appearance"
  "$browser" &
  pid=$!
  window=$(timeout 15s xdotool search --sync --onlyvisible --pid "$pid" --name 'ROUTE Browser' | head -n 1)
  sleep 1
  import -window "$window" "$workspace/$theme.png"
  kill "$pid"
  wait "$pid" || true
  pid=
done

convert "$workspace/light.png" "$workspace/dark.png" +append -strip "$destination"
base64 -w 4000 "$destination" | sed 's/^/ROUTE_PREVIEW_PNG=/'
