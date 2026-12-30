// SPDX-License-Identifier: MPL-2.0
//! The functions the patched game calls: the poll, the look bindings' values, the turn, the menu file
//! interface, SDL_Quit, SDL's raw input reads, the command handlers and the mod's commands, and the
//! assembly trampolines that go between the game's registers and them.

use core::cell::UnsafeCell;
use core::ffi::{c_char, c_void, CStr};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicUsize, Ordering};
use std::sync::Mutex;

use mousefix_core::gameplay::{Cmd, Game, ModeField, Route};
use mousefix_core::menu::Page;

use super::game::{CmdFn, Live, MenuFile, MsvcString, CORE};
use super::sys::{GetLastError, ERROR_INSUFFICIENT_BUFFER};
use crate::app::{self, with_state};

/// Where grab_tramp goes on: the grab check, past the 6 bytes it runs.
pub static GRAB_RESUME: AtomicUsize = AtomicUsize::new(0);
/// Where capture_tramp goes on: the binding of a key the filter took.
pub static CAPTURE_BIND: AtomicUsize = AtomicUsize::new(0);
/// The capture's end, for a key the filter did not take.
pub static CAPTURE_END: AtomicUsize = AtomicUsize::new(0);
/// The capture's wait, for a key capture_key holds back.
pub static CAPTURE_KEEP: AtomicUsize = AtomicUsize::new(0);
/// Safe Detach: the object that is to grab no rope or ladder (0: none) until the tick below.
pub static REGRAB_OBJ: AtomicI32 = AtomicI32::new(0);
/// See [`REGRAB_OBJ`]. Both on the game's main thread only.
pub static REGRAB_UNTIL: AtomicI64 = AtomicI64::new(0);
/// Whether a hop that is to grab no ledge is being made (`Game::hop`).
pub static HOP_FLAT: AtomicBool = AtomicBool::new(false);
/// The key's name, from rbp.
pub static CAPTURE_NAME: AtomicI32 = AtomicI32::new(0);
/// The modifiers held, from r15.
pub static CAPTURE_MODS: AtomicI32 = AtomicI32::new(0);
/// set_fov's zoom factor: 4/3, so the Field of View option is the horizontal FOV of a 16:9 screen.
static FOV_ZOOM_SCALE: f64 = mousefix_core::turn::FOV_ZOOM_SCALE;

// Trampolines are entered by a call from the patch site, so rsp is 8 mod 16 on entry.
core::arch::global_asm!(
    ".text",
    ".p2align 4",
    ".globl thief_mousefix_axis_x_tramp",
    "thief_mousefix_axis_x_tramp:",
    "    movl %r14d, %ecx", // stock value, as the game computes it
    "    sarl $1, %ecx",
    "    movswl %di, %eax",
    "    subl %ecx, %eax",
    "    movl %eax, %ecx",
    "    xorl %edx, %edx",
    "    subq $40, %rsp",
    "    call {axis_value}", // float in xmm0, like the replaced cvtdq2ps
    "    addq $40, %rsp",
    "    ret",
    ".p2align 4",
    ".globl thief_mousefix_axis_y_tramp",
    "thief_mousefix_axis_y_tramp:",
    "    movl %r12d, %ecx",
    "    sarl $1, %ecx",
    "    movswl %r15w, %eax",
    "    subl %ecx, %eax",
    "    movl %eax, %ecx",
    "    movl $1, %edx",
    "    subq $40, %rsp",
    "    call {axis_value}",
    "    addq $40, %rsp",
    "    ret",
    // Keeps every register but si, bx, ax as the game left them.
    ".p2align 4",
    ".globl thief_mousefix_turn_tramp",
    "thief_mousefix_turn_tramp:",
    "    pushq %rcx",
    "    pushq %rdx",
    "    pushq %r8",
    "    pushq %r9",
    "    pushq %r10",
    "    pushq %r11",
    "    subq $0x88, %rsp",
    "    movups %xmm0, 0x28(%rsp)",
    "    movups %xmm1, 0x38(%rsp)",
    "    movups %xmm2, 0x48(%rsp)",
    "    movups %xmm3, 0x58(%rsp)",
    "    movups %xmm4, 0x68(%rsp)",
    "    movups %xmm5, 0x78(%rsp)",
    "    movaps %xmm3, %xmm0",
    "    movaps %xmm2, %xmm1",
    "    leaq 0x20(%rsp), %r8",
    "    call {turn_units}",
    "    movl 0x20(%rsp), %eax",
    "    addw %ax, %si",
    "    movl 0x24(%rsp), %eax",
    "    subw %ax, %bx",
    "    movups 0x28(%rsp), %xmm0",
    "    movups 0x38(%rsp), %xmm1",
    "    movups 0x48(%rsp), %xmm2",
    "    movups 0x58(%rsp), %xmm3",
    "    movups 0x68(%rsp), %xmm4",
    "    movups 0x78(%rsp), %xmm5",
    "    addq $0x88, %rsp",
    "    popq %r11",
    "    popq %r10",
    "    popq %r9",
    "    popq %r8",
    "    popq %rdx",
    "    popq %rcx",
    "    ret",
    ".p2align 4",
    ".globl thief_mousefix_fov_tramp",
    "thief_mousefix_fov_tramp:",
    "    movsd {fov_scale}(%rip), %xmm2",
    "    ret",
    // Jumped to from the climb grab check's first 6 bytes (mov rax, rsp; mov [rax+8], ecx), so the stack
    // is as at its entry. Returns 0 ("no grab") for the object Safe Detach let go, else runs those two
    // instructions and goes on in the game's function.
    ".p2align 4",
    ".globl thief_mousefix_grab_tramp",
    "thief_mousefix_grab_tramp:",
    "    pushq %rcx",
    "    pushq %rdx",
    "    pushq %r8",
    "    pushq %r9",
    "    subq $0x68, %rsp",
    "    movups %xmm0, 0x20(%rsp)",
    "    movups %xmm1, 0x30(%rsp)",
    "    movups %xmm2, 0x40(%rsp)",
    "    movups %xmm3, 0x50(%rsp)",
    "    call {grab_blocked}",
    "    movups 0x20(%rsp), %xmm0",
    "    movups 0x30(%rsp), %xmm1",
    "    movups 0x40(%rsp), %xmm2",
    "    movups 0x50(%rsp), %xmm3",
    "    addq $0x68, %rsp",
    "    popq %r9",
    "    popq %r8",
    "    popq %rdx",
    "    popq %rcx",
    "    testl %eax, %eax",
    "    jz .Lthief_mousefix_grab_go",
    "    xorl %eax, %eax",
    "    ret",
    ".Lthief_mousefix_grab_go:",
    "    movq %rsp, %rax",
    "    movl %ecx, 8(%rax)",
    "    jmp *{grab_resume}(%rip)",
    // Jumped to from the binder's key capture in place of: call rax (the menu's filter for the key); test
    // eax, eax; je end. The stack is as in the capture function's body. A key the filter takes goes to
    // capture_key, which can have the capture ignore it and wait on.
    ".p2align 4",
    ".globl thief_mousefix_capture_tramp",
    "thief_mousefix_capture_tramp:",
    "    call *%rax",
    "    testl %eax, %eax",
    "    jz .Lthief_mousefix_capture_end",
    "    movslq {capture_name}(%rip), %rcx",
    "    addq %rbp, %rcx",
    "    movslq {capture_mods}(%rip), %rdx",
    "    addq %r15, %rdx",
    "    call {capture_key}",
    "    testl %eax, %eax",
    "    jz .Lthief_mousefix_capture_bind",
    "    jmp *{capture_keep}(%rip)",
    ".Lthief_mousefix_capture_end:",
    "    jmp *{capture_end}(%rip)",
    ".Lthief_mousefix_capture_bind:",
    "    jmp *{capture_bind}(%rip)",
    axis_value = sym axis_value,
    turn_units = sym turn_units,
    fov_scale = sym FOV_ZOOM_SCALE,
    grab_blocked = sym grab_blocked,
    grab_resume = sym GRAB_RESUME,
    capture_name = sym CAPTURE_NAME,
    capture_mods = sym CAPTURE_MODS,
    capture_key = sym capture_key,
    capture_keep = sym CAPTURE_KEEP,
    capture_end = sym CAPTURE_END,
    capture_bind = sym CAPTURE_BIND,
    options(att_syntax),
);

unsafe extern "C" {
    /// Look x: the binder's value from [`axis_value`].
    pub fn thief_mousefix_axis_x_tramp();
    /// Look y.
    pub fn thief_mousefix_axis_y_tramp();
    /// The turn, from [`turn_units`].
    pub fn thief_mousefix_turn_tramp();
    /// set_fov's factor.
    pub fn thief_mousefix_fov_tramp();
    /// The climb grab check, through [`grab_blocked`].
    pub fn thief_mousefix_grab_tramp();
    /// The key capture's filter, through [`capture_key`].
    pub fn thief_mousefix_capture_tramp();
}

/// A NUL-terminated string the game passed, as text ("" for NULL).
fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: the game passes NUL-terminated strings (command values, key names).
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// Replaces the poll's SDL_GetRelativeMouseState call: same result, plus a copy for the binder.
pub extern "C" fn hook_get_relative(x: *mut f32, y: *mut f32) -> u32 {
    let Some(core) = CORE.get() else { return 0 };
    let (mut dx, mut dy) = (0.0f32, 0.0f32);
    // SAFETY: SDL3's SDL_GetRelativeMouseState (the import this call replaced), given two floats.
    let buttons = unsafe { (core.get_relative)(&raw mut dx, &raw mut dy) };
    app::poll([dx, dy]);
    if !x.is_null() {
        // SAFETY: the caller's float, as SDL would write it.
        unsafe { x.write(dx) };
    }
    if !y.is_null() {
        // SAFETY: as above.
        unsafe { y.write(dy) };
    }
    buttons
}

/// Binder value for mouse_axisx (axis 0) or mouse_axisy (axis 1); stock = clamped cursor offset.
extern "C" fn axis_value(stock: i32, axis: i32) -> f32 {
    app::axis(stock, usize::try_from(axis).unwrap_or(0))
}

/// yaw/pitch arrive as degrees * -32768 / scale, already divided by 0x6000 / head_speed; the game
/// divides by 180 and truncates. `out` gets the units, rounded with the remainder carried.
extern "C" fn turn_units(yaw: f32, pitch: f32, out: *mut i32) {
    let speed = CORE.get().map_or(0x6000, |c| c.head_speed.get());
    let [u0, u1] = app::turn(yaw, pitch, speed);
    // SAFETY: turn_tramp passes two ints on its stack.
    unsafe { out.write(u0) };
    // SAFETY: as above, the second.
    unsafe { out.wrapping_add(1).write(u1) };
}

/// From grab_tramp: whether the climb grab check is to find nothing for obj. Not through the state, which
/// is taken when the game's jump handler checks.
pub extern "C" fn grab_blocked(obj: i32) -> i32 {
    if HOP_FLAT.load(Ordering::Relaxed) {
        // The jump handler has set jump held and checks for a ledge next, right after this check.
        Live.set_mode_field(ModeField::Jump, 0);
    }
    i32::from(
        obj != 0
            && obj == REGRAB_OBJ.load(Ordering::Relaxed)
            && super::sys::now_ticks() < REGRAB_UNTIL.load(Ordering::Relaxed),
    )
}

/// From capture_tramp: whether the capture is to ignore the key and wait on.
extern "C" fn capture_key(key: *const c_char, modifiers: *mut u32) -> i32 {
    if modifiers.is_null() {
        return 0;
    }
    let key = text(key);
    // SAFETY: the capture's modifier mask (r15 + its offset), an unsigned of its stack frame.
    let mut mods = unsafe { modifiers.read() };
    let keep = with_state(|st, g| st.capture_key(g, &key, &mut mods)).unwrap_or(false);
    // SAFETY: as above.
    unsafe { modifiers.write(mods) };
    i32::from(keep)
}

/// Replaces the engine's call that sets up input: the mod's commands first, then the default keys.
pub extern "C" fn hook_setup_input() {
    if with_state(|st, g| st.hook_setup_input(g)).is_none() {
        Live.setup_input();
    }
}

/// Replaces the bow zoom update (active: drawing or held; pull: how far).
pub extern "C" fn bow_zoom(active: i32, pull: f32) {
    with_state(|st, g| st.bow_zoom(g, active != 0, pull));
}

/// Stands in for the two calls that make the player's mode: a load, a new mission.
pub extern "C" fn hook_make_mode() {
    if with_state(|st, g| st.hook_make_mode(g)).is_none() {
        Live.make_mode();
    }
}

fn command(cmd: Cmd, val: *const c_char, x: i32) -> *mut c_char {
    let v = text(val);
    let r = with_state(|st, g| st.command(g, cmd, &v, x)).unwrap_or_else(|| Live.call(cmd, &v, x));
    ptr::with_exposed_provenance_mut(r)
}

macro_rules! command_hooks {
    ($($hook:ident: $cmd:ident),* $(,)?) => {
        $(
            extern "C" fn $hook(_name: *mut c_char, val: *mut c_char, x: i32) -> *mut c_char {
                command(Cmd::$cmd, val, x)
            }
        )*
        /// The mod's handler of a wrapped command.
        pub fn command_hook(cmd: Cmd) -> CmdFn {
            match cmd {
                $(Cmd::$cmd => $hook,)*
            }
        }
    };
}

command_hooks! {
    hook_block: Block,
    hook_use: Use,
    hook_jump: Jump,
    hook_lean_left: LeanLeft,
    hook_lean_right: LeanRight,
    hook_lean_forward: LeanForward,
    hook_creep: Creep,
    hook_forward: Forward,
    hook_joyforward: JoyForward,
    hook_runon: RunOn,
}

/// +mousefix_zoom: zoom while held.
pub extern "C" fn zoom_command(_name: *mut c_char, val: *mut c_char, _x: i32) -> *mut c_char {
    let v = text(val);
    with_state(|st, _| st.zoom_command(&v));
    ptr::null_mut()
}

/// +mousefix_detach: Rope/Ladder Safe Detach.
pub extern "C" fn detach_command(_name: *mut c_char, val: *mut c_char, _x: i32) -> *mut c_char {
    let v = text(val);
    with_state(|st, g| st.detach_command(g, &v));
    ptr::null_mut()
}

/// The mod's command table: +mousefix_zoom, +mousefix_detach, the end (an empty entry). Each entry is
/// 0x98 bytes: the name at 0, its value at 0x20, the handler at 0x68, as the engine's own.
pub struct ModCmds(UnsafeCell<[[u8; 0x98]; 3]>);

// SAFETY: written once by the install (on the main thread, before the binder is given it), then read
// by the engine only.
unsafe impl Sync for ModCmds {}

/// The table the binder registers.
pub static MOD_CMDS: ModCmds = ModCmds(UnsafeCell::new([[0; 0x98]; 3]));

impl ModCmds {
    /// Its address, for the binder.
    pub fn as_ptr(&self) -> *mut u8 {
        self.0.get().cast()
    }

    /// Fills it, once, before the binder can see it.
    pub fn fill(&self) {
        let mut t = [[0u8; 0x98]; 3];
        let entries: [(&[u8], CmdFn); 2] = [(b"mousefix_zoom", zoom_command), (b"mousefix_detach", detach_command)];
        for (e, (name, handler)) in t.iter_mut().zip(entries) {
            for (d, s) in e.iter_mut().zip(name) {
                *d = *s;
            }
            if let Some(v) = e.get_mut(0x20) {
                *v = b'0'; // its value, as the engine's own entries have
            }
            if let Some(h) = e.get_mut(0x68..0x70) {
                #[allow(clippy::as_conversions, clippy::fn_to_numeric_cast_any)] // a handler's address
                h.copy_from_slice(&(handler as usize).to_le_bytes());
            }
        }
        // SAFETY: the install runs once, on the main thread, before the binder is given the table.
        unsafe { self.0.get().write(t) };
    }
}

/// Open menu documents served from an edited copy, which Close frees.
static EDITED: Mutex<Vec<(usize, Box<[u8]>)>> = Mutex::new(Vec::new());

/// Serves an opened menu document from `text`; false if it cannot.
fn serve(f: *mut MenuFile, text: Vec<u8>) -> bool {
    let text = text.into_boxed_slice();
    let (Ok(len), data) = (i64::try_from(text.len()), text.as_ptr()) else { return false };
    let Ok(mut edited) = EDITED.lock() else { return false };
    if edited.len() >= 16 {
        return false; // never expected: that many menu documents open at once
    }
    edited.push((f.addr(), text)); // the box's bytes stay where they are
    drop(edited);
    // SAFETY: the file Open returned, which the game keeps until Close.
    let mut file = unsafe { f.read() };
    (file.data, file.len, file.pos) = (data, len, 0);
    // SAFETY: as above.
    unsafe { f.write(file) };
    true
}

/// The game asked for one of the mod's pages: open its stock page of the same name length and serve
/// the mod's instead.
fn open_page(this: *mut c_void, path: &[u8], page: Page) -> *mut MenuFile {
    let Some(core) = CORE.get() else { return ptr::null_mut() };
    let n = path.len();
    let mut stock = path.get(..n.saturating_sub(page.name().len())).unwrap_or_default().to_vec();
    stock.extend_from_slice(page.from().as_bytes());
    stock.push(0);
    let s = MsvcString::pointing(stock.as_ptr(), n, n.max(16));
    // SAFETY: the game's Open, on its own file interface, with a path string that lives through the call.
    let f = unsafe { (core.rml_open)(this, &raw const s) };
    let p = String::from_utf8_lossy(path);
    if f.is_null() {
        return f;
    }
    match with_state(|st, _| st.page(page)).map(|text| serve(f, text.into_bytes())) {
        Some(true) => app::log(&format!("menu {p}: {}", page.title())),
        Some(false) => app::log(&format!("menu {p}: too many menu documents open, showing {}", page.from())),
        None => app::log(&format!("menu {p}: busy, showing {}", page.from())),
    }
    f
}

/// The menu file interface's Open: a setting change, a page of the mod's, or a stock document.
pub extern "C" fn hook_rml_open(this: *mut c_void, path: *const MsvcString) -> *mut MenuFile {
    let Some(core) = CORE.get() else { return ptr::null_mut() };
    let p = MsvcString::text_at(path.addr());
    match with_state(|st, g| st.route(g, &p)).unwrap_or(Route::Stock) {
        Route::Handled => ptr::null_mut(),
        Route::Page(page) => open_page(this, &p, page),
        Route::Stock => {
            // SAFETY: the game's Open, with the game's own arguments.
            let f = unsafe { (core.rml_open)(this, path) };
            let rml = p.len() > 4 && p.get(p.len() - 4..).is_some_and(|e| e.eq_ignore_ascii_case(b".rml"));
            if f.is_null() || !rml {
                return f;
            }
            // SAFETY: the file Open returned.
            let file = unsafe { f.read() };
            let Some(len) = usize::try_from(file.len).ok().filter(|&l| l > 0 && !file.data.is_null()) else { return f };
            // SAFETY: the document Open loaded: `len` bytes at `data`, kept until Close.
            let doc = unsafe { core::slice::from_raw_parts(file.data, len) };
            let rows = match with_state(|st, _| st.edit_menu(doc)).flatten().map(|(page, rows)| (serve(f, page), rows)) {
                Some((true, rows)) => rows,
                Some((false, _)) => {
                    app::log("menu: too many menu documents open, not edited");
                    0
                }
                None => 0,
            };
            app::log(&format!("menu {}: {rows} rows edited", String::from_utf8_lossy(&p)));
            f
        }
    }
}

/// The menu file interface's Close: frees the edited copy after the game's Close.
pub extern "C" fn hook_rml_close(this: *mut c_void, f: *mut MenuFile) {
    let text = EDITED.lock().ok().and_then(|mut e| {
        let i = e.iter().position(|(file, _)| *file == f.addr())?;
        Some(e.swap_remove(i).1)
    });
    if let Some(core) = CORE.get() {
        // SAFETY: the game's Close, with the game's own arguments.
        unsafe { (core.rml_close)(this, f) };
    }
    drop(text);
}

/// Stands in for SDL_Quit in the exe's import table: the game's normal quit, on its main thread.
pub extern "C" fn hook_sdl_quit() {
    with_state(|st, g| st.hook_sdl_quit(g));
    if let Some(quit) = CORE.get().and_then(|c| c.sdl_quit) {
        // SAFETY: SDL_Quit, which the import slot held.
        unsafe { quit() };
    }
}

const RAWINPUTHEADER: usize = 24;
const RIM_TYPEMOUSE: u32 = 0;
const MOUSE_MOVE_ABSOLUTE: u16 = 1;

/// SDL3's raw input thread calls this through its import table. With room for exactly one packet the
/// call dequeues it into the buffer, yet fails: the packets such a call wrote are reported.
pub extern "system" fn hook_get_raw_input_buffer(data: *mut c_void, size: *mut u32, header_size: u32) -> u32 {
    let Some(core) = CORE.get() else { return u32::MAX };
    let cap = if data.is_null() || size.is_null() {
        0
    } else {
        // SAFETY: SDL's size, in and out.
        usize::try_from(unsafe { size.read() }).unwrap_or(0)
    };
    if cap > 0 {
        // SAFETY: SDL's buffer of `cap` bytes; zeroed so a failed call shows what it wrote.
        unsafe { data.cast::<u8>().write_bytes(0, cap) };
    }
    // SAFETY: USER32's GetRawInputBuffer, with SDL's arguments.
    let mut n = unsafe { (core.raw_buffer)(data, size, header_size) };
    let (base, mut got) = (data.addr(), 0u32);
    let end = base.wrapping_add(cap);
    // Reads inside SDL's buffer, [base, end): every caller checks the bounds first.
    let rd = |at: usize, len: usize| -> Option<[u8; 4]> {
        if at < base || at.checked_add(len)? > end || len > 4 {
            return None;
        }
        let mut b = [0u8; 4];
        // SAFETY: `len` bytes inside SDL's buffer (checked just above).
        unsafe { ptr::copy_nonoverlapping(ptr::with_exposed_provenance::<u8>(at), b.as_mut_ptr(), len) };
        Some(b)
    };
    let u32_at = |at| rd(at, 4).map(u32::from_le_bytes);
    let i32_at = |at| rd(at, 4).map(i32::from_le_bytes);
    let next = |at: usize, sz: usize| (at.wrapping_add(sz).wrapping_add(7)) & !7;
    if n == u32::MAX && cap > 0 && GetLastError() == ERROR_INSUFFICIENT_BUFFER {
        let mut p = base;
        while let Some(sz) = u32_at(p + 4).and_then(|s| usize::try_from(s).ok()) {
            if p + RAWINPUTHEADER > end || sz == 0 || sz > end - p {
                break;
            }
            got += 1;
            p = next(p, sz);
        }
        if got > 0 {
            n = got;
        }
    }
    if n != 0 && n != u32::MAX {
        let (mut sum, mut mice, mut p) = ([0i64; 2], 0u32, base);
        for _ in 0..n {
            let (Some(ty), Some(sz)) = (u32_at(p), u32_at(p + 4)) else { break };
            let flags = rd(p + RAWINPUTHEADER, 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
            let (x, y) = (i32_at(p + 36), i32_at(p + 40)); // RAWMOUSE lLastX, lLastY
            if let (RIM_TYPEMOUSE, Some(fl), Some(x), Some(y)) = (ty, flags, x, y)
                && fl & MOUSE_MOVE_ABSOLUTE == 0
            {
                sum[0] += i64::from(x);
                sum[1] += i64::from(y);
                mice += 1;
            }
            p = next(p, usize::try_from(sz).unwrap_or(usize::MAX));
        }
        app::raw(n, mice, got, sum);
    }
    n
}

