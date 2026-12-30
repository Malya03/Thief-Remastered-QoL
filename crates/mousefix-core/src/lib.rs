// SPDX-License-Identifier: MPL-2.0
//! The logic of thief_mousefix, in safe Rust only: what the game DLL (crates/thief-mousefix) does
//! once it is called, minus the calls into the game, which go through the [`gameplay::Game`] trait.
//! Everything here is tested on Linux by `cargo test`; see README.md, Building.
#![forbid(unsafe_code)]
#![deny(warnings)]

pub mod cfmt;
pub mod conv;
pub mod fake;
pub mod gameplay;
pub mod menu;
pub mod mouse;
pub mod pe;
pub mod privacy;
pub mod settings;
pub mod sig;
pub mod signatures;
pub mod turn;

/// The mod's version, as the log, README.md and mod/modinfo.json have it (build.sh checks).
pub const VERSION: &str = "4.0.1";
