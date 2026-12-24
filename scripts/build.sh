#!/bin/bash
# Builds everything from source and packs the app into dist/.
#
#   scripts/build.sh [--no-test]
#
# Needs Xcode (or its command line tools), CMake 3.20+, Python 3 and Rust with
# the targets aarch64-apple-darwin and x86_64-apple-darwin.
#
# Environment: SIGN_IDENTITY  a "Developer ID Application" identity (default: ad hoc)
#              JOBS           how many programs to compile at once
set -euo pipefail
cd "$(dirname "$0")/.."

generator="Unix Makefiles"
command -v ninja >/dev/null && generator=Ninja
mkdir -p build
cmake -S . -B build/release -G "$generator" -DCMAKE_BUILD_TYPE=Release >build/configure.log ||
    { cat build/configure.log; exit 1; }
cmake --build build/release --parallel "${JOBS:-$(sysctl -n hw.ncpu)}"
[[ "${1:-}" == --no-test ]] || ctest --test-dir build/release --output-on-failure --parallel 4

rm -rf dist
scripts/package.sh build/release dist

app="dist/Drawing Quick Look.app"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
ditto -c -k --norsrc --noextattr --keepParent "$app" "dist/DrawingQuickLook-$version.zip"
(cd dist && shasum -a 256 "DrawingQuickLook-$version.zip" | tee SHA256SUMS)
