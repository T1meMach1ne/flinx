#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
[[ "$(uname -s)" == Darwin ]] || { echo "Requires macOS and Xcode tools" >&2; exit 1; }
case "${1:-$(uname -m)}" in
  arm64|aarch64-apple-darwin) target=aarch64-apple-darwin; arch=arm64 ;;
  x86_64|x86_64-apple-darwin) target=x86_64-apple-darwin; arch=x86_64 ;;
  *) echo "Usage: bash scripts/build-macos.sh [arm64|x86_64]" >&2; exit 2 ;;
esac
xcrun --sdk macosx --show-sdk-path
rustup target list --installed | grep -Fx "$target" || {
  echo "Missing Rust target $target" >&2; exit 1
}
export MACOSX_DEPLOYMENT_TARGET="$(node -p "require('./src-tauri/tauri.macos.conf.json').bundle.macOS.minimumSystemVersion")"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
marker="$(mktemp -t flint-build)"
trap 'rm -f "$marker"' EXIT
pnpm tauri build --target "$target" --bundles app,dmg -- --locked
bundle="$CARGO_TARGET_DIR/$target/release/bundle"
app="$bundle/macos/Flint.app"
exe="$app/Contents/MacOS/$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Contents/Info.plist")"
[[ -x "$exe" && "$exe" -nt "$marker" ]] || { echo "Missing or stale executable" >&2; exit 1; }
xcrun lipo -verify_arch "$arch" "$exe"
dmg=""
for image in "$bundle"/dmg/*.dmg; do
  if [[ -f "$image" && "$image" -nt "$marker" ]]; then
    [[ -z "$dmg" ]] || { echo "Multiple new images" >&2; exit 1; }
    dmg="$image"
  fi
done
[[ -n "$dmg" ]] || { echo "Missing or stale disk image" >&2; exit 1; }
hdiutil verify "$dmg"
printf '%s\n' "$app" "$dmg"
