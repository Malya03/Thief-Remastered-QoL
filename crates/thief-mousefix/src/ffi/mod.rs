// SPDX-License-Identifier: MPL-2.0
//! Everything that touches raw memory, Win32 or the game's code: the one module allowed unsafe code.
//! Each unsafe block holds one unsafe operation and says why it is sound (`SAFETY:`); the rest of the
//! crate sees typed, safe wrappers.
//!
//! - [`sys`]: the Win32 declarations, and safe wrappers of the calls the crate needs.
//! - [`game`]: the game's data and functions, as the signatures found them ([`Live`] is the
//!   [`Game`](mousefix_core::gameplay::Game) the gameplay state runs on).
//! - [`hooks`]: the functions the patched game calls, and the assembly trampolines.
//! - [`install`]: finding the game, checking it, and patching it.
//! - [`exports`]: DllMain, MousefixStart, ScriptModuleInit / ScriptModuleTerm.
#![deny(clippy::undocumented_unsafe_blocks, clippy::multiple_unsafe_ops_per_block, unsafe_op_in_unsafe_fn)]

mod exports;
mod game;
mod hooks;
mod install;
mod sys;
#[cfg(test)]
mod tests;

pub use game::Live;
pub use install::install;
pub use sys::{
    debug_string, exe_time_stamp, local_time, module_path, modules, now_ticks, os_version, own_path, pin_module,
    sdl_version, thread_id, ticks_per_second, windows_dir, wine_version,
};
