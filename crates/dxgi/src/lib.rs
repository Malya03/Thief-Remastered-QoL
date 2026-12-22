// SPDX-License-Identifier: MPL-2.0
//! dxgi.dll for thief_mousefix: starts the mod when the game starts, before the main menu.
//!
//! Thief1Remastered.exe imports dxgi.dll, so Windows loads this file from the game folder before the
//! system one (dxgi is not a KnownDLL). Proton with DXVK, its default, does the same: it sets dxgi=n
//! (native), which searches the game folder first. On process attach this file only points the exe's
//! import of SDL3.dll!SDL_InitSubSystem at itself; the game's first call to it (its main thread, at
//! startup, before the window, renderer and input exist, outside the loader lock) loads
//! thief_mousefix-windows-x86_64.dll from this file's folder and calls MousefixStart, which patches the
//! game. DllMain loads no DLL and waits on nothing; if it cannot find or swap the slot, it writes why
//! into thief_mousefix.log (CreateFileW, WriteFile) and THIEF_MOUSEFIX_LOADER, as it does when the DLL
//! is missing or does not load. The game then runs as stock until the mod's DML starts the DLL at the
//! first mission, which begins thief_mousefix.log anew and logs THIEF_MOUSEFIX_LOADER in it.
//!
//! Every export of the system dxgi.dll (the set ReShade's dxgi.dll also exports) is a stub that jumps
//! to the same export of the real dxgi.dll, so the arguments pass through untouched whatever they are.
//! The real one is another dxgi.dll set in thief_mousefix.ini (ReShade's or Luma's renamed,
//! dxgi_reshade.dll by default when present), else the system DLL, loaded by full path (a plain
//! "dxgi.dll" would find this file again). Both load at the first SDL_InitSubSystem call (or the first
//! dxgi call, if that comes first), outside the loader lock.
//!
//! No standard library and no C runtime: the DLL imports kernel32 only.
// The test build (cargo test / clippy --all-targets) has the standard library and no loader.
#![cfg_attr(all(windows, not(test)), no_std)]
#![deny(warnings)]

#[cfg(all(windows, not(test)))]
#[allow(unsafe_code)]
mod loader;
