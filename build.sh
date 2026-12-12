#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Builds the mod DLL thief_mousefix-windows-x86_64.dll and its loader dxgi.dll (both installed next to
# Thief1Remastered.exe), the mod package thief_mousefix.kpf (a stored zip, like the game's own .kpf
# files) whose DML loads the mod DLL at the first mission when dxgi.dll cannot and whose Squirrel script
# draws the crosshair and HUD readouts, and the release zips:
# thief_mousefix.zip (extract into the game folder) and thief_mousefix-src.zip.
set -eu
cd "$(dirname "$0")"
x86_64-w64-mingw32-gcc -O2 -Wall -Wextra -shared -static-libgcc -s \
    -o thief_mousefix-windows-x86_64.dll mousefix.c
# No C runtime: the loader only needs kernel32, and DllMain is its entry point.
x86_64-w64-mingw32-gcc -O2 -Wall -Wextra -shared -nostdlib -s -Wl,-e,DllMain \
    -o dxgi.dll loader.c dxgi.def -lkernel32
# The self-check (test/mftest.c, run under Wine as its header says) must still build against mousefix.c.
# signatures.inc is generated from the game exe by tools/make_signatures.py (see its header).
x86_64-w64-mingw32-gcc -Wall -I. -fsyntax-only test/mftest.c
# The HUD script's self-check needs the Squirrel 3 interpreter: sq on PATH, or SQ=/path/to/sq.
SQ=${SQ:-$(command -v sq || true)}
if [ -n "$SQ" ]; then "$SQ" test/hud_test.nut; else echo "sq not found: HUD check (test/hud_test.nut) skipped"; fi
x86_64-w64-mingw32-objdump -p thief_mousefix-windows-x86_64.dll | grep -E 'DLL Name|ScriptModule|MousefixStart'
x86_64-w64-mingw32-objdump -p dxgi.dll | grep -E 'DLL Name'
rm -f thief_mousefix.kpf thief_mousefix.zip thief_mousefix-src.zip
(cd mod && zip -q -0 -X -r ../thief_mousefix.kpf modinfo.json dbmods sq_scripts intrface)

rm -rf release && mkdir -p release/mods
cp thief_mousefix-windows-x86_64.dll dxgi.dll release/
cp thief_mousefix.kpf release/mods/
cp README.md release/thief_mousefix_README.md
cp LICENSE release/thief_mousefix_LICENSE.txt
(cd release && zip -q -X -r ../thief_mousefix.zip .)
rm -r release
zip -q -X -r thief_mousefix-src.zip README.md LICENSE .gitignore build.sh mousefix.c signatures.inc loader.c dxgi.def mod \
    test/mftest.c test/page_keys.lua test/hud_test.nut tools/make_signatures.py
unzip -l thief_mousefix.zip
