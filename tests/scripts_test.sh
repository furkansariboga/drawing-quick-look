#!/bin/bash
# Checks the scripts that pack and install the app: scripts_test.sh <build directory>
# Uses its own home folder and stands in for the tools that would change this Mac.
set -euo pipefail
build=$1
scripts=$(cd "$(dirname "$0")/../scripts" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail() { echo "failed: $1" >&2; exit 1; }

mkdir "$work/bin" "$work/home"
for tool in pluginkit qlmanage pkill lsregister; do
    printf '#!/bin/bash\necho "%s $*" >>"%s/calls"\n' "$tool" "$work" >"$work/bin/$tool"
done
printf '#!/bin/bash\necho "${TEST_HOST:-mac}"\n' >"$work/bin/hostname"
chmod +x "$work"/bin/*
export PATH="$work/bin:$PATH" LSREGISTER="$work/bin/lsregister"

# No path of the build machine stays in the programs, not even one with a space.
mkdir "$work/build"
for part in DrawingQuickLook.app Preview.appex Thumbnail.appex libDrawingCore.dylib; do
    cp -Rc "$build/$part" "$work/build/$part"
done
install_name_tool -add_rpath "$work/some folder/lib" "$work/build/DrawingQuickLook.app/Contents/MacOS/DrawingQuickLook" 2>/dev/null
"$scripts/package.sh" "$work/build" "$work/dist" >"$work/log" 2>&1 || { cat "$work/log"; fail "package.sh"; }
app="$work/dist/Drawing Quick Look.app"
find "$app" -type f -perm +111 | while read -r program; do
    if otool -l "$program" | grep -A2 LC_RPATH | grep "path /"; then fail "rpath in $program"; fi
    [[ "$(lipo -archs "$program")" == "$(lipo -archs "$build/libDrawingCore.dylib")" ]] || fail "architectures of $program"
done

# The app holds the license texts of everything that is linked in.
licenses="$app/Contents/Resources/Licenses"
grep -q "MIT License" "$licenses/LICENSE.txt" || fail "the license of the app"
awk -F'"' '/^name = /{n=$2} /^version = /{v=$2} /^source = /{print n, v}' "$scripts/../core/Cargo.lock" >"$work/crates"
[[ $(wc -l <"$work/crates") -gt 5 ]] || fail "the list of crates"
while read -r crate; do
    grep -qxF "### $crate" "$licenses/NOTICES.txt" || fail "no license text for $crate"
done <"$work/crates"
for text in "## The Rust standard library" "UNICODE LICENSE V3" "LLVM Exceptions to the Apache 2.0 License" "Copyright © WHATWG"; do
    grep -qF "$text" "$licenses/NOTICES.txt" || fail "no license text: $text"
done

# Installing, also over itself.
installed="$work/home/Applications/Drawing Quick Look.app"
HOME="$work/home" "$scripts/install.sh" "$app" >/dev/null || fail "install.sh"
HOME="$work/home" "$scripts/install.sh" "$installed" >/dev/null || fail "install.sh with the installed app"
codesign --verify --deep --strict "$installed" || fail "the installed app"
[[ $(ls "$work/home/Applications" | wc -l) -eq 1 ]] || fail "something else was left behind"
codesign --remove-signature "$app"
if HOME="$work/home" "$scripts/install.sh" "$app" >/dev/null 2>&1; then fail "an app without a signature was installed"; fi
[[ -d "$installed" ]] || fail "the installed app is gone"

# A computer called "Mac" is not a reason to complain about "MacOSX".
echo "MacOSX workstation7 " >"$work/text"
TEST_HOST=Mac "$scripts/check-privacy.sh" "$work/text" >/dev/null || fail "check-privacy.sh with a short name"
if TEST_HOST=workstation7 "$scripts/check-privacy.sh" "$work/text" >/dev/null 2>&1; then fail "check-privacy.sh missed the name"; fi
echo "/Users/somebody" >"$work/text"
if "$scripts/check-privacy.sh" "$work/text" >/dev/null 2>&1; then fail "check-privacy.sh missed a path"; fi
echo "all checks passed"
