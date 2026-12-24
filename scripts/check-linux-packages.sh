#!/usr/bin/env bash
# Run in a disposable build environment with an X server, e.g. xvfb-run.
set -euo pipefail
cd "$1"
sha256sum -c ./*.sha256
rpm -K ./*.rpm
pacman -Qip ./*.pkg.tar.zst
dpkg-deb --info ./*.deb
images=( "$PWD"/*.AppImage )
test "${#images[@]}" = 1
image="${images[0]}"
# Update information for AppImageUpdate: its pattern must find our .zsync.
IFS='|' read -r transport _ _ release pattern <<< "$("$image" --appimage-updateinformation)"
test "$transport|$release" = 'gh-releases-zsync|latest'
# shellcheck disable=SC2053 # the pattern is a glob on purpose.
[[ "$(basename "$image").zsync" == $pattern ]]
grep -aqxF "URL: $(basename "$image")" "$image.zsync"
tmp=$(mktemp -d)
cleanup() {
    if [[ -n "${pid:-}" ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" || true
    fi
    rm -rf -- "$tmp"
}
trap cleanup EXIT
export XDG_RUNTIME_DIR="$tmp" SVELPIX_CONFIG_DIR="$tmp/settings"
cd "$tmp"
"$image" --appimage-extract >/dev/null
desktop=(squashfs-root/*.desktop)
app_id=$(basename "${desktop[0]}" .desktop)
binary=$(awk -F '[= ]' '/^Exec=/ {print $2}' "${desktop[0]}")
"squashfs-root/usr/bin/${binary%-desktop}" --version
"$image" --appimage-extract-and-run &
pid=$!
timeout 60 xdotool search --sync --onlyvisible --class "$app_id" getwindowgeometry
timeout 15 "$image" --appimage-extract-and-run "sample photo.jpg"
kill -0 "$pid"
test "$(xdotool search --onlyvisible --class "$app_id" | wc -l)" = 1
