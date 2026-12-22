// SPDX-License-Identifier: MPL-2.0
//! Finding the game, checking it, and patching it. Every place written to is first checked to be
//! writable, so a failure leaves the game as it was instead of half patched.
// Function items to code addresses (thunk targets, table entries): there is no conversion but `as`.
#![allow(clippy::as_conversions, clippy::fn_to_numeric_cast_any)]

use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

use mousefix_core::pe::{find_import, Headers};
use mousefix_core::sig::{
    check_core, check_options, movie_patches, site_patch, thunk, Found, CAPTURE_KEEP_AT, CAPTURE_SITE,
    FIRST_OPTION, MOVIE_JUMP, OPTION_CMDS, SITES,
};
use mousefix_core::signatures::Sig;

use super::game::{CmdFn, Core, MemImage, Options, Var, CORE, OPTS};
use super::hooks::{self, MOD_CMDS};
use super::sys::{
    self, func, FlushInstructionCache, GetCurrentProcess, GetLastError, VirtualAlloc, VirtualProtect, MEM_COMMIT,
    MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_READWRITE,
};
use crate::app;

const THUNKS: usize = 0x1000;

/// Logs the Windows error code of the call that just failed; returns why for the status line.
fn win_error(why: &'static str) -> &'static str {
    app::log(&format!("{why}: Windows error {}", GetLastError()));
    why
}

fn protect(at: usize, n: usize, prot: u32) -> Option<u32> {
    let mut old = 0;
    // SAFETY: changes only the protection of pages of the game's image or the mod's thunks (every caller).
    let ok = unsafe { VirtualProtect(ptr::with_exposed_provenance_mut(at), n, prot, &raw mut old) };
    (ok != 0).then_some(old)
}

/// Whether the protection of n bytes at `at` can be made `prot` (it is put back at once).
fn can_protect(at: usize, n: usize, prot: u32) -> bool {
    protect(at, n, prot).is_some_and(|old| protect(at, n, old).is_some())
}

/// Writes `code` at `at` (the game's code).
fn poke(at: usize, code: &[u8]) -> Result<(), &'static str> {
    let old = protect(at, code.len(), PAGE_EXECUTE_READWRITE).ok_or_else(|| win_error("VirtualProtect failed"))?;
    // SAFETY: the bytes at `at` are the game's code, writable now; the main thread, which alone runs the
    // code patched, is here (see app::start).
    unsafe { ptr::copy_nonoverlapping(code.as_ptr(), ptr::with_exposed_provenance_mut(at), code.len()) };
    let _ = protect(at, code.len(), old);
    // SAFETY: flushes the bytes just written in this process.
    unsafe { FlushInstructionCache(GetCurrentProcess(), ptr::with_exposed_provenance(at), code.len()) };
    Ok(())
}

/// Points `len` bytes of whole instructions at `site` at a 14-byte thunk at `thunk_at` that jumps to
/// `target`: op 0xe8 calls it, 0xe9 jumps.
fn patch_site(site: usize, len: usize, op: u8, thunk_at: usize, target: usize) -> Result<(), &'static str> {
    let to = |a: usize| u64::try_from(a).unwrap_or(0);
    let code = site_patch(to(site), len, op, to(thunk_at)).ok_or("thunk out of rel32 range")?;
    let t = thunk(to(target));
    // SAFETY: the thunks page is the mod's own, read-write-execute until the install ends.
    unsafe { ptr::copy_nonoverlapping(t.as_ptr(), ptr::with_exposed_provenance_mut(thunk_at), t.len()) };
    poke(site, &code)
}

/// Swaps the pointer in a slot of the game's (an import, a vtable or a command table entry) atomically:
/// another thread may be calling through it.
fn swap_slot(slot: usize, new: usize) -> Option<usize> {
    let old = protect(slot, 8, PAGE_READWRITE)?;
    // SAFETY: an aligned pointer slot of the game's, writable now, which other threads only read.
    let atomic = unsafe { AtomicUsize::from_ptr(ptr::with_exposed_provenance_mut(slot)) };
    let prev = atomic.swap(new, Ordering::SeqCst);
    let _ = protect(slot, 8, old);
    Some(prev)
}

/// 14-byte absolute jump thunks within rel32 reach of the exe.
fn alloc_near(base: usize, size_of_image: u32) -> Option<usize> {
    let start = base.checked_add(usize::try_from(size_of_image).ok()?)?.checked_add(0xffff)? & !0xffff;
    (0..0x4000).map(|i| start + i * 0x1_0000).find_map(|a| {
        // SAFETY: asks for fresh memory at a free address (or fails); nothing is there yet.
        let p = unsafe { VirtualAlloc(ptr::with_exposed_provenance_mut(a), THUNKS, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) };
        (!p.is_null()).then(|| p.expose_provenance())
    })
}

fn read_ptr(at: usize) -> usize {
    // SAFETY: every caller reads a pointer slot of a loaded image (an import or a vtable entry).
    unsafe { Var::<usize>::at(at) }.get()
}

fn rva(a: u32) -> usize {
    usize::try_from(a).unwrap_or(0)
}

/// Patches the game: the mouse fix and the menu, then the gameplay options. The status ("active" or why
/// not), and whether the options are active.
pub fn install(skips: (bool, bool)) -> (&'static str, Result<(), &'static str>) {
    let mut options = Err("not installed");
    let status = match install_core(skips, &mut options) {
        Ok(()) => "active",
        Err(why) => why,
    };
    (status, options)
}

fn install_core(skips: (bool, bool), options: &mut Result<(), &'static str>) -> Result<(), &'static str> {
    let mut log = |l: String| app::log(&l);
    let base = sys::exe_base();
    let sdl = sys::module("SDL3.dll").ok_or("SDL3.dll not loaded")?;
    let get_relative = sys::proc_address(sdl, c"SDL_GetRelativeMouseState").unwrap_or(0);
    let raw_slot = MemImage::new(sdl)
        .and_then(|(img, hdr)| find_import(&img, &hdr, "USER32.dll", "GetRawInputBuffer"))
        .map(|r| sdl + rva(r))
        .ok_or("SDL3.dll does not import GetRawInputBuffer (SDL updated?)")?;
    let (img, hdr) = MemImage::new(base).ok_or("game exe headers not readable, nothing patched")?;
    let mut f = Found::scan(&img, &hdr).ok_or("game exe has no code section, nothing patched")?;
    if f.resolve(&img, &hdr, 0..FIRST_OPTION, &mut log) != 0 {
        return Err("game code not found (game updated, or patched already by another copy of this mod), nothing patched");
    }
    check_core(&img, &hdr, &f, Some(u64::try_from(get_relative).unwrap_or(0)), &mut log)?;
    let at = |s: Sig| base + rva(f.at(s));
    let rml_slots = base + rva(f.rva(Sig::RmlVtbl)) + 8; // RmlUi FileInterface [1] Open, [2] Close
    let thunks = alloc_near(base, hdr.size_of_image).ok_or_else(|| win_error("no memory near the exe for thunks"))?;
    // patch_site fails only on rel32 reach or VirtualProtect: rule out reach before anything is written
    if thunks + THUNKS - base > 0x7fff_0000 {
        return Err("thunks out of rel32 range, nothing patched");
    }
    if !can_protect(rml_slots, 16, PAGE_READWRITE) || !can_protect(raw_slot, 8, PAGE_READWRITE) {
        return Err(win_error("VirtualProtect failed on an import or menu table, nothing patched"));
    }
    if !SITES.iter().all(|&(s, len, _)| can_protect(at(s), len, PAGE_EXECUTE_READWRITE)) {
        return Err(win_error("VirtualProtect failed on a mouse site, nothing patched"));
    }
    let quit_slot = find_import(&img, &hdr, "SDL3.dll", "SDL_Quit").map(|r| base + rva(r));
    // SAFETY (the four below): each address is the function its slot or export names, of that signature.
    let core = Core {
        base,
        // SAFETY: the turn divisor's int, in a data section (by signature).
        head_speed: unsafe { Var::at(base + rva(f.rva(Sig::TurnDivisor))) },
        // SAFETY: SDL_GetRelativeMouseState, checked to be what the poll's import slot holds.
        get_relative: unsafe { func(get_relative) }.ok_or("SDL_GetRelativeMouseState not found, nothing patched")?,
        // SAFETY: the menu file table's Open, checked against its signature.
        rml_open: unsafe { func(read_ptr(rml_slots)) }.ok_or("menu file table empty, nothing patched")?,
        // SAFETY: its Close.
        rml_close: unsafe { func(read_ptr(rml_slots + 8)) }.ok_or("menu file table empty, nothing patched")?,
        // SAFETY: GetRawInputBuffer, as SDL3 imports it.
        raw_buffer: unsafe { func(read_ptr(raw_slot)) }.ok_or("SDL3's GetRawInputBuffer import empty, nothing patched")?,
        // SAFETY: SDL_Quit, as the exe imports it.
        sdl_quit: quit_slot.and_then(|s| unsafe { func(read_ptr(s)) }),
    };
    let zoom_at = core.base + rva(f.rva(Sig::Zoom));
    if CORE.set(core).is_err() {
        return Err("installed twice, nothing patched");
    }

    // Close before Open: Close must know every document Open edits.
    let menu = swap_slot(rml_slots + 8, (hooks::hook_rml_close as *const ()).addr())
        .and_then(|_| swap_slot(rml_slots, (hooks::hook_rml_open as *const ()).addr()));
    if menu.is_none() {
        return Err(win_error("VirtualProtect failed on the menu file table, nothing patched"));
    }
    let targets: [usize; 5] = [
        (hooks::hook_get_relative as *const ()).addr(),
        (hooks::thief_mousefix_axis_x_tramp as *const ()).addr(),
        (hooks::thief_mousefix_axis_y_tramp as *const ()).addr(),
        (hooks::thief_mousefix_turn_tramp as *const ()).addr(),
        (hooks::thief_mousefix_fov_tramp as *const ()).addr(),
    ];
    for (i, (&(s, len, name), target)) in SITES.iter().zip(targets).enumerate() {
        if let Err(why) = patch_site(at(s), len, 0xe8, thunks + 16 * i, target) {
            app::log(&format!("{name}: the menu hooks and {i} of {} mouse sites are patched", SITES.len()));
            return Err(why);
        }
    }
    *options = install_options(&img, &hdr, &mut f, thunks + 16 * SITES.len(), skips);
    if protect(thunks, THUNKS, PAGE_EXECUTE_READ).is_none() {
        win_error("VirtualProtect failed on the thunks (they stay writable)");
    }
    // The zoom already there needs the same factor: set_fov's, when it ran before this (it runs at renderer
    // start only if the config sets fov), or the default 1.0 (fov 90).
    // SAFETY: the zoom float, in a data section (by signature).
    let zoom = unsafe { Var::<f32>::at(zoom_at) };
    let scaled = mousefix_core::conv::f64_to_f32(f64::from(zoom.get()) * mousefix_core::turn::FOV_ZOOM_SCALE);
    app::debug(&format!("F {} {}", zoom.get(), scaled));
    zoom.set(scaled);

    if quit_slot.and_then(|s| swap_slot(s, (hooks::hook_sdl_quit as *const ()).addr())).is_none() {
        app::log("SDL_Quit import not found: settings changed just before a quit are saved at process exit");
    }
    swap_slot(raw_slot, (hooks::hook_get_raw_input_buffer as *const ()).addr())
        .ok_or_else(|| win_error("VirtualProtect failed on SDL3's import table (mouse patches are active)"))?;
    Ok(())
}

/// The gameplay options; their six thunks go at `thunks`.
fn install_options(
    img: &MemImage,
    hdr: &Headers,
    f: &mut Found,
    thunks: usize,
    (logos, intro): (bool, bool),
) -> Result<(), &'static str> {
    let mut log = |l: String| app::log(&l);
    let plan = check_options(img, hdr, f, &mut log)?;
    let base = CORE.get().map_or(0, |c| c.base);
    let slots = plan.slots.map(|s| base + rva(s));
    if !slots.iter().all(|&s| can_protect(s, 8, PAGE_READWRITE)) {
        return Err(win_error("VirtualProtect failed on a command table, gameplay options off"));
    }
    let at = |s: Sig| base + rva(f.at(s));
    let sites: [(usize, usize, u8, usize); 6] = [
        (at(Sig::SetupInputCall), 5, 0xe8, (hooks::hook_setup_input as *const ()).addr()),
        (at(Sig::BowZoomFn), 7, 0xe9, (hooks::bow_zoom as *const ()).addr()),
        (at(Sig::ClimbGrab), 6, 0xe9, (hooks::thief_mousefix_grab_tramp as *const ()).addr()),
        (at(Sig::CaptureFilter) + rva(CAPTURE_SITE), 10, 0xe9, (hooks::thief_mousefix_capture_tramp as *const ()).addr()),
        (at(Sig::ModeMake), 5, 0xe8, (hooks::hook_make_mode as *const ()).addr()),
        (at(Sig::ModeMakeInit), 5, 0xe8, (hooks::hook_make_mode as *const ()).addr()),
    ];
    let movies = [at(Sig::SkipLogos) + rva(MOVIE_JUMP), at(Sig::SkipIntro) + rva(MOVIE_JUMP)];
    if !sites.iter().map(|s| s.0).chain(movies).all(|s| can_protect(s, 10, PAGE_EXECUTE_READWRITE)) {
        return Err(win_error("VirtualProtect failed on the game's code, gameplay options off"));
    }
    let mut orig: [Option<CmdFn>; 10] = [None; 10];
    for (o, &s) in orig.iter_mut().zip(&slots) {
        // SAFETY: a command table entry's handler (checked against its signature by check_options).
        *o = unsafe { func(read_ptr(s)) };
    }
    let orig = orig.map(|o| o.ok_or("command handler missing, gameplay options off"));
    let orig = [orig[0]?, orig[1]?, orig[2]?, orig[3]?, orig[4]?, orig[5]?, orig[6]?, orig[7]?, orig[8]?, orig[9]?];
    // SAFETY: `f` was resolved against this exe and passed check_options just above.
    let opts = unsafe { Options::new(base, f, plan.bow_vtbl, orig) }.ok_or("game function missing, gameplay options off")?;
    if OPTS.set(opts).is_err() {
        return Err("installed twice, gameplay options off");
    }
    MOD_CMDS.fill();
    let set = |a: &AtomicUsize, v: usize| a.store(v, Ordering::SeqCst);
    set(&hooks::GRAB_RESUME, at(Sig::ClimbGrab) + 6);
    set(&hooks::CAPTURE_BIND, at(Sig::CaptureFilter) + rva(CAPTURE_SITE) + 10);
    set(&hooks::CAPTURE_END, base + rva(f.rva(Sig::CaptureFilter)));
    set(&hooks::CAPTURE_KEEP, at(Sig::CaptureKeep) + rva(CAPTURE_KEEP_AT));
    hooks::CAPTURE_NAME.store(i32::try_from(f.value(Sig::CaptureName)).unwrap_or(0), Ordering::SeqCst);
    hooks::CAPTURE_MODS.store(i32::try_from(f.value(Sig::CaptureMods)).unwrap_or(0), Ordering::SeqCst);
    for (&slot, &(_, _, _, cmd)) in slots.iter().zip(OPTION_CMDS.iter()) {
        swap_slot(slot, hooks::command_hook(cmd) as usize)
            .ok_or_else(|| win_error("VirtualProtect failed on a command table, gameplay options off"))?;
    }
    for (i, &(site, len, op, target)) in sites.iter().enumerate() {
        // only a rel32 reach, which the install ruled out: the protections were checked above
        patch_site(site, len, op, thunks + 16 * i, target)?;
    }
    // Skip Intro Logos and Skip Intro Movie. A video that still plays is no reason to turn the rest off.
    for (rva_at, code, what) in movie_patches(f, logos, intro) {
        if let Err(why) = poke(base + rva(rva_at), code) {
            app::log(&format!("{what}: {why}"));
        }
    }
    Ok(())
}

