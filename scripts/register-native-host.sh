#!/usr/bin/env bash
# Registers (or removes) the RDownloader native messaging host with Chrome,
# Chromium and Brave for the current user.
#
#   scripts/register-native-host.sh              build the host (debug) and register it
#   scripts/register-native-host.sh --release    use a release build
#   scripts/register-native-host.sh --uninstall  remove the registration
#   scripts/register-native-host.sh --profile-dir DIR   register into one browser profile dir
#
# Extra extension origins (e.g. a Web Store build) can be allowed with
#   RDOWNLOADER_EXTRA_ORIGINS="chrome-extension://<id>/" scripts/register-native-host.sh
set -euo pipefail

NAME="io.github.shouryatyagi042.rdownloader.host"
DEV_ORIGIN="chrome-extension://aefohmbgmknbpeoekckkolagmokgddcc/"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
profile="release=false"
uninstall=false
profile_dir=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --release) profile="release=true" ;;
    --uninstall) uninstall=true ;;
    --profile-dir) profile_dir="$2"; shift ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

case "$(uname -s)" in
  Darwin)
    base="$HOME/Library/Application Support"
    dirs=("$base/Google/Chrome/NativeMessagingHosts" "$base/Chromium/NativeMessagingHosts" "$base/BraveSoftware/Brave-Browser/NativeMessagingHosts")
    ;;
  Linux)
    dirs=("$HOME/.config/google-chrome/NativeMessagingHosts" "$HOME/.config/chromium/NativeMessagingHosts" "$HOME/.config/BraveSoftware/Brave-Browser/NativeMessagingHosts")
    ;;
  *)
    echo "Windows registration uses the registry and isn't scripted yet (Phase 8)." >&2
    exit 1
    ;;
esac
[[ -n "$profile_dir" ]] && dirs=("$profile_dir/NativeMessagingHosts")

if $uninstall; then
  for d in "${dirs[@]}"; do rm -f "$d/$NAME.json" && echo "removed $d/$NAME.json"; done
  exit 0
fi

if [[ "$profile" == "release=true" ]]; then
  (cd "$root" && cargo build -p rdownloader-host --release)
  host="$root/target/release/rdownloader-host"
else
  (cd "$root" && cargo build -p rdownloader-host)
  host="$root/target/debug/rdownloader-host"
fi

origins="\"$DEV_ORIGIN\""
for extra in ${RDOWNLOADER_EXTRA_ORIGINS//,/ }; do
  origins="$origins, \"$extra\""
done

for d in "${dirs[@]}"; do
  # Only register for browsers that are installed (their profile folder exists).
  parent="$(dirname "$d")"
  if [[ -z "$profile_dir" && ! -d "$parent" ]]; then continue; fi
  mkdir -p "$d"
  cat > "$d/$NAME.json" <<JSON
{
  "name": "$NAME",
  "description": "RDownloader native messaging host",
  "path": "$host",
  "type": "stdio",
  "allowed_origins": [$origins]
}
JSON
  echo "registered $d/$NAME.json"
done
echo "Host binary: $host"
echo "Load the extension from apps/extension/dist (chrome://extensions → Developer mode → Load unpacked)."
