# Thief Remastered QoL (thief_mousefix 4.0.1)

Exact 1:1 mouse turning, an Overwatch-style Field of View and a set of quality-of-life options for
**Thief: The Dark Project Remastered** (Steam, app 4200960). Built and tested on Linux with Proton.
It is a Windows mod and should work on Windows, but it is **untested on Windows 11** (see
[Known notes](#known-notes)).

Authors: Gemini, Claude, Malya_03. License: [MPL-2.0](LICENSE).

This repository holds only the mod's own source code and assets. It contains no files from the game.

## Features

- **1:1 raw mouse input.** The stock game loses mouse motion in three places:
  - SDL3 drops a raw packet when its input buffer has room for exactly one.
  - The look binding clamps each frame's offset to half the window.
  - Each frame's turn is truncated to whole angle units.

  With the mod, turning is exactly **Mouse Sensitivity × 0.022 degrees per count**, the Quake and
  Source scale, at any speed and frame rate.
- **Overwatch-style FOV.** Field of View is the horizontal FOV across a 16:9 screen, so 103 shows
  103 degrees. The stock game counts a 4:3 view, so its 103 shows 118 degrees on 16:9.
- **Typed values.** The Field of View and Mouse Sensitivity rows get text fields for exact values,
  applied at once.
- **Bow aim.**
  - Bow Aim Sensitivity sets the turning speed with the bow fully drawn: 1 matches the bow down,
    0.25 is stock.
  - Bow Aim Toggle: a click draws the bow, the next click shoots.
  - Bow Zoom Delay and Bow Zoom Maximum set the automatic zoom.
  - A **Bow Zoom (thief_mousefix)** key zooms while held. Its console command is `+mousefix_zoom`.
  - Bow Zoom Sens Scaling, **Focal (0% MDH)**, by focal length: while zoomed, turning slows by the zoom
    factor, so a 3x zoom turns a third as far per count.
  - Bow Draw Indicator (Crosshair page): a bar under the crosshair fills as the bow draws. It is
    grey until a release would shoot, then white, and green fully drawn. The page preview does not
    show it.
- **Arrow cancel.** Block Cancels Bow lowers a drawn bow and keeps the arrow. It works in hold mode
  and in toggle mode.
- **Sword turn slowdown fix.** Turn Slowdown can be turned off, so the view keeps full speed while
  you swing or block with the sword or the blackjack.
- **Toggles** for Block, Lean (another lean key switches straight to that lean) and Creep.
- **Rope/Ladder Safe Detach.** A **Rope/Ladder Safe Detach (thief_mousefix)** key
  (`+mousefix_detach`) lets go of a rope or ladder without the push-off of a jump. No rope or
  ladder can grab you again for 0.4 seconds.
- **Thief 2 Speed Tiers.** Three forward speeds, with the **Run / Walk (thief_mousefix: Speed
  Tiers)** key (`+runon`) and the creep key (held or with Creep Toggle):

  | Speed Tiers | Forward | Run / Walk key held | Creep |
  |---|---|---|---|
  | Off (stock) | 11 | 11 | 5.5 |
  | Walk by Default (Thief 2) | 5.5 | 11 | 2.75 |
  | Run by Default (Thief 1 speed) | 11 | 5.5 | 2.75 |

  - A gamepad stick pushed fully forward gets the same speeds.
  - With Walk by Default, back and sideways stay at the stock speed, as in Thief 2, and Run wins
    over creep. With Run by Default, the Run / Walk and creep keys halve them.
- **Auto Bunny Hop.** Hold jump to hop the moment you land. Mantle While Hopping controls whether
  hops grab ledges.
- **Custom crosshair with a live preview.**
  - Styles: Dot, Cross, Cross + Dot, Circle, Circle + Dot, T-Shape, T-Shape + Dot, Brackets.
  - Settings: Length, Center Gap, Thickness, Dot Size, Outline, Opacity, 8 colors.
  - On what can be used it can change color and expand.
  - The preview on the Crosshair page updates as you change a value.
- **Straight to the main menu.** Skip Intro Logos and Skip Intro Movie (both on by default) skip the
  company logos (Atari, Nightdive, KEX) and the intro when the game starts. The Eidos Montréal and
  Looking Glass logos are part of the intro movie itself, so with only the logos skipped they still
  show. **Intro** in the main menu still plays the movie, and mission briefings and cutscenes are
  not touched. A change counts from the next launch on.
- **Key conflict warning.** The stock game silently takes a key from the action that had it. Now
  the row says "Move Forward uses this key: press it again to replace". The same key again
  replaces, another key or Esc does not. Actions with no key show an empty key. Gamepad
  bindings work as before.
- **Key bindings no longer reset the mouse.** In the stock game a click on **Reset Bind**, **Clear
  Bind** or **Binding** at the bottom of the Keyboard Bindings page resets the Controls page instead:
  Mouse Sensitivity to 3, Vertical Scale to 1, Invert off. With the mod these hints take no
  clicks. The keys they name (Backspace, Delete, Enter) work as before.
- **HUD readouts.**
  - Speed (horizontal or 3D).
  - Toggle indicators: CREEP, LEAN L/R/F, BLOCK, BOW AIM.
  - Loot tracker: Found / Total, Found, or Remaining. With a loot goal it adds what is left to the
    goal, turns green once the goal is met and gold at all the loot. A goal of gold, gems or goods
    counts as met only once each of them is found, as the game checks it. Loot on a body you carry
    counts once you take it off the body, as in the game's own sum. The total survives save and load.
    Loot that appears later in the mission raises the total once you find more than it, or within
    about 5 seconds once you have found all of it.
  - Ghost / Alert (off by default): GHOST while no guard got past low alert, ALERTED once one
    reached moderate, SPOTTED once one reached high, and the highest alert now. It counts only
    hostile AIs and only their alert about you: rats, neutral AIs and guards fighting each other
    do not count. A guard alerted by a body or a noise counts if it is also aware of you. It is
    tracked even while the readout is off, and it is not taken from the game's end-of-mission
    stats.
  - HUD Position: Default (speed and toggles under the crosshair, loot and ghost top right) or all
    in one corner. HUD Scale: 50 to 300%.
- **dxgi chaining.** A ReShade or Luma `dxgi.dll` still works: the mod's loader passes every call on
  to it.
- **Update safety.** The mod finds the code it patches by AOB signatures, each of which must match
  exactly once. If the game changes, the mod patches nothing and says why in its log.

Everything is set in **Options > Controls > Mod Settings**. The crosshair is on its own
**Crosshair** page, opened from there. **Reset Mod Settings to Defaults** sets every value on both
pages back to its default. It keeps Mouse Sensitivity, Bow Aim Sensitivity and Field of View.

The Bow Zoom (T), Safe Detach (G) and Run / Walk (F) keys are in **Options > Controls > Keyboard
Bindings**, above Use Item. The mod binds these defaults once, at its first start, and only if the
action has no key yet and the key is free. After that they are yours: cleared keys stay cleared.
Reset Bind and Reset All Binds bring them back. The game writes the keys to `user.bnd` when you quit
or close the options, and the mod notes in `thief_mousefix.cfg` that it set them only when the game
quits. If the game crashes before that, the mod binds them again at the next start, where they are
still free.

## Sensitivity conversion

The game's Mouse Sensitivity uses the Quake/Source scale: 0.022 degrees per count.

| Your game | Thief Mouse Sensitivity |
|---|---|
| CS2, Quake, Apex Legends | same value (1:1) |
| Overwatch 2, Call of Duty | your sens × 0.3 |
| Valorant | your sens × 3.1818 |

Example: Overwatch 2.21 becomes 0.663. Keep Mouse Sensitivity Vertical Scale at 1 so that vertical
and horizontal turning match.

## Install

### Windows

1. In Steam, right-click the game, then **Manage > Browse local files**. This opens the folder with
   `Thief1Remastered.exe`.
2. Extract the release zip into that folder:
   - `dxgi.dll` and `thief_mousefix-windows-x86_64.dll` go next to `Thief1Remastered.exe`.
   - `thief_mousefix.kpf` goes into `mods`.
3. If the folder already has a `dxgi.dll` from ReShade or Luma, rename it to `dxgi_reshade.dll`
   first. The mod then chains to it (see [dxgi chaining](#dxgi-chaining-thief_mousefixini)).
4. Start the game. In **Extras > Mods**, tick **thief_mousefix**, then **Apply**.
5. Check `thief_mousefix.log` in the game folder: it should say `thief_mousefix 4.0.1: active`.

### Linux (Proton)

Same steps. No launch options are needed: Proton's default DXVK loads the game folder's
`dxgi.dll` first.

With `PROTON_USE_WINED3D=1`, or with another mod's `dxgi.dll` in its place, the mod starts at the
first mission load instead. The main menu then shows the stock options until the first mission. Set
values from the pause menu (Esc > Options). These need the `dxgi.dll` start and do not work:

- the toggles and Block Cancels Bow
- Speed Tiers and Auto Bunny Hop
- the Bow Zoom, Safe Detach and Run / Walk keys
- Skip Intro Logos and Skip Intro Movie. Press Esc to skip each video, or use the game's own
  launch option `-skipmovies`, which skips both.

### Uninstall

1. Untick thief_mousefix in **Extras > Mods** and **Apply**.
2. Delete these files:
   - `dxgi.dll` (only if it is this mod's)
   - `thief_mousefix-windows-x86_64.dll`
   - `thief_mousefix.log`
   - `thief_mousefix.cfg`
   - `thief_mousefix.ini` (if you made one)
   - `mods/thief_mousefix.kpf`
3. If you renamed another mod's `dxgi_reshade.dll`, rename it back to `dxgi.dll`.

The game keeps the mod's keys in its own `user.bnd` (in the saved games folder, see
[Reporting problems](#reporting-problems)): lines such as `bind f +runon`, `bind g +mousefix_detach`
and `bind t +mousefix_zoom`. Without the mod, G and T do nothing and F is the game's own `runon`, which
changes nothing while you already run.
To free the keys, bind them to something else in the game or delete those lines while it is closed.

## Configuration files

### `thief_mousefix.cfg`

This file is written by the menu, in the game folder: one `key value` pair per line. It holds the
Bow Aim Sensitivity and every Mod Settings and Crosshair value.

Changes are saved half a second after the last one, or when the game quits. A missing or unknown
key falls back to its default. `default_keys_set 1` means the mod's default keys were set once (it is
written when the game quits).

### dxgi chaining: `thief_mousefix.ini`

By default the mod's `dxgi.dll` chains to `dxgi_reshade.dll` in the game folder when that file
exists, and to the system `dxgi.dll` otherwise. To use another name or folder, create
`thief_mousefix.ini` next to `Thief1Remastered.exe`:

```ini
[dxgi]
chain=other_dxgi.dll
```

- The value is a file name in the game folder or a full path.
- `chain=` with nothing after it turns chaining off.
- `thief_mousefix.log` says `dxgi.dll: chained to ...` or why not.
- If the chained file cannot load, the system `dxgi.dll` is used.

## Building

Since 4.0 the mod is written in Rust (3.x was C). The workspace in `crates/`:

- `mousefix-core`: all the logic, in safe Rust and tested on any host: the settings file and the menu's
  changes, the sensitivity, zoom and FOV math, the menu page edits and the mod's own pages, the
  signature scanner and the RIP-relative operand decoder, the log's path masking, and the gameplay
  options as a state machine over a `Game` trait (the game DLL implements it over the game's memory,
  the tests over a fake).
- `thief-mousefix`: `thief_mousefix-windows-x86_64.dll`. Safe orchestration (`app.rs`) and one
  module with unsafe code (`ffi/`: the Win32 calls, typed views of the game's data, the hooks, the
  assembly trampolines, the patching and the exports), each unsafe block with its `SAFETY:` reason.
- `dxgi`: `dxgi.dll`, the loader: `no_std`, no C runtime, imports only `KERNEL32.dll`.
- `mftest`: the self-check of the menu pages, the settings file and the signatures (see Tests).

Requirements:

- Rust 1.88 or later (rustup), with the Windows target: `rustup target add x86_64-pc-windows-gnu`
- MinGW-w64 (`x86_64-w64-mingw32-gcc` links the DLLs, `x86_64-w64-mingw32-objdump` checks them)
- `zip`, `sh`
- for the self-checks (see [Tests](#tests)): Wine, Lua 5.1 to 5.4 or LuaJIT, the Squirrel 3 interpreter
  `sq`, and the game: its `Thief1Remastered.exe` and two menu pages from its `base.kpf`

Then run, with the paths to the menu pages, the game exe and `sq`:

```bash
MENU_RML=/path/to/pages GAME_EXE="/path/to/Thief1Remastered.exe" SQ=/path/to/sq ./build.sh
```

The build runs every self-check before it packs anything, and stops if one fails. It also stops if one
cannot run because something it needs is missing, and lists what. To build without those, for example
without the game at hand, set `SKIP_TESTS=1`: the build then skips each missing check and says so. A
check that runs and fails still stops it. `cargo clippy` (host and Windows target, warnings denied) and
`cargo test` on the host always run.

This builds:

- `thief_mousefix-windows-x86_64.dll`: the mod.
- `dxgi.dll`: the loader.
- `thief_mousefix.kpf`: the mod package with the HUD script and crosshair bitmaps.
- The release archives `release/thief_mousefix.zip` and `release/thief_mousefix-src.zip`. Other files
  in `release/` are not touched.

It checks with `objdump` that both DLLs import only system DLLs (no MinGW runtime DLLs) and export
exactly what the game and the loader call. It stops if the version in `crates/mousefix-core/src/lib.rs`,
`mod/modinfo.json` and this file is not the same.

### Tests

`cargo test` runs on any host. `crates/mousefix-core/tests/scenarios.rs` checks the gameplay state
against a fake game, as 3.x's `mftest.c` did: the settings file with defaults, reset and a 3.5 file,
the menu's changes, the turn scale, bow zoom and its sensitivity scaling, the bow draw state, the
command hooks (toggles, speed tiers on keys and the stick, safe detach, a load with keys held, a load
that puts the new player mode at the old address, a weapon switch with a toggled bow drawn), the bunny
hop, the input set-up, the default keys (saved only at the quit) and the key conflict warning. The unit
tests cover the parser, the formatting, the turn rounding, the mouse bookkeeping, the page edits, the
scanner and the masking.

`cargo test --target x86_64-pc-windows-gnu` runs the Windows side in Wine: the settings file written
beside and moved over (and at process exit), the log's path masking, and, with `GAME_EXE` set, every
signature against the game exe as Windows maps it.

`mftest` (`crates/mftest`) edits the two stock menu pages from the game's `base.kpf`, writes the mod's
pages, checks the settings file and, given the game exe, every signature and the startup video skips.
The pages are not in this repository. `build.sh` runs `mftest` and then `page_keys.lua` with the pages
in `test/` (git ignores them there) or in `MENU_RML`. `GAME_EXE` adds the signature check.

To run them by hand, use an empty folder:

```bash
unzip -j "<game folder>/base.kpf" menu/options_controls.rml menu/options_kbmbinds.rml
```

```bash
cargo run --release --manifest-path <repo>/Cargo.toml -p mftest -- options_controls.rml out.rml options_kbmbinds.rml "/path/to/Thief1Remastered.exe"
```

```bash
lua <repo>/test/page_keys.lua
```

`page_keys.lua` checks the menu Lua: the key wrapper, the crosshair preview, typed numbers, and that
the Crosshair page has its Bow Draw Indicator row and all headers fit on one line. It runs on Lua 5.1
to 5.4 and LuaJIT.

`test/hud_test.nut` checks the HUD script without the game: the loot count (loot made later, goals by
kind, mission and difficulty, a carried body), long crosshair bars, the ghost / alert filter (also AIs
with nothing to read), that one failing readout leaves the others, and the layout (the speed readout
clear of the bow bar, corners, HUD Scale). It needs the Squirrel 3 interpreter `sq`, on `PATH` or as
`SQ=/path/to/sq`. Squirrel 3.2 built from its source works (`make` in its folder gives `bin/sq`). `sq`
exits with 0 even when a script fails, so
`build.sh` reads the last line. From the repository root:

```bash
sq test/hud_test.nut
```

### Signatures

`crates/mousefix-core/src/signatures.rs` holds the byte patterns, with displacements masked, that the
mod looks for. It is generated by `tools/make_signatures.py` from your own copy of the game:

```bash
tools/make_signatures.py Thief1Remastered.exe > crates/mousefix-core/src/signatures.rs
```

Each signature has at least 12 fixed bytes and must match exactly once in the game's code, overlapping
matches counted, in the script as in the mod. The player mode's fields the mod reads and writes come
from signatures too, and the mod checks they lie inside the mode before it uses them.

After a game update, update the addresses in the script's `SPEC` table and generate the file again.

## Known notes

- The crosshair, the Bow Draw Indicator and HUD Scale need **Remastered Graphics** (Options >
  Game, main menu only). With Classic graphics the speed, toggle, loot and ghost readouts still
  show at 100%.
- In a bottom corner the HUD sits above the health row. The weapon and item icons, shown while one
  is selected, can overlap it.
- The FOV is checked on 16:9 only. Other aspect ratios keep the 16:9 view's height.
- Made for Steam build 27330325 (December 2026).
- Built and tested on Linux with Proton only. **Untested on Windows 11** (and on Windows 10), with a
  real gamepad, and with ReShade or Luma chained. This holds for the 4.0 Rust rewrite too: its Windows
  side was tested in Wine and Proton, not on Windows. The mod should work there, but nobody has
  checked it yet; a `thief_mousefix.log` from Windows is welcome (see [Reporting
  problems](#reporting-problems)).

## Reporting problems

Send these files from right after the session where something went wrong, with a few words on what
you did:

- `thief_mousefix.log` from the game folder.
- `kexengine.log` and `darkscript.log`.
  - Windows: `%USERPROFILE%\Saved Games\Nightdive Studios\Thief Remastered`.
  - Proton: `steamapps/compatdata/4200960/pfx/drive_c/users/steamuser/Saved Games/Nightdive Studios/Thief Remastered`.
- `crashlog.tar` from the game folder, if the game crashed.

`thief_mousefix.log` contains no user names: paths in your user folder show as `%USERPROFILE%`.

## License

The source code and assets in this repository are licensed under the
[Mozilla Public License 2.0](LICENSE). *Thief: The Dark Project Remastered* and its files belong to
their owners and are not part of this project.
