#!/usr/bin/env bash
# Start the desktop app under an X server (e.g. xvfb-run, which only has
# software Vulkan) and check that its window shows content, not a blank or
# black surface. Keeps the screenshot and the app's log in $RENDER_OUT_DIR
# (default: ./render-check) for the CI artifact.
#
# Usage: check-desktop-render.sh <command that starts the desktop app> [args]
set -euo pipefail
out=${RENDER_OUT_DIR:-render-check}
mkdir -p "$out"
out=$(cd "$out" && pwd)
tmp=$(mktemp -d)
cleanup() {
    if [[ -n "${pid:-}" ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
    rm -rf -- "$tmp"
}
trap cleanup EXIT
export XDG_RUNTIME_DIR="$tmp" SVELPIX_CONFIG_DIR="$tmp/settings" SVELPIX_LOG=info

"$@" >"$out/app.log" 2>&1 &
pid=$!
if ! timeout 60 xdotool search --sync --onlyvisible --name . >/dev/null; then
    echo "No window appeared"; cat "$out/app.log"; exit 1
fi
sleep 5 # let the first frames land
kill -0 "$pid" || { echo "The app exited"; cat "$out/app.log"; exit 1; }
import -window root "$out/screenshot.png"
colors=$(convert "$out/screenshot.png" -format '%k' info:)
echo "Screenshot: $colors distinct colors"
echo "--- app log (SVELPIX_LOG=info)"
cat "$out/app.log"
# A drawn window has text, icons and anti-aliasing: hundreds of colors.
if [ "$colors" -lt 32 ]; then
    echo "ERROR: the window looks empty ($colors colors); see $out/screenshot.png"
    exit 1
fi
