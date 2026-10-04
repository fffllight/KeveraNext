#!/usr/bin/env bash
# Pre-commit gate. Run from anywhere:
#
#   tool/check.sh            generated-file drift + Rust + Dart + Tavern JS
#   tool/check.sh --android  also Kotlin unit tests and a debug APK build
#
# Generated files (FRB bindings, gen-l10n output, Tavern bundle) are committed,
# so a stale one compiles fine and silently disagrees with its source. The drift
# step regenerates them and fails if anything changed; the regenerated output is
# left in the working tree for review.
set -euo pipefail

cd "$(dirname "$0")/.."

android=false
for arg in "$@"; do
  case "$arg" in
    --android) android=true ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done

generated=(
  lib/src/rust
  rust/src/frb_generated.rs
  lib/l10n
  android/app/src/main/assets/tavern-host
)

step() { printf '\n\033[1m==> %s\033[0m\n' "$*"; }

fingerprint() {
  find "${generated[@]}" -type f -print0 | sort -z | xargs -0 sha256sum
}

step "Generated files"
before=$(fingerprint)
flutter_rust_bridge_codegen generate >/dev/null
(cd rust && cargo fmt --all)
flutter gen-l10n
if [[ ! -d tavern/node_modules ]]; then
  (cd tavern && npm ci --no-audit --no-fund)
fi
(cd tavern && node build.mjs)
after=$(fingerprint)
if [[ "$before" != "$after" ]]; then
  echo "Generated files were stale and have been regenerated:" >&2
  diff <(echo "$before") <(echo "$after") | grep '^>' | awk '{print "  " $3}' >&2
  exit 1
fi

step "Rust"
(cd rust && cargo fmt --all -- --check)
(cd rust && cargo clippy -p kevera_core --all-targets --all-features -- -D warnings)
(cd rust && cargo test -p kevera_core)

step "Dart"
dart format --output=none --set-exit-if-changed lib/ test/
flutter analyze lib test
flutter test

step "Tavern JS"
node --test test/tavern_*test.mjs

if $android; then
  step "Android"
  (cd android && ./gradlew --quiet :app:testDebugUnitTest)
  flutter build apk --debug
fi

step "All checks passed"
