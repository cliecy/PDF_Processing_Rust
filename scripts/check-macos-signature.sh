#!/usr/bin/env bash
# Verify that macOS app bundles carry a complete code signature.
#
# Usage: scripts/check-macos-signature.sh <path.app | path.dmg>...
#
# Every .app is checked with `codesign --verify --deep --strict`. Every .dmg is
# mounted read-only and each .app inside it is checked the same way. Exits
# non-zero if any check fails or if a .dmg contains no .app.
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "check-macos-signature: only runs on macOS" >&2
  exit 1
fi
if [[ $# -eq 0 ]]; then
  echo "usage: $0 <path.app | path.dmg>..." >&2
  exit 2
fi

failed=0

check_app() {
  local app="$1"
  echo "--- codesign --verify --deep --strict: $app"
  if [[ -n ${MACOS_RELEASE_ID:-} ]]; then
    codesign --verify -R="certificate leaf = H\"$MACOS_RELEASE_ID\"" "$app" || failed=1
  fi
  if codesign --verify --deep --strict --verbose=2 "$app"; then
    codesign -dv "$app" 2>&1 | grep -E '^(Signature|Sealed Resources)' || true
  else
    echo "FAILED: $app" >&2
    failed=1
  fi
}

check_dmg() {
  local dmg="$1" mnt
  mnt="$(mktemp -d)"
  echo "--- mounting $dmg"
  hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$mnt" "$dmg" >/dev/null
  local found=0 app
  for app in "$mnt"/*.app; do
    [[ -e "$app" ]] || continue
    found=1
    check_app "$app"
  done
  hdiutil detach "$mnt" >/dev/null || hdiutil detach -force "$mnt" >/dev/null
  rmdir "$mnt" 2>/dev/null || true
  if [[ $found -eq 0 ]]; then
    echo "FAILED: no .app found in $dmg" >&2
    failed=1
  fi
}

for path in "$@"; do
  case "$path" in
    *.app) check_app "$path" ;;
    *.dmg) check_dmg "$path" ;;
    *) echo "FAILED: not a .app or .dmg: $path" >&2; failed=1 ;;
  esac
done

if [[ $failed -ne 0 ]]; then
  echo "macOS signature check failed" >&2
  exit 1
fi
echo "macOS signature check passed"
