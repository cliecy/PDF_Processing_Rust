#!/usr/bin/env bash
# Wrapper around the Tauri CLI used as `tauriScript` by the publish workflow.
#
# tauri-action calls it as `scripts/tauri-build-checked.sh build <args>` and
# uploads the bundles only after it returns. On macOS this wrapper checks the
# signature of the built .app and of the .app inside the .dmg, so a bundle with
# a missing or broken signature fails the job instead of being uploaded.
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ "$(uname -s)" != "Darwin" || "${1:-}" != "build" ]]; then
  exec npx tauri "$@"
fi

# Work out the bundle directory from --target, as tauri does.
target=""
args=("$@")
for ((i = 0; i < ${#args[@]}; i++)); do
  case "${args[$i]}" in
    --target | -t) target="${args[$((i + 1))]:-}" ;;
    --target=*) target="${args[$i]#--target=}" ;;
  esac
done
bundle_dir="src-tauri/target${target:+/$target}/release/bundle"

# Drop bundles left over from a cached target dir so only fresh output is checked.
rm -rf "$bundle_dir/macos" "$bundle_dir/dmg"

if [[ ${GITHUB_ACTIONS:-} == true ]]; then : "${MACOS_RELEASE_ID:?Missing release identity}"; fi
if [[ -n ${MACOS_RELEASE_ID:-} ]]; then
  set -- "$@" --config "{\"bundle\":{\"macOS\":{\"signingIdentity\":\"$MACOS_RELEASE_ID\"}}}"
fi
npx tauri "$@"

shopt -s nullglob
artifacts=("$bundle_dir"/macos/*.app "$bundle_dir"/dmg/*.dmg)
if [[ ${#artifacts[@]} -eq 0 ]]; then
  echo "tauri-build-checked: no .app or .dmg found in $bundle_dir" >&2
  exit 1
fi
scripts/check-macos-signature.sh "${artifacts[@]}"
