#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Builds the mod DLL thief_mousefix-windows-x86_64.dll and its loader dxgi.dll (both installed next to
# Thief1Remastered.exe), the mod package thief_mousefix.kpf (a stored zip, like the game's own .kpf
# files) whose DML loads the mod DLL at the first mission when dxgi.dll cannot and whose Squirrel script
# draws the crosshair and HUD readouts, and the release zips:
# release/thief_mousefix.zip (extract into the game folder) and release/thief_mousefix-src.zip. Other files
# in release/ are left alone.
# The self-checks run before anything is packed, and each needs something this repository does not hold:
#   MENU_RML=<folder with the stock options_controls.rml and options_kbmbinds.rml> (default: test/) and Wine
#   for test/mftest.c, then Lua (lua or luajit) for test/page_keys.lua;
#   GAME_EXE=<Thief1Remastered.exe> for mftest's signature check against the game;
#   SQ=<Squirrel 3 sq> (default: sq on PATH) for test/hud_test.nut.
# A missing one stops the build unless SKIP_TESTS=1 (then it is skipped, and said so); a failing one
# always stops it.
set -eu
cd "$(dirname "$0")"
repo=$PWD
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# One version everywhere.
version=$(sed -n 's/^#define MOUSEFIX_VERSION "\(.*\)"$/\1/p' mousefix.c)
[ -n "$version" ] || { echo "no MOUSEFIX_VERSION in mousefix.c" >&2; exit 1; }
for want in "mod/modinfo.json:\"version\": \"$version\"" "README.md:(thief_mousefix $version)" \
    "README.md:thief_mousefix $version: active"; do
    grep -qF "${want#*:}" "${want%%:*}" ||
        { echo "version $version of mousefix.c is not in ${want%%:*}: ${want#*:}" >&2; exit 1; }
done

x86_64-w64-mingw32-gcc -O2 -Wall -Wextra -shared -static-libgcc -s \
    -o thief_mousefix-windows-x86_64.dll mousefix.c
# No C runtime: the loader only needs kernel32, and DllMain is its entry point.
x86_64-w64-mingw32-gcc -O2 -Wall -Wextra -shared -nostdlib -s -Wl,-e,DllMain \
    -o dxgi.dll loader.c dxgi.def -lkernel32
# The self-checks (see the top). The self-check must build against mousefix.c; page_keys.lua checks the
# pages it writes. signatures.inc is generated from the game exe by tools/make_signatures.py (see its header).
missing=
skip() {
    if [ "${SKIP_TESTS:-0}" = 1 ]; then echo "skipped (SKIP_TESTS=1): $1"; else missing="$missing
  $1"; fi
}
x86_64-w64-mingw32-gcc -Wall -Wextra -I. -o "$tmp/mftest.exe" test/mftest.c
rml=$(cd "${MENU_RML:-test}" && pwd)
if [ -n "${GAME_EXE:-}" ] && [ ! -f "$GAME_EXE" ]; then echo "GAME_EXE is not a file: $GAME_EXE" >&2; exit 1; fi
[ -n "${GAME_EXE:-}" ] || skip "mftest's signature check: set GAME_EXE=/path/to/Thief1Remastered.exe"
if [ -f "$rml/options_controls.rml" ] && [ -f "$rml/options_kbmbinds.rml" ] && command -v wine >/dev/null; then
    mkdir "$tmp/test"
    cp "$rml/options_controls.rml" "$rml/options_kbmbinds.rml" "$tmp/test/"
    (cd "$tmp/test" && WINEDEBUG=${WINEDEBUG:--all} wine ../mftest.exe options_controls.rml out.rml \
        options_kbmbinds.rml ${GAME_EXE:+"$GAME_EXE"}) >"$tmp/mftest.log" 2>&1 ||
        { tail -n 20 "$tmp/mftest.log" >&2; echo "mftest failed" >&2; exit 1; }
    grep -E '^signatures: |^all checks passed' "$tmp/mftest.log" # Wine's lines may end in \r
    lua=$(command -v lua || command -v luajit || true)
    if [ -n "$lua" ]; then (cd "$tmp/test" && "$lua" "$repo/test/page_keys.lua")
    else skip "menu page check (test/page_keys.lua): lua or luajit not found"; fi
else
    skip "mftest and page_keys.lua: need wine and MENU_RML=<folder with options_controls.rml and options_kbmbinds.rml from base.kpf>"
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
x86_64-w64-mingw32-objdump -p thief_mousefix-windows-x86_64.dll | grep -E 'DLL Name|ScriptModule|MousefixStart'
x86_64-w64-mingw32-objdump -p dxgi.dll | grep -E 'DLL Name'
(cd mod && zip -q -0 -X -r "$tmp/thief_mousefix.kpf" modinfo.json dbmods sq_scripts intrface)
mv -f "$tmp/thief_mousefix.kpf" .

mkdir -p "$tmp/game/mods" release
cp thief_mousefix-windows-x86_64.dll dxgi.dll "$tmp/game/"
cp thief_mousefix.kpf "$tmp/game/mods/"
cp README.md "$tmp/game/thief_mousefix_README.md"
cp LICENSE "$tmp/game/thief_mousefix_LICENSE.txt"
(cd "$tmp/game" && zip -q -X -r ../thief_mousefix.zip .)
zip -q -X -r "$tmp/thief_mousefix-src.zip" README.md LICENSE .gitignore build.sh mousefix.c signatures.inc loader.c dxgi.def mod \
    test/mftest.c test/page_keys.lua test/hud_test.nut tools/make_signatures.py
mv -f "$tmp/thief_mousefix.zip" "$tmp/thief_mousefix-src.zip" release/
unzip -l release/thief_mousefix.zip
