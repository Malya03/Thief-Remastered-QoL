// SPDX-License-Identifier: MPL-2.0
//! Windows tests (`cargo test --target x86_64-pc-windows-gnu`, run in Wine): the in-memory image reader
//! on a loaded image, and every signature against the real game exe as Windows maps it (GAME_EXE).

use core::ptr;

use mousefix_core::gameplay::Game;
use mousefix_core::pe::{find_import, Image};
use mousefix_core::sig::{self, Found, BOW_VTBL_KNOWN, FIRST_OPTION};
use mousefix_core::signatures::SIGNATURES;

use super::game::{Live, MemImage, Var};
use super::hooks;
use super::sys::{self, VirtualProtect, PAGE_READWRITE};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut core::ffi::c_void, flags: u32) -> sys::Handle;
}
const DONT_RESOLVE_DLL_REFERENCES: u32 = 1;

#[test]
fn reads_its_own_image() {
    let (img, hdr) = MemImage::new(sys::exe_base()).unwrap();
    assert!(hdr.text().is_some() && hdr.size_of_image > 0x1000);
    assert!(find_import(&img, &hdr, "KERNEL32.dll", "GetLastError").is_some());
    let mut b = [0u8; 2];
    assert!(img.read(0, &mut b) && b == *b"MZ");
    assert!(!img.read(hdr.size_of_image - 1, &mut b)); // past the end
}

/// The game's jump handler, which the mod calls with the state taken, runs the climb grab check.
#[test]
fn no_grab_after_a_detach_with_the_state_taken() {
    let _taken = crate::app::MOD.lock().unwrap();
    assert_eq!(hooks::grab_blocked(1), 0);
    Live.block_grab(1, i64::MAX);
    assert_eq!((hooks::grab_blocked(1), hooks::grab_blocked(2), hooks::grab_blocked(0)), (1, 0, 0));
    Live.block_grab(1, sys::now_ticks());
    assert_eq!(hooks::grab_blocked(1), 0); // over
}

/// Applies the exe's base relocations, which a mapping that runs nothing leaves undone.
fn relocate(img: &MemImage, base: usize, image_base: u64, relocs: (u32, u32), size: u32) {
    let delta = u64::try_from(base).unwrap().wrapping_sub(image_base);
    if delta == 0 {
        return;
    }
    let mut old = 0;
    // SAFETY: the test's own mapping of the exe, all of it.
    let ok = unsafe { VirtualProtect(ptr::with_exposed_provenance_mut(base), usize::try_from(size).unwrap(), PAGE_READWRITE, &raw mut old) };
    assert_ne!(ok, 0);
    let (mut at, end) = (relocs.0, relocs.0 + relocs.1);
    while at < end {
        let page = sig_u32(img, at);
        let block = sig_u32(img, at + 4);
        for i in 0..(block.saturating_sub(8)) / 2 {
            let mut e = [0u8; 2];
            assert!(img.read(at + 8 + 2 * i, &mut e));
            let e = u16::from_le_bytes(e);
            if e >> 12 == 10 {
                let addr = base + usize::try_from(page + u32::from(e & 0xfff)).unwrap();
                // SAFETY: a pointer slot of the mapping, writable now.
                let v = unsafe { Var::<u64>::at(addr) };
                v.set(v.get().wrapping_add(delta));
            }
        }
        at += block.max(8);
    }
}

fn sig_u32(img: &MemImage, at: u32) -> u32 {
    let mut b = [0u8; 4];
    assert!(img.read(at, &mut b));
    u32::from_le_bytes(b)
}

#[test]
fn signatures_on_the_mapped_game_exe() {
    let Ok(path) = std::env::var("GAME_EXE") else {
        eprintln!("GAME_EXE not set: the real exe's signatures are not checked");
        return;
    };
    let path = if path.starts_with('/') { format!("Z:{}", path.replace('/', "\\")) } else { path };
    let w = sys::wide(&path);
    // SAFETY: maps the exe as an image without running anything of it.
    let m = unsafe { LoadLibraryExW(w.as_ptr(), ptr::null_mut(), DONT_RESOLVE_DLL_REFERENCES) };
    assert!(!m.is_null(), "could not map {path}");
    let base = m.addr();
    let (img, hdr) = MemImage::new(base).unwrap();
    relocate(&img, base, hdr.image_base, hdr.relocs, hdr.size_of_image);
    let mut log = |l: String| println!("{l}");
    let mut f = Found::scan(&img, &hdr).unwrap();
    assert_eq!(f.resolve(&img, &hdr, 0..FIRST_OPTION, &mut log), 0);
    sig::check_core(&img, &hdr, &f, None, &mut log).unwrap();
    let plan = sig::check_options(&img, &hdr, &mut f, &mut log).unwrap();
    assert_eq!(plan.bow_vtbl, BOW_VTBL_KNOWN);
    for (v, s) in f.values().iter().zip(SIGNATURES.iter()) {
        assert_eq!(*v, s.known, "{}", s.name);
    }
    println!("signatures: all {} match build 27330325 in the mapped exe", SIGNATURES.len());
}
