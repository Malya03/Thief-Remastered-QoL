// SPDX-License-Identifier: MPL-2.0
//! Links the Windows DLL without a C runtime: its entry point is DllMain, and it imports only
//! kernel32. Its entry point (loader.rs) is not an export.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        for arg in ["-nostartfiles", "-nostdlib", "-Wl,-e,thief_dxgi_entry", "-lkernel32"] {
            println!("cargo:rustc-cdylib-link-arg={arg}");
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}
