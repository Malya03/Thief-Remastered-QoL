#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Builds the mod DLL thief_mousefix-windows-x86_64.dll and its loader dxgi.dll (both installed next to
# Thief1Remastered.exe) from the Rust workspace in crates/, the mod package thief_mousefix.kpf (a stored
# zip, like the game's own .kpf files) whose DML loads the mod DLL at the first mission when dxgi.dll
# cannot and whose Squirrel script draws the crosshair and HUD readouts, and the release zips:
# release/thief_mousefix.zip (extract into the game folder) and release/thief_mousefix-src.zip. Other files
# in release/ are left alone.
# The self-checks run before anything is packed: cargo clippy (host and Windows target) and cargo test
# (host) always; the others each need something this repository does not hold:
#   Wine for the Windows-target tests (cargo test --target x86_64-pc-windows-gnu runs them in Wine);
#   MENU_RML=<folder with the stock options_controls.rml and options_kbmbinds.rml> (default: test/) for
#   mftest, then Lua (lua or luajit) for test/page_keys.lua on the pages mftest writes;
#   GAME_EXE=<Thief1Remastered.exe> for the signature checks against the game (mftest, Wine tests);
#   SQ=<Squirrel 3 sq> (default: sq on PATH) for test/hud_test.nut.
# A missing one stops the build unless SKIP_TESTS=1 (then it is skipped, and said so); a failing one
# always stops it.
set -eu
cd "$(dirname "$0")"
repo=$PWD
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
target=x86_64-pc-windows-gnu
release=target/$target/release
export CARGO_TARGET_DIR="$repo/target" # what is copied and run below is what this build made

# One version everywhere.
version=$(sed -n 's/^pub const VERSION: &str = "\(.*\)";$/\1/p' crates/mousefix-core/src/lib.rs)
[ -n "$version" ] || { echo "no VERSION in crates/mousefix-core/src/lib.rs" >&2; exit 1; }
for want in "mod/modinfo.json:\"version\": \"$version\"" "README.md:(thief_mousefix $version)" \
    "README.md:thief_mousefix $version: active"; do
    grep -qF "${want#*:}" "${want%%:*}" ||
        { echo "version $version of crates/mousefix-core is not in ${want%%:*}: ${want#*:}" >&2; exit 1; }
done

missing=
skip() {
    if [ "${SKIP_TESTS:-0}" = 1 ]; then echo "skipped (SKIP_TESTS=1): $1"; else missing="$missing
  $1"; fi
}
if [ -n "${GAME_EXE:-}" ]; then
    [ -f "$GAME_EXE" ] || { echo "GAME_EXE is not a file: $GAME_EXE" >&2; exit 1; }
    GAME_EXE=$(realpath "$GAME_EXE") # mftest runs in another folder
fi
[ -n "${GAME_EXE:-}" ] || skip "the signature checks against the game: set GAME_EXE=/path/to/Thief1Remastered.exe"

# Lints and tests: the safe core and mftest on the host, everything for the Windows target.
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo clippy --locked --workspace --all-targets --target $target -- -D warnings
cargo test --locked --workspace
if command -v wine >/dev/null; then
    # dxgi.dll has no tests (no standard library to run them with)
    WINEDEBUG=${WINEDEBUG:--all} cargo test --locked --workspace --exclude dxgi --target $target
else
    skip "the Windows-target tests: need wine"
fi

# The home folder's path (rustup's library sources, in panic messages) stays out of the DLLs.
cargo build --locked --release --target $target -p thief-mousefix -p dxgi \
    --config "target.$target.rustflags = ['--remap-path-prefix=$HOME=~']"
cp "$release/thief_mousefix.dll" thief_mousefix-windows-x86_64.dll
cp "$release/dxgi.dll" dxgi.dll

# The menu pages: mftest edits the stock ones and writes the mod's own, page_keys.lua checks their Lua.
cargo build --locked --release -p mftest
rml=$(cd "${MENU_RML:-test}" && pwd)
if [ -f "$rml/options_controls.rml" ] && [ -f "$rml/options_kbmbinds.rml" ]; then
    mkdir "$tmp/test"
    cp "$rml/options_controls.rml" "$rml/options_kbmbinds.rml" "$tmp/test/"
    (cd "$tmp/test" && "$repo/target/release/mftest" options_controls.rml out.rml options_kbmbinds.rml \
        ${GAME_EXE:+"$GAME_EXE"}) >"$tmp/mftest.log" 2>&1 ||
        { tail -n 20 "$tmp/mftest.log" >&2; echo "mftest failed" >&2; exit 1; }
    grep -E '^signatures: |^all checks passed' "$tmp/mftest.log"
    lua=$(command -v lua || command -v luajit || true)
    if [ -n "$lua" ]; then (cd "$tmp/test" && "$lua" "$repo/test/page_keys.lua")
    else skip "menu page check (test/page_keys.lua): lua or luajit not found"; fi
else
    skip "mftest and page_keys.lua: need MENU_RML=<folder with options_controls.rml and options_kbmbinds.rml from base.kpf>"
fi
SQ=${SQ:-$(command -v sq || true)}
if [ -n "$SQ" ]; then
    # sq exits 0 after an uncaught error too: the last line tells
    "$SQ" test/hud_test.nut >"$tmp/hud.log" 2>&1 || true
    tail -n 1 "$tmp/hud.log" | grep -qx "hud checks passed" ||
        { tail -n 20 "$tmp/hud.log" >&2; echo "HUD check (test/hud_test.nut) failed" >&2; exit 1; }
    echo "hud checks passed"
else
    skip "HUD check (test/hud_test.nut): set SQ=/path/to/sq (Squirrel 3) or put sq on PATH"
fi
if [ -n "$missing" ]; then
    printf 'self-checks not run, nothing packed:%s\nsee README.md, Building; or SKIP_TESTS=1 to build without them\n' \
        "$missing" >&2
    exit 1
fi

# What the DLLs need and give: system DLLs only (no MinGW runtime DLLs), and exactly the exports the
# game and the loader call.
imports() { x86_64-w64-mingw32-objdump -p "$1" | sed -n 's/^\tDLL Name: //p'; }
exports() { x86_64-w64-mingw32-objdump -p "$1" | sed -n 's/^\t\[ *[0-9]*\] +base\[ *[0-9]*\]  [0-9a-f]\{4\} //p' | sort | tr '\n' ' '; }
for dll in thief_mousefix-windows-x86_64.dll dxgi.dll; do
    echo "$dll: $(wc -c <"$dll") bytes, imports: $(imports "$dll" | tr '\n' ' ')"
    bad=$(imports "$dll" | grep -viE '^(kernel32|ntdll|api-ms-win-[a-z0-9-]+)\.dll$' || true)
    [ -z "$bad" ] || { echo "$dll imports more than system DLLs: $bad" >&2; exit 1; }
done
[ "$(imports dxgi.dll)" = KERNEL32.dll ] || { echo "dxgi.dll imports more than KERNEL32.dll" >&2; exit 1; }
want="CompatString CompatValue CreateDXGIFactory CreateDXGIFactory1 CreateDXGIFactory2 DXGID3D10CreateDevice \
DXGID3D10CreateLayeredDevice DXGID3D10ETWRundown DXGID3D10GetLayeredDeviceSize DXGID3D10RegisterLayers \
DXGIDeclareAdapterRemovalSupport DXGIDisableVBlankVirtualization DXGIDumpJournal DXGIGetDebugInterface1 \
DXGIReportAdapterConfiguration MousefixDxgi "
[ "$(exports dxgi.dll)" = "$want" ] || { echo "dxgi.dll exports: $(exports dxgi.dll)" >&2; exit 1; }
[ "$(exports thief_mousefix-windows-x86_64.dll)" = "MousefixStart ScriptModuleInit ScriptModuleTerm " ] ||
    { echo "thief_mousefix-windows-x86_64.dll exports: $(exports thief_mousefix-windows-x86_64.dll)" >&2; exit 1; }

(cd mod && zip -q -0 -X -r "$tmp/thief_mousefix.kpf" modinfo.json dbmods sq_scripts intrface)
mv -f "$tmp/thief_mousefix.kpf" .

mkdir -p "$tmp/game/mods" release
cp thief_mousefix-windows-x86_64.dll dxgi.dll "$tmp/game/"
cp thief_mousefix.kpf "$tmp/game/mods/"
cp README.md "$tmp/game/thief_mousefix_README.md"
cp LICENSE "$tmp/game/thief_mousefix_LICENSE.txt"
(cd "$tmp/game" && zip -q -X -r ../thief_mousefix.zip .)
zip -q -X -r "$tmp/thief_mousefix-src.zip" README.md LICENSE .gitignore build.sh Cargo.toml Cargo.lock clippy.toml \
    .cargo/config.toml crates mod test/page_keys.lua test/hud_test.nut tools/make_signatures.py
mv -f "$tmp/thief_mousefix.zip" "$tmp/thief_mousefix-src.zip" release/
unzip -l release/thief_mousefix.zip
