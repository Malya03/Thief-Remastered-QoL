// SPDX-License-Identifier: MPL-2.0
//! The game as the signatures found it: typed views of its data ([`Var`]), its functions, and
//! [`Live`], the [`Game`] the gameplay state runs on.

use core::ffi::{c_char, c_void, CStr};
use core::marker::PhantomData;
use core::ptr;
use core::sync::atomic::Ordering;
use std::ffi::CString;
use std::sync::OnceLock;

use mousefix_core::gameplay::{BindRow, Cmd, Flag, FloatVar, Game, ModeField};
use mousefix_core::pe::{Headers, Image};
use mousefix_core::sig::{Found, OPTION_CMDS};
use mousefix_core::signatures::Sig;

use super::hooks;
use super::sys::{self, func};
use crate::app;

/// A command handler: "+cmd" bind, val "1.0" on press, "0" on release.
pub type CmdFn = unsafe extern "C" fn(*mut c_char, *mut c_char, i32) -> *mut c_char;
/// A function of the game's that takes and returns nothing.
pub type VoidFn = unsafe extern "C" fn();
/// SDL_GetRelativeMouseState.
pub type GetRelativeFn = unsafe extern "C" fn(*mut f32, *mut f32) -> u32;
/// GetRawInputBuffer.
pub type RawBufferFn = unsafe extern "system" fn(*mut c_void, *mut u32, u32) -> u32;
/// The kex RmlUi file interface's Open.
pub type RmlOpenFn = unsafe extern "C" fn(*mut c_void, *const MsvcString) -> *mut MenuFile;
/// Its Close.
pub type RmlCloseFn = unsafe extern "C" fn(*mut c_void, *mut MenuFile);
type ConfigSetFn = unsafe extern "C" fn(*const c_char, i32, i64);
type ObjIntFn = unsafe extern "C" fn(i32) -> i32;
type ClimbBreakFn = unsafe extern "C" fn(i32, i32, i32);
type PtrFn = unsafe extern "C" fn(*mut c_void);
type PtrIntFn = unsafe extern "C" fn(*mut c_void) -> i32;
type BinderRunFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> *const c_char;
type BinderGetFn = unsafe extern "C" fn(*mut c_void, *mut i32);
type BinderSetFn = unsafe extern "C" fn(*mut c_void, i32, i32);
type BinderFirstFn = unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_char, i32);
type BinderAddFn = unsafe extern "C" fn(*mut c_void, *mut u8);

/// The kex RmlUi file handle: Open allocates it; Read, Seek, Tell and Length use only data, pos and
/// len; Close releases owner and frees it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MenuFile {
    /// The document.
    pub data: *const u8,
    /// The shared_ptr control block of data.
    pub owner: *mut c_void,
    /// The read position.
    pub pos: i64,
    /// The document's length.
    pub len: i64,
}

/// An MSVC std::string: the text inline (up to 15 bytes) or behind a pointer.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MsvcString {
    buf: [u8; 16],
    size: usize,
    cap: usize,
}

impl MsvcString {
    /// One pointing at `text` (`size` bytes, NUL after them; `cap` > 15 keeps it behind the pointer).
    pub fn pointing(text: *const u8, size: usize, cap: usize) -> MsvcString {
        let mut buf = [0; 16];
        if let Some(b) = buf.get_mut(..8) {
            b.copy_from_slice(&text.expose_provenance().to_le_bytes());
        }
        MsvcString { buf, size, cap }
    }

    /// The text of the string at `at` (a copy, at most 4096 bytes).
    pub fn text_at(at: usize) -> Vec<u8> {
        if at == 0 {
            return Vec::new();
        }
        // SAFETY: every caller passes a std::string of the game's: a path the menu asked for, a key
        // binding row's field (the row the game says waits for a key).
        let s = unsafe { Var::<MsvcString>::at(at) }.get();
        let text = if s.cap > 15 {
            usize::from_le_bytes(s.buf.get(..8).and_then(|b| b.try_into().ok()).unwrap_or([0; 8]))
        } else {
            at
        };
        if text == 0 {
            return Vec::new();
        }
        let p = ptr::with_exposed_provenance::<u8>(text);
        // SAFETY: a std::string's text has `size` bytes.
        unsafe { core::slice::from_raw_parts(p, s.size.min(4096)) }.to_vec()
    }
}

/// A `T` of the game's at a fixed address.
#[derive(Debug)]
pub struct Var<T> {
    addr: usize,
    _t: PhantomData<fn() -> T>,
}

impl<T> Clone for Var<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Var<T> {}

impl<T: Copy> Var<T> {
    /// The `T` at `addr`.
    ///
    /// # Safety
    /// `addr` must be valid for reads and writes of a `T` (unaligned is fine) for as long as the
    /// result is used: inside the game's image (where the signatures found it, a data section), or in
    /// an object of the game's while it keeps it.
    pub unsafe fn at(addr: usize) -> Var<T> {
        Var { addr, _t: PhantomData }
    }

    /// Reads it.
    pub fn get(self) -> T {
        // SAFETY: `Var::at`'s contract.
        unsafe { ptr::with_exposed_provenance::<T>(self.addr).read_unaligned() }
    }

    /// Writes it.
    pub fn set(self, v: T) {
        // SAFETY: `Var::at`'s contract.
        unsafe { ptr::with_exposed_provenance_mut::<T>(self.addr).write_unaligned(v) }
    }
}

/// A loaded PE image, read in place.
pub struct MemImage {
    base: usize,
    size: u32,
}

impl MemImage {
    /// The image loaded at `base` (a module handle) and its headers.
    pub fn new(base: usize) -> Option<(MemImage, Headers)> {
        if base == 0 {
            return None;
        }
        let probe = MemImage { base, size: 0x1000 }; // the headers' page
        let size = Headers::read(&probe)?.size_of_image;
        let img = MemImage { base, size };
        let hdr = Headers::read(&img)?;
        Some((img, hdr))
    }

    fn span(&self, rva: u32, len: usize) -> Option<*const u8> {
        let end = usize::try_from(rva).ok()?.checked_add(len)?;
        (end <= usize::try_from(self.size).ok()?)
            .then(|| ptr::with_exposed_provenance::<u8>(self.base.wrapping_add(usize::try_from(rva).unwrap_or(0))))
    }
}

impl Image for MemImage {
    fn base(&self) -> u64 {
        u64::try_from(self.base).unwrap_or(0)
    }

    fn read(&self, rva: u32, out: &mut [u8]) -> bool {
        let Some(src) = self.span(rva, out.len()) else { return false };
        // SAFETY: a loaded image maps all of SizeOfImage (headers and sections, contiguous at the section
        // alignment), readable; the span is inside it, and `out` is ours.
        unsafe { ptr::copy_nonoverlapping(src, out.as_mut_ptr(), out.len()) };
        true
    }

    fn code(&self, rva: u32, len: u32) -> Option<&[u8]> {
        let n = usize::try_from(len).ok()?;
        let src = self.span(rva, n)?;
        // SAFETY: as in read; code sections are not written while the image is scanned (the mod writes
        // them only after, on the same thread).
        Some(unsafe { core::slice::from_raw_parts(src, n) })
    }
}

/// What the mouse fix and the menu need, set once by the install, before any patch.
pub struct Core {
    /// The exe's base.
    pub base: usize,
    /// The game's head speed: the turn is divided by 0x6000 / it.
    pub head_speed: Var<i32>,
    /// SDL3's SDL_GetRelativeMouseState.
    pub get_relative: GetRelativeFn,
    /// The menu file interface's Open and Close.
    pub rml_open: RmlOpenFn,
    /// Close.
    pub rml_close: RmlCloseFn,
    /// USER32's GetRawInputBuffer, as SDL3 imports it.
    pub raw_buffer: RawBufferFn,
    /// SDL_Quit, as the exe imports it, if found.
    pub sdl_quit: Option<VoidFn>,
}

/// Set once by the install, before any patch.
pub static CORE: OnceLock<Core> = OnceLock::new();

/// What the gameplay options use, set once by their install, before their patches.
pub struct Options {
    /// The game's handlers of [`OPTION_CMDS`], in that order.
    pub orig: [CmdFn; 10],
    bow_vtbl: usize,
    binder_vtbl: usize,
    setup_input: VoidFn,
    make_mode: VoidFn,
    climb_state: VoidFn,
    climb_break: ClimbBreakFn,
    config_set: ConfigSetFn,
    on_ground: ObjIntFn,
    bind_redraw: PtrFn,
    player: Var<i32>,
    player_mode: Var<usize>,
    bow_service: Var<usize>,
    binder: Var<usize>,
    flags: [Var<i32>; 8],
    floats: [Var<f32>; 4],
    camera: Var<usize>,
    now_ms: Var<u32>,
    bind_row: Var<usize>,
    bind_started: Var<f64>,
    mode_fields: [usize; 4],
    row_command: usize,
    row_label: usize,
    row_filter: usize,
}

/// Set once by the options' install.
pub static OPTS: OnceLock<Options> = OnceLock::new();

const FLAGS: [Sig; 8] = [
    Sig::BowAttack,
    Sig::SwordOut,
    Sig::Blocking,
    Sig::BlockQueued,
    Sig::BowZoomOn,
    Sig::InputLock,
    Sig::Climbing,
    Sig::CreepHeld,
];
const FLOATS: [Sig; 4] = [Sig::BowZoom, Sig::ArmTime, Sig::ZoomOutStart, Sig::ZoomOutFrom];
const MODE_FIELDS: [Sig; 4] = [Sig::ModeJump, Sig::ModeSlow, Sig::ModeFast, Sig::ModeLeaning];
/// The mode number, an int: 7 is input off (the movement commands check it).
const MODE_NUMBER: usize = 0x24;

fn flag_index(f: Flag) -> usize {
    match f {
        Flag::BowAttack => 0,
        Flag::SwordOut => 1,
        Flag::Blocking => 2,
        Flag::BlockQueued => 3,
        Flag::BowZoomOn => 4,
        Flag::InputLock => 5,
        Flag::Climbing => 6,
        Flag::CreepHeld => 7,
    }
}

fn float_index(v: FloatVar) -> usize {
    match v {
        FloatVar::BowZoom => 0,
        FloatVar::ArmTime => 1,
        FloatVar::ZoomOutStart => 2,
        FloatVar::ZoomOutFrom => 3,
    }
}

fn field_index(f: ModeField) -> usize {
    match f {
        ModeField::Jump => 0,
        ModeField::Slow => 1,
        ModeField::Fast => 2,
        ModeField::Leaning => 3,
    }
}

fn offset(v: i64) -> usize {
    usize::try_from(v).unwrap_or(0)
}

impl Options {
    /// The options' view of the game.
    ///
    /// # Safety
    /// `f` must hold the signatures resolved against the exe loaded at `base` and passed by
    /// check_options (data in data sections, code where expected, the vtables and layouts checked);
    /// `bow_vtbl` the RVA it found; `orig` the handlers in the command tables.
    pub unsafe fn new(base: usize, f: &Found, bow_vtbl: u32, orig: [CmdFn; 10]) -> Option<Options> {
        let abs = |rva: u32| base.wrapping_add(usize::try_from(rva).unwrap_or(0));
        let data = |s: Sig| abs(f.rva(s));
        let code = |s: Sig| abs(f.at(s));
        // SAFETY (each Var::at below): the address is a variable in a data section of the exe, as the
        // signature's operand gave it, of the type the code that uses it has (this function's contract).
        Some(Options {
            orig,
            bow_vtbl: abs(bow_vtbl),
            binder_vtbl: data(Sig::BinderVtbl),
            // SAFETY: code, by signature, of this signature (this function's contract).
            setup_input: unsafe { func(data(Sig::SetupInputCall)) }?,
            // SAFETY: as above.
            make_mode: unsafe { func(data(Sig::ModeMake)) }?,
            // SAFETY: as above.
            climb_state: unsafe { func(code(Sig::ClimbState)) }?,
            // SAFETY: as above.
            climb_break: unsafe { func(code(Sig::ClimbBreak)) }?,
            // SAFETY: as above.
            config_set: unsafe { func(code(Sig::ConfigSet)) }?,
            // SAFETY: as above.
            on_ground: unsafe { func(code(Sig::OnGround)) }?,
            // SAFETY: as above.
            bind_redraw: unsafe { func(code(Sig::BindRedraw)) }?,
            // SAFETY: see above.
            player: unsafe { Var::at(data(Sig::Player)) },
            // SAFETY: see above.
            player_mode: unsafe { Var::at(data(Sig::PlayerMode)) },
            // SAFETY: see above.
            bow_service: unsafe { Var::at(data(Sig::BowService)) },
            // SAFETY: see above.
            binder: unsafe { Var::at(data(Sig::Binder)) },
            // SAFETY: see above.
            flags: FLAGS.map(|s| unsafe { Var::at(data(s)) }),
            // SAFETY: see above.
            floats: FLOATS.map(|s| unsafe { Var::at(data(s)) }),
            // SAFETY: see above.
            camera: unsafe { Var::at(data(Sig::Camera)) },
            // SAFETY: see above.
            now_ms: unsafe { Var::at(data(Sig::NowMs)) },
            // SAFETY: see above.
            bind_row: unsafe { Var::at(data(Sig::BindRow)) },
            // SAFETY: see above.
            bind_started: unsafe { Var::at(data(Sig::BindStarted)) },
            mode_fields: MODE_FIELDS.map(|s| offset(f.value(s))),
            row_command: offset(f.value(Sig::RowCommand)),
            row_label: offset(f.value(Sig::RowLabel)),
            row_filter: offset(f.value(Sig::RowFilter)),
        })
    }

    /// The input binder and its vtable, if the vtable is the one checked at install. Slots used: [12]
    /// runs a command line and returns its text, [22] registers a command table, [27] and [28] set and
    /// get the context (1: in game), [31] gives the first key a command is bound to.
    fn binder(&self) -> Option<(usize, usize)> {
        let obj = self.binder.get();
        if obj == 0 {
            return None;
        }
        // SAFETY: a COM-style object of the game's: its first field is its vtable.
        let vtbl = unsafe { Var::<usize>::at(obj) }.get();
        (vtbl == self.binder_vtbl).then_some((obj, vtbl))
    }

    /// The function in slot `i` of the checked vtable `vtbl`.
    ///
    /// # Safety
    /// `F` must be that slot's signature.
    unsafe fn slot<F: Copy>(vtbl: usize, i: usize) -> Option<F> {
        // SAFETY: the vtable was checked against the one in the exe, which has these slots.
        let addr = unsafe { Var::<usize>::at(vtbl.wrapping_add(8 * i)) }.get();
        // SAFETY: F is the slot's signature (this function's contract).
        unsafe { func::<F>(addr) }
    }

    /// The Bow script service, if its vtable is the one checked at install: [7] IsEquipped, [10] Abort.
    fn bow_call(&self, i: usize) -> Option<i32> {
        let obj = self.bow_service.get();
        if obj == 0 {
            return None;
        }
        // SAFETY: an object of the game's: its first field is its vtable.
        let vtbl = unsafe { Var::<usize>::at(obj) }.get();
        if vtbl != self.bow_vtbl {
            return None;
        }
        // SAFETY: IsEquipped and AbortAttack take the service and return an int.
        let f = unsafe { Self::slot::<PtrIntFn>(vtbl, i) }?;
        // SAFETY: the service's own method, on it.
        Some(unsafe { f(ptr::with_exposed_provenance_mut(obj)) })
    }

    fn mode_var<T: Copy>(&self, off: usize) -> Option<Var<T>> {
        let m = self.player_mode.get();
        // SAFETY: the player's mode, which the game allocates with the size the signatures gave, and
        // which holds every field the mod uses (checked at install: mode_ok).
        (m != 0).then(|| unsafe { Var::at(m.wrapping_add(off)) })
    }

    fn row(&self) -> Option<usize> {
        Some(self.bind_row.get()).filter(|&r| r != 0)
    }
}

fn opts() -> Option<&'static Options> {
    OPTS.get()
}

/// A NUL-terminated copy of `s` in N bytes (cut to fit).
fn cbuf<const N: usize>(s: &str) -> [u8; N] {
    let mut b = [0; N];
    for (d, c) in b.iter_mut().take(N.saturating_sub(1)).zip(s.bytes().filter(|&c| c != 0)) {
        *d = c;
    }
    b
}

fn cstr_text(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: a NUL-terminated string of the game's (every caller's source returns one).
    Some(unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

/// The game, for the gameplay state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Live;

impl Live {
    /// The zoom the bow multiplies the view by (the camera's [1]), with the options active.
    pub fn camera(self) -> Option<f32> {
        let o = opts()?;
        let cam = o.camera.get();
        // SAFETY: the camera's float array, [1] the zoom.
        (cam != 0).then(|| unsafe { Var::<f32>::at(cam.wrapping_add(4)) }.get())
    }
}

impl Game for Live {
    fn call(&mut self, cmd: Cmd, val: &str, x: i32) -> usize {
        let Some(o) = opts() else { return 0 };
        let Some(f) = OPTION_CMDS.iter().position(|c| c.3 == cmd).and_then(|i| o.orig.get(i)) else { return 0 };
        let mut name = cbuf::<32>(cmd.name());
        let mut v = cbuf::<16>(val);
        // SAFETY: the game's handler of this command (checked at install), called as the binder calls it,
        // with name and value strings that live through the call.
        let r = unsafe { f(name.as_mut_ptr().cast(), v.as_mut_ptr().cast(), x) };
        r.expose_provenance()
    }

    fn hop(&mut self, flat: bool) {
        hooks::HOP_FLAT.store(flat, Ordering::Relaxed);
        self.call(Cmd::Jump, "1.0", 1);
        hooks::HOP_FLAT.store(false, Ordering::Relaxed);
    }

    fn flag(&mut self, f: Flag) -> bool {
        opts().and_then(|o| o.flags.get(flag_index(f))).is_some_and(|v| v.get() != 0)
    }

    fn player(&mut self) -> i32 {
        opts().map_or(0, |o| o.player.get())
    }

    fn mode(&mut self) -> Option<usize> {
        opts().map(|o| o.player_mode.get()).filter(|&m| m != 0)
    }

    fn mode_field(&mut self, f: ModeField) -> u8 {
        opts().and_then(|o| o.mode_var::<u8>(*o.mode_fields.get(field_index(f))?)).map_or(0, Var::get)
    }

    fn set_mode_field(&mut self, f: ModeField, v: u8) {
        if let Some(var) = opts().and_then(|o| o.mode_var::<u8>(*o.mode_fields.get(field_index(f))?)) {
            var.set(v);
        }
    }

    fn mode_number(&mut self) -> i32 {
        opts().and_then(|o| o.mode_var::<i32>(MODE_NUMBER)).map_or(0, Var::get)
    }

    fn bow_equipped(&mut self) -> Option<bool> {
        opts()?.bow_call(7).map(|r| r != 0)
    }

    fn bow_abort(&mut self) -> i32 {
        opts().and_then(|o| o.bow_call(10)).unwrap_or(0)
    }

    fn climb_state(&mut self) {
        if let Some(o) = opts() {
            // SAFETY: the climb state update, which takes nothing (by signature).
            unsafe { (o.climb_state)() };
        }
    }

    fn climb_break(&mut self, obj: i32) {
        if let Some(o) = opts() {
            // SAFETY: the climb break (obj, push, x); push 0 lets go without the jump-off.
            unsafe { (o.climb_break)(obj, 0, 0) };
        }
    }

    fn block_grab(&mut self, obj: i32, until: i64) {
        hooks::REGRAB_UNTIL.store(until, Ordering::Relaxed);
        hooks::REGRAB_OBJ.store(obj, Ordering::Relaxed);
    }

    fn on_ground(&mut self, obj: i32) -> bool {
        // SAFETY: the game's on-ground check of an object.
        opts().is_some_and(|o| unsafe { (o.on_ground)(obj) } != 0)
    }

    fn config_set(&mut self, name: &str, value: i64) {
        let (Some(o), Ok(n)) = (opts(), CString::new(name)) else { return };
        // SAFETY: the Dark config setter: a NUL-terminated name, type 1 (int), the value.
        unsafe { (o.config_set)(n.as_ptr(), 1, value) };
    }

    fn now_ticks(&mut self) -> i64 {
        sys::now_ticks()
    }

    fn log(&mut self, line: &str) {
        app::log(line);
    }

    fn debug(&mut self, line: &str) {
        app::debug(line);
    }

    fn head_speed(&mut self) -> i32 {
        CORE.get().map_or(0x6000, |c| c.head_speed.get())
    }

    fn camera_zoom(&mut self) -> Option<f32> {
        self.camera()
    }

    fn set_camera_zoom(&mut self, z: f32) {
        let Some(o) = opts() else { return };
        let cam = o.camera.get();
        if cam != 0 {
            // SAFETY: as in camera.
            unsafe { Var::<f32>::at(cam.wrapping_add(4)) }.set(z);
        }
    }

    fn float(&mut self, v: FloatVar) -> f32 {
        opts().and_then(|o| o.floats.get(float_index(v))).map_or(0.0, |f| f.get())
    }

    fn set_float(&mut self, v: FloatVar, x: f32) {
        if let Some(f) = opts().and_then(|o| o.floats.get(float_index(v))) {
            f.set(x);
        }
    }

    fn now_ms(&mut self) -> u32 {
        opts().map_or(0, |o| o.now_ms.get())
    }

    fn binder(&mut self) -> bool {
        opts().and_then(Options::binder).is_some()
    }

    fn binder_run(&mut self, line: &str) -> Option<String> {
        let o = opts()?;
        let (obj, vtbl) = o.binder()?;
        let line = CString::new(line).ok()?;
        // SAFETY: slot 12 runs a command line and returns its text.
        let f = unsafe { Options::slot::<BinderRunFn>(vtbl, 12) }?;
        // SAFETY: the binder's own method, on it, with a NUL-terminated line.
        let r = unsafe { f(ptr::with_exposed_provenance_mut(obj), line.as_ptr()) };
        cstr_text(r)
    }

    fn binder_context(&mut self) -> i32 {
        let Some((obj, vtbl)) = opts().and_then(Options::binder) else { return 1 };
        let mut c = 1;
        // SAFETY: slot 28 gets the context into an int.
        let Some(f) = (unsafe { Options::slot::<BinderGetFn>(vtbl, 28) }) else { return 1 };
        // SAFETY: the binder's own method, on it, with an int to write.
        unsafe { f(ptr::with_exposed_provenance_mut(obj), &raw mut c) };
        c
    }

    fn set_binder_context(&mut self, c: i32) {
        let Some((obj, vtbl)) = opts().and_then(Options::binder) else { return };
        // SAFETY: slot 27 sets the context (context, 1).
        if let Some(f) = unsafe { Options::slot::<BinderSetFn>(vtbl, 27) } {
            // SAFETY: the binder's own method, on it.
            unsafe { f(ptr::with_exposed_provenance_mut(obj), c, 1) };
        }
    }

    fn binder_first_key(&mut self, cmd: &str) -> String {
        let Some((obj, vtbl)) = opts().and_then(Options::binder) else { return String::new() };
        let (Ok(cmd), mut out) = (CString::new(cmd), [0u8; 64]) else { return String::new() };
        // SAFETY: slot 31 writes the first key of a command into a buffer of the given size.
        let Some(f) = (unsafe { Options::slot::<BinderFirstFn>(vtbl, 31) }) else { return String::new() };
        // SAFETY: the binder's own method, on it, with the command and a 64-byte buffer.
        unsafe { f(ptr::with_exposed_provenance_mut(obj), cmd.as_ptr(), out.as_mut_ptr().cast(), 64) };
        cstr_text(out.as_ptr().cast()).unwrap_or_default()
    }

    fn binder_add_commands(&mut self) {
        let Some((obj, vtbl)) = opts().and_then(Options::binder) else { return };
        // SAFETY: slot 22 registers a command table.
        if let Some(f) = unsafe { Options::slot::<BinderAddFn>(vtbl, 22) } {
            // SAFETY: the binder's own method, on it, with the mod's table, which lives forever.
            unsafe { f(ptr::with_exposed_provenance_mut(obj), super::hooks::MOD_CMDS.as_ptr()) };
        }
    }

    fn setup_input(&mut self) {
        if let Some(o) = opts() {
            // SAFETY: the engine's input set-up, which takes nothing.
            unsafe { (o.setup_input)() };
        }
    }

    fn make_mode(&mut self) {
        if let Some(o) = opts() {
            // SAFETY: the game's call that makes the player's mode, which takes nothing.
            unsafe { (o.make_mode)() };
        }
    }

    fn bind_row(&mut self) -> Option<BindRow> {
        let o = opts()?;
        let row = o.row()?;
        // SAFETY: the key binding row waiting for a key: its filter int, at the offset its code uses.
        let filter = unsafe { Var::<i32>::at(row.wrapping_add(o.row_filter)) }.get();
        let command = MsvcString::text_at(row.wrapping_add(o.row_command));
        Some(BindRow { filter, command: String::from_utf8_lossy(&command).into_owned() })
    }

    fn bind_started(&mut self) -> f64 {
        opts().map_or(0.0, |o| o.bind_started.get())
    }

    fn redraw_row(&mut self, label: &str) {
        let Some(o) = opts() else { return };
        let Some(row) = o.row() else { return };
        let text = cbuf::<160>(label);
        let len = text.iter().position(|&c| c == 0).unwrap_or(0);
        // SAFETY: the row's label, a std::string at the offset its code uses.
        let field = unsafe { Var::<MsvcString>::at(row.wrapping_add(o.row_label)) };
        let saved = field.get();
        // The row draws itself anew from its label; the capture's end draws all rows with their own.
        field.set(MsvcString::pointing(text.as_ptr(), len, 160));
        // SAFETY: the row's redraw, on the row.
        unsafe { (o.bind_redraw)(ptr::with_exposed_provenance_mut(row)) };
        field.set(saved);
    }

    fn write_cfg(&mut self, text: &str) -> bool {
        app::write_cfg(text)
    }

    fn cfg_pending(&mut self, text: Option<&str>) {
        app::set_pending(text);
    }
}
