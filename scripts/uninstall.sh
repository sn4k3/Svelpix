#!/usr/bin/env bash
# Removes Svelpix from Linux or macOS.
#
#   bash -c "$(curl -fsSL https://raw.githubusercontent.com/sn4k3/Svelpix/main/scripts/uninstall.sh)"
#
# Removes every installation it finds: the deb, rpm or Arch package, the
# AppImage installed by install.sh (~/Applications), and the macOS app in
# /Applications. Settings, history and backups are kept: the backups may be
# the only copy of photos that were replaced in place.
#
# The identity constants below must match branding.toml
# (scripts/check-branding.ps1 checks them).
set -uo pipefail

# Identity (keep in sync with branding.toml).
APPLICATION_NAME='Svelpix'
APPLICATION_SLUG='svelpix'
APPLICATION_ID='pt.ptrtech.svelpix'

DESKTOP_EXECUTABLE="${APPLICATION_SLUG}-desktop"
REMOVED=0
FAILED=0

case "${1:-}" in
  '') ;;
  help|-h|--help)
    printf 'Usage: uninstall.sh\n\n'
    printf 'Removes the %s package, AppImage or macOS app. Settings, history and backups are kept.\n' "$APPLICATION_NAME"
    exit 0
    ;;
  *) printf 'Error: unknown option: %s\n' "$1" >&2; exit 1 ;;
esac

command_exists() {
  command -v "$1" >/dev/null 2>&1
}

run_elevated() {
  if [ "$(id -u)" -eq 0 ]; then
    "$@"
  elif command_exists sudo; then
    sudo "$@"
  else
    printf 'Warning: this step needs root (run as root or install sudo).\n' >&2
    return 1
  fi
}

result() {
  # result STATUS DESCRIPTION
  if [ "$1" -eq 0 ]; then
    REMOVED=$((REMOVED + 1)); printf 'Removed %s.\n' "$2"
  else
    FAILED=$((FAILED + 1)); printf 'Warning: could not remove %s.\n' "$2" >&2
  fi
}

# The Start at login entry, only when the app wrote it.
remove_login_entry() {
  if [ -f "$1" ] && grep -q 'X-Autostart-Owner' "$1"; then
    rm -f -- "$1"
    result $? "$1"
  fi
}

if command_exists pgrep && pgrep -x "$DESKTOP_EXECUTABLE" >/dev/null 2>&1; then
  printf 'Closing %s...\n' "$APPLICATION_NAME"
  pkill -TERM -x "$DESKTOP_EXECUTABLE" 2>/dev/null || true
  sleep 2
fi

case "$(uname -s)" in
  Linux)
    if command_exists dpkg-query &&
      grep -q 'install ok installed' <<< "$(dpkg-query -W -f='${Status}' "$APPLICATION_SLUG" 2>/dev/null)"; then
      if command_exists apt-get; then
        run_elevated apt-get remove -y "$APPLICATION_SLUG"
      else
        run_elevated dpkg -r "$APPLICATION_SLUG"
      fi
      result $? 'the Debian package'
    fi
    if command_exists rpm && rpm -q "$APPLICATION_SLUG" >/dev/null 2>&1; then
      if command_exists dnf; then
        run_elevated dnf remove -y "$APPLICATION_SLUG"
      elif command_exists zypper; then
        run_elevated zypper --non-interactive remove "$APPLICATION_SLUG"
      else
        run_elevated rpm -e "$APPLICATION_SLUG"
      fi
      result $? 'the RPM package'
    fi
    if command_exists pacman && pacman -Q "$APPLICATION_SLUG" >/dev/null 2>&1; then
      run_elevated pacman -R --noconfirm "$APPLICATION_SLUG"
      result $? 'the Arch package'
    fi
    APPIMAGE_PATH="${HOME}/Applications/${APPLICATION_NAME}.AppImage"
    if [ -f "$APPIMAGE_PATH" ]; then
      rm -f -- "$APPIMAGE_PATH"
      result $? "$APPIMAGE_PATH"
    fi
    remove_login_entry "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/${APPLICATION_ID}.desktop"
    DATA="${SVELPIX_CONFIG_DIR:-${XDG_CONFIG_HOME:-$HOME/.config}/${APPLICATION_SLUG}}"
    ;;
  Darwin)
    APP="/Applications/${APPLICATION_NAME}.app"
    if [ -d "$APP" ]; then
      if [ -w /Applications ] && [ -w "$APP" ]; then
        rm -rf -- "$APP"
      else
        run_elevated rm -rf -- "$APP"
      fi
      result $? "$APP"
    fi
    remove_login_entry "$HOME/Library/LaunchAgents/${APPLICATION_ID}.plist"
    DATA="${SVELPIX_CONFIG_DIR:-$HOME/Library/Application Support/${APPLICATION_SLUG}}"
    ;;
  *)
    printf 'Error: unsupported operating system: %s. On Windows use uninstall.ps1.\n' "$(uname -s)" >&2
    exit 1
    ;;
esac

if [ "$REMOVED" -eq 0 ] && [ "$FAILED" -eq 0 ]; then
  printf 'No %s installation was found.\n' "$APPLICATION_NAME"
elif [ "$FAILED" -eq 0 ]; then
  printf '%s was uninstalled.\n' "$APPLICATION_NAME"
fi
if [ -d "$DATA" ]; then
  printf 'Settings, history and backups were kept in %s. Delete that folder yourself if you no longer need them.\n' "$DATA"
fi
[ "$FAILED" -eq 0 ]
