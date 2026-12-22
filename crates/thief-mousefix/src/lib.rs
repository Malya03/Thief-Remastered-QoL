// SPDX-License-Identifier: MPL-2.0
//! thief_mousefix: exact 1:1 mouse turning for Thief: The Dark Project Remastered (Steam 4200960), and
//! the Mod Settings options (bow, sword, movement toggles, HUD, intro skips).
//!
//! Two ways start this DLL, whichever comes first; it patches the game in memory once and pins itself:
//! - At game start: the mod's dxgi.dll (crates/dxgi) sits in the game folder, the game imports
//!   dxgi.dll, and the loader calls `MousefixStart`. This makes the menu changes work in the main menu.
//! - At the first mission: the mod package's dbmods/thief_mousefix.dml says #script "thief_mousefix",
//!   so the engine loads thief_mousefix-windows-x86_64.dll from the game folder as a script module (with
//!   no script classes). This covers setups where dxgi.dll cannot load, such as another mod's dxgi.dll
//!   in its place or Proton with WineD3D.
//!
//! Every piece of code the mod patches, calls or reads the data of is found by a byte signature that
//! must match exactly once (mousefix-core's sig.rs); if one for the mouse fix fails, nothing is patched,
//! if one for the gameplay options fails, only those stay off. thief_mousefix.log next to the DLL says
//! "active" or why not.
//!
//! The logic is safe Rust in mousefix-core (tested on any host with `cargo test`); this crate is the
//! Windows side: [`app`] (safe) keeps the state and the files, `ffi` (the one module with unsafe code)
//! reads and patches the game, and holds the hooks, the trampolines and the exports.
#![deny(warnings)]

#[cfg(windows)]
pub mod app;
#[cfg(windows)]
#[allow(unsafe_code)]
mod ffi;
