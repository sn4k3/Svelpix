#!/usr/bin/env bash
# Installs Svelpix on Linux or macOS from GitHub releases.
#
#   bash -c "$(curl -fsSL https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/install.sh)"
#   bash -c "$(curl -fsSL https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/install.sh)" -- 0.1.0
#
# Linux: the native package for this distribution (deb, rpm or Arch), or the
# AppImage in ~/Applications when there is none. macOS: the app from the DMG
# into /Applications. Every download is checked against the SHA-256 file
# published with the release before it is used.
#
# The identity constants below must match branding.toml
# (scripts/check-branding.ps1 checks them).
set -euo pipefail

# Identity (keep in sync with branding.toml).
REPOSITORY='sn4k3/Svelpix'
APPLICATION_NAME='Svelpix'
APPLICATION_SLUG='svelpix'

DESKTOP_EXECUTABLE="${APPLICATION_SLUG}-desktop"
API="https://api.github.com/repos/${REPOSITORY}"
USER_AGENT="${APPLICATION_SLUG}-install-script"

show_header() {
  printf '\n============================================================\n'
  printf ' %s installer\n' "$APPLICATION_NAME"
  printf '============================================================\n'
}

show_help() {
  local name="${0##*/}"
  [ "$name" = 'bash' ] && name='install.sh'
  show_header
  printf 'Usage:\n'
  printf '  %s [install] [latest|VERSION]\n' "$name"
  printf '  %s --version VERSION\n' "$name"
  printf '  %s --appimage [VERSION]\n' "$name"
  printf '  %s --list\n' "$name"
  printf '  %s --list-changelog [LIMIT]\n' "$name"
  printf '  %s help\n\n' "$name"
  printf 'Commands and options:\n'
  printf '  install [VERSION]         Install, upgrade or downgrade to the latest or given version.\n'
  printf '  -v, --version VERSION     Pick a release, including an older one (for example 0.1.0).\n'
  printf '  --appimage                Linux: install the AppImage even if a native package fits.\n'
  printf '  -l, --list                Show the published versions.\n'
  printf '  --list-changelog [LIMIT]  Show the release notes (default: 20 versions).\n'
  printf '  -h, --help                Show this help.\n\n'
  printf 'Settings, history and backups are never touched.\n'
}

fail() {
  printf 'Error: %s\n' "$*" >&2
  exit 1
}

command_exists() {
  command -v "$1" >/dev/null 2>&1
}

fetch() {
  # fetch URL [OUTPUT]: to stdout, or to OUTPUT.
  local url="$1" output="${2:-}"
  if command_exists curl; then
    if [ -n "$output" ]; then
      curl -fL --retry 3 --proto '=https' -A "$USER_AGENT" -o "$output" "$url"
    else
      curl -fsSL --retry 3 --proto '=https' -A "$USER_AGENT" \
        -H 'Accept: application/vnd.github+json' "$url"
    fi
  elif command_exists wget; then
    if [ -n "$output" ]; then
      wget -q --https-only -U "$USER_AGENT" -t 3 -O "$output" "$url"
    else
      wget -qO- --https-only -U "$USER_AGENT" --header='Accept: application/vnd.github+json' "$url"
    fi
  else
    fail 'curl or wget is required.'
  fi
}

sha256_of() {
  if command_exists sha256sum; then
    sha256sum "$1" | awk '{print $1}'
  elif command_exists shasum; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    fail 'sha256sum or shasum is required to verify the download.'
  fi
}

run_elevated() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  elif command_exists sudo; then
    sudo "$@"
  else
    fail "this step needs root: run it as root or install sudo."
  fi
}

# Release JSON helper: every value of a string field, compact or pretty JSON.
# The fields read here (tag names, asset URLs) never contain quotes.
json_string() {
  { grep -o "\"$1\"[[:space:]]*:[[:space:]]*\"[^\"]*\"" || true; } | sed 's/.*:[[:space:]]*"\(.*\)"$/\1/'
}

release_tags() {
  local page=1 json tags
  while :; do
    json="$(fetch "${API}/releases?per_page=100&page=${page}")" ||
      fail "could not list the releases of ${REPOSITORY}."
    tags="$(printf '%s\n' "$json" | json_string tag_name)"
    [ -n "$tags" ] || break
    printf '%s\n' "$tags"
    [ "$(printf '%s\n' "$tags" | wc -l)" -eq 100 ] || break
    page=$((page + 1))
  done
}

list_versions() {
  local tags
  tags="$(release_tags)"
  [ -n "$tags" ] || fail "no published release found in ${REPOSITORY}."
  printf 'Available versions of %s:\n' "$APPLICATION_NAME"
  printf '%s\n' "$tags" | sed 's/^[vV]/  /'
}

list_changelog() {
  local limit="$1" json
  json="$(fetch "${API}/releases?per_page=$((limit > 100 ? 100 : limit))")" ||
    fail "could not list the releases of ${REPOSITORY}."
  if command_exists python3; then
    printf '%s' "$json" | python3 -c '
import json, sys
for release in json.load(sys.stdin)[: int(sys.argv[1])]:
    if release.get("draft"):
        continue
    tag = (release.get("tag_name") or "").lstrip("vV")
    body = release.get("body") or "No release notes."
    print("\n# " + tag + "\n\n" + body)
' "$limit"
  elif command_exists jq; then
    printf '%s' "$json" | jq -r --argjson n "$limit" \
      '.[0:$n][] | select(.draft | not) | "\n# \(.tag_name | sub("^[vV]"; ""))\n\n\(.body // "No release notes.")"'
  else
    fail 'python3 or jq is required to show the release notes.'
  fi
}

detect_linux_package() {
  local ids=''
  if [ -r /etc/os-release ]; then
    ids="$(awk -F= '/^(ID|ID_LIKE)=/ { gsub(/"/, "", $2); printf "%s ", tolower($2) }' /etc/os-release)"
  fi
  case "$ids" in
    *debian*|*ubuntu*) command_exists dpkg && { echo deb; return; } ;;
    *fedora*|*rhel*|*centos*|*suse*) command_exists rpm && { echo rpm; return; } ;;
    *arch*) command_exists pacman && { echo arch; return; } ;;
  esac
  if command_exists apt-get; then echo deb
  elif command_exists dnf || command_exists zypper; then echo rpm
  elif command_exists pacman; then echo arch
  else echo appimage
  fi
}

stop_running_app() {
  if command_exists pgrep && pgrep -x "$DESKTOP_EXECUTABLE" >/dev/null 2>&1; then
    printf 'Closing %s (unfinished queue items are restored on the next start)...\n' "$APPLICATION_NAME"
    pkill -TERM -x "$DESKTOP_EXECUTABLE" 2>/dev/null || true
    sleep 2
  fi
}

# --- arguments ---------------------------------------------------------------
ACTION='install'
VERSION='latest'
CHANGELOG_LIMIT=20
FORCE_APPIMAGE='false'
while [ "$#" -gt 0 ]; do
  case "$1" in
    help|-h|--help) show_help; exit 0 ;;
    list|-l|--list) ACTION='list' ;;
    list-changelog|--list-changelog)
      ACTION='changelog'
      if [ "$#" -gt 1 ] && [[ "$2" =~ ^[0-9]+$ ]]; then CHANGELOG_LIMIT="$2"; shift; fi
      ;;
    --appimage) FORCE_APPIMAGE='true' ;;
    install) ;;
    -v|--version)
      [ "$#" -gt 1 ] || fail "$1 needs a VERSION."
      VERSION="$2"; shift
      ;;
    --version=*) VERSION="${1#*=}" ;;
    -*) fail "unknown option: $1 (run with --help)" ;;
    *) VERSION="$1" ;;
  esac
  shift
done
[[ "$CHANGELOG_LIMIT" =~ ^[1-9][0-9]{0,3}$ ]] || fail 'LIMIT must be between 1 and 9999.'

show_header
case "$ACTION" in
  list) list_versions; exit 0 ;;
  changelog) list_changelog "$CHANGELOG_LIMIT"; exit 0 ;;
esac

# --- platform ----------------------------------------------------------------
case "$(uname -s)" in
  Linux) PLATFORM='linux' ;;
  Darwin) PLATFORM='macos' ;;
  *) fail "unsupported operating system: $(uname -s). On Windows use install.ps1." ;;
esac
case "$(uname -m)" in
  x86_64|amd64) GNU_ARCH='x86_64'; DEB_ARCH='amd64'; MAC_ARCH='x86_64' ;;
  aarch64|arm64) GNU_ARCH='aarch64'; DEB_ARCH='arm64'; MAC_ARCH='arm64' ;;
  *) fail "unsupported processor architecture: $(uname -m)" ;;
esac

if [ "$PLATFORM" = 'macos' ]; then
  PACKAGE='dmg'
elif [ "$FORCE_APPIMAGE" = 'true' ]; then
  PACKAGE='appimage'
else
  PACKAGE="$(detect_linux_package)"
fi

# --- release -----------------------------------------------------------------
if [ "$VERSION" = 'latest' ]; then
  RELEASE_JSON="$(fetch "${API}/releases/latest")" ||
    fail "no published release found in ${REPOSITORY}."
else
  [[ "$VERSION" =~ ^[vV]?[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$ ]] ||
    fail "invalid version '${VERSION}'. Use latest or a version such as 0.1.0."
  RELEASE_JSON="$(fetch "${API}/releases/tags/v${VERSION#[vV]}")" ||
    fail "release v${VERSION#[vV]} was not found in ${REPOSITORY}."
fi
TAG="$(printf '%s\n' "$RELEASE_JSON" | json_string tag_name | head -n 1)"
[ -n "$TAG" ] || fail 'the release has no tag.'
V="${TAG#[vV]}"
ASSET_URLS="$(printf '%s\n' "$RELEASE_JSON" | json_string browser_download_url)"

case "$PACKAGE" in
  deb) PATTERN="${APPLICATION_SLUG}_${V}-*_${DEB_ARCH}.deb" ;;
  rpm) PATTERN="${APPLICATION_SLUG}-${V}-*.${GNU_ARCH}.rpm" ;;
  arch) PATTERN="${APPLICATION_SLUG}-${V}-*-${GNU_ARCH}.pkg.tar.zst" ;;
  appimage) PATTERN="${APPLICATION_SLUG}-${V}-${GNU_ARCH}.AppImage" ;;
  dmg) PATTERN="${APPLICATION_SLUG}-${V}-macos-${MAC_ARCH}.dmg" ;;
esac

ASSET_URL=''
while IFS= read -r url; do
  [ -n "$url" ] || continue
  # shellcheck disable=SC2254 # PATTERN is a glob on purpose.
  case "${url##*/}" in
    $PATTERN) ASSET_URL="$url"; break ;;
  esac
done <<< "$ASSET_URLS"
[ -n "$ASSET_URL" ] || fail "release ${TAG} has no ${PACKAGE} package for ${PLATFORM} ${GNU_ARCH}."
ASSET_NAME="${ASSET_URL##*/}"
grep -qxF "${ASSET_URL}.sha256" <<< "$ASSET_URLS" ||
  fail "no SHA-256 checksum is published for ${ASSET_NAME}; refusing to install it."

TEMP_DIRECTORY="$(mktemp -d)"
MOUNT_DIRECTORY=''
cleanup() {
  if [ -n "$MOUNT_DIRECTORY" ]; then hdiutil detach "$MOUNT_DIRECTORY" -quiet 2>/dev/null || true; fi
  rm -rf "$TEMP_DIRECTORY"
}
trap cleanup EXIT
ASSET_FILE="${TEMP_DIRECTORY}/${ASSET_NAME}"

printf 'Downloading %s...\n' "$ASSET_NAME"
fetch "$ASSET_URL" "$ASSET_FILE" || fail "download failed: ${ASSET_URL}"
EXPECTED="$(fetch "${ASSET_URL}.sha256" | awk 'NR == 1 {print tolower($1)}')"
[[ "$EXPECTED" =~ ^[0-9a-f]{64}$ ]] || fail "the checksum file for ${ASSET_NAME} is not valid."
ACTUAL="$(sha256_of "$ASSET_FILE")"
[ "$ACTUAL" = "$EXPECTED" ] || fail "checksum mismatch for ${ASSET_NAME} (expected ${EXPECTED}, got ${ACTUAL})."
printf 'SHA-256 verified: %s\n' "$ACTUAL"

# --- install -----------------------------------------------------------------
stop_running_app
case "$PACKAGE" in
  deb)
    # apt reads the file as the _apt user.
    chmod 0755 "$TEMP_DIRECTORY"; chmod 0644 "$ASSET_FILE"
    if command_exists apt-get; then
      run_elevated apt-get install -y --allow-downgrades "$ASSET_FILE"
    else
      run_elevated dpkg -i "$ASSET_FILE"
    fi
    ;;
  rpm)
    if command_exists dnf; then
      run_elevated dnf install -y "$ASSET_FILE" ||
        run_elevated rpm -U --oldpackage --replacepkgs "$ASSET_FILE"
    elif command_exists zypper; then
      run_elevated zypper --non-interactive install --allow-unsigned-rpm --oldpackage "$ASSET_FILE"
    else
      run_elevated rpm -U --oldpackage --replacepkgs "$ASSET_FILE"
    fi
    ;;
  arch)
    run_elevated pacman -U --noconfirm "$ASSET_FILE"
    ;;
  appimage)
    TARGET="${HOME}/Applications/${APPLICATION_NAME}.AppImage"
    mkdir -p "${HOME}/Applications"
    install -m 0755 "$ASSET_FILE" "${TARGET}.new"
    mv -f "${TARGET}.new" "$TARGET"
    printf 'Installed %s. Run it from there; it needs FUSE (libfuse2) on most distributions.\n' "$TARGET"
    ;;
  dmg)
    MOUNT_DIRECTORY="${TEMP_DIRECTORY}/dmg"
    mkdir -p "$MOUNT_DIRECTORY"
    hdiutil attach "$ASSET_FILE" -nobrowse -readonly -mountpoint "$MOUNT_DIRECTORY" >/dev/null
    SOURCE_APP="${MOUNT_DIRECTORY}/${APPLICATION_NAME}.app"
    [ -d "$SOURCE_APP" ] || fail "the DMG does not contain ${APPLICATION_NAME}.app."
    TARGET="/Applications/${APPLICATION_NAME}.app"
    if [ -w /Applications ] && { [ ! -e "$TARGET" ] || [ -w "$TARGET" ]; }; then
      rm -rf "${TARGET}.new"; ditto "$SOURCE_APP" "${TARGET}.new"
      rm -rf "$TARGET"; mv "${TARGET}.new" "$TARGET"
    else
      run_elevated rm -rf "${TARGET}.new"; run_elevated ditto "$SOURCE_APP" "${TARGET}.new"
      run_elevated rm -rf "$TARGET"; run_elevated mv "${TARGET}.new" "$TARGET"
    fi
    # Downloaded with curl, so no quarantine flag is expected; clear it anyway.
    xattr -dr com.apple.quarantine "$TARGET" 2>/dev/null || true
    hdiutil detach "$MOUNT_DIRECTORY" -quiet
    MOUNT_DIRECTORY=''
    ;;
esac

printf '%s %s was installed.\n' "$APPLICATION_NAME" "$V"
case "$PACKAGE" in
  deb|rpm|arch) printf 'Start it from the applications menu or run %s (command line: %s).\n' "$DESKTOP_EXECUTABLE" "$APPLICATION_SLUG" ;;
  dmg) printf 'Start it from Applications.\n' ;;
esac
