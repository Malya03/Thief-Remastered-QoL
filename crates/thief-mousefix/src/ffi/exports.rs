// SPDX-License-Identifier: MPL-2.0
//! What the DLL exports: DllMain, MousefixStart (the dxgi.dll start), and ScriptModuleInit /
//! ScriptModuleTerm with the engine's IScriptModule (the mission-load start).

use core::ffi::{c_char, c_void, CStr};
use core::ptr;
use std::ffi::CString;
use std::sync::OnceLock;

use mousefix_core::VERSION;

use super::sys::{Handle, DLL_PROCESS_DETACH};
use crate::app;

// DllMain, which the C runtime's DLL entry calls: a symbol the linker sees, not an export.
core::arch::global_asm!(
    ".text",
    ".p2align 4",
    ".globl DllMain",
    "DllMain:",
    "    jmp {main}",
    main = sym dll_main,
    options(att_syntax),
);

/// The last chance, for a quit that skips SDL_Quit: ExitProcess from anywhere (not TerminateProcess).
/// Nothing else runs here, under the loader lock.
extern "system" fn dll_main(_module: Handle, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason == DLL_PROCESS_DETACH {
        app::flush_at_exit();
    }
    1
}

/// Called by the mod's dxgi.dll at the game's first SDL_InitSubSystem call: its main thread, at
/// startup, before the window, renderer and input exist, outside the loader lock.
#[unsafe(no_mangle)]
pub extern "C" fn MousefixStart() {
    app::start("dxgi.dll at game start");
}

/// The engine's log (flags 0xa, as stock modules use).
type MPrintfFn = unsafe extern "C" fn(i32, *const c_char, ...) -> i32;

/// The engine's IScriptModule: a name, and script class iteration (this module has no classes).
#[repr(C)]
pub struct ScriptModule {
    vtbl: &'static ScriptModuleVtbl,
}

#[repr(C)]
struct ScriptModuleVtbl {
    query_interface: extern "system" fn(*const ScriptModule, *const [u8; 16], *mut *const ScriptModule) -> i32,
    add_ref: extern "system" fn(*const ScriptModule) -> u32,
    release: extern "system" fn(*const ScriptModule) -> u32,
    get_name: extern "system" fn(*const ScriptModule) -> *const c_char,
    get_first_class: extern "system" fn(*const ScriptModule, *mut c_void) -> *const c_void,
    get_next_class: extern "system" fn(*const ScriptModule, *mut c_void) -> *const c_void,
    end_class_iter: extern "system" fn(*const ScriptModule, *mut c_void),
}

/// IUnknown, {00000000-0000-0000-C000-000000000046}, as GUID bytes.
const IID_UNKNOWN: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];
/// IScriptModule, {d40000d4-7b54-12a3-8348-00aa00a82b51}.
const IID_SCRIPT_MODULE: [u8; 16] =
    [0xd4, 0x00, 0x00, 0xd4, 0x54, 0x7b, 0xa3, 0x12, 0x83, 0x48, 0x00, 0xaa, 0x00, 0xa8, 0x2b, 0x51];
const E_NOINTERFACE: i32 = i32::from_ne_bytes(0x8000_4002_u32.to_ne_bytes());

extern "system" fn sm_query(this: *const ScriptModule, riid: *const [u8; 16], out: *mut *const ScriptModule) -> i32 {
    if out.is_null() {
        return E_NOINTERFACE;
    }
    let iid = if riid.is_null() {
        None
    } else {
        // SAFETY: the caller's IID.
        Some(unsafe { riid.read_unaligned() })
    };
    let known = iid.is_some_and(|i| i == IID_UNKNOWN || i == IID_SCRIPT_MODULE);
    // SAFETY: the caller's out pointer.
    unsafe { out.write(if known { this } else { ptr::null() }) };
    if known { 0 } else { E_NOINTERFACE }
}

extern "system" fn sm_ref(_: *const ScriptModule) -> u32 {
    1 // a static object
}

static NAME: OnceLock<CString> = OnceLock::new();

extern "system" fn sm_name(_: *const ScriptModule) -> *const c_char {
    NAME.get().map_or(c"thief_mousefix".as_ptr(), |n| n.as_ptr())
}

extern "system" fn sm_no_class(_: *const ScriptModule, _: *mut c_void) -> *const c_void {
    ptr::null()
}

extern "system" fn sm_end(_: *const ScriptModule, _: *mut c_void) {}

static VTBL: ScriptModuleVtbl = ScriptModuleVtbl {
    query_interface: sm_query,
    add_ref: sm_ref,
    release: sm_ref,
    get_name: sm_name,
    get_first_class: sm_no_class,
    get_next_class: sm_no_class,
    end_class_iter: sm_end,
};
static MODULE: ScriptModule = ScriptModule { vtbl: &VTBL };

/// The engine loads the DLL as a script module at mission load (the package's #script line).
#[unsafe(no_mangle)]
pub extern "C" fn ScriptModuleInit(
    name: *const c_char,
    _script_man: *mut c_void,
    mprintf: Option<MPrintfFn>,
    _alloc: *mut c_void,
    out: *mut *const ScriptModule,
) -> i32 {
    let name = (!name.is_null()).then(|| {
        // SAFETY: the engine's NUL-terminated module name.
        unsafe { CStr::from_ptr(name) }.to_owned()
    });
    if out.is_null() {
        return 0;
    }
    if let Some(n) = name.as_ref().filter(|n| !n.is_empty()) {
        let _ = NAME.set(n.clone()); // the first name stays: GetName's text must outlive every caller
    }
    let shown = name.as_ref().map(|n| n.to_string_lossy().into_owned());
    if let (Some(status), Some(mprintf)) = (app::script_module_init(shown.as_deref()), mprintf)
        && let Ok(line) = CString::new(format!("thief_mousefix {VERSION}: {status}\n"))
    {
        // SAFETY: the engine's printf-style log, given a format with one %s and its string.
        unsafe { mprintf(0xa, c"%s".as_ptr(), line.as_ptr()) };
    }
    // SAFETY: the engine's out pointer.
    unsafe { out.write(&raw const MODULE) };
    1
}

/// The module stays loaded (pinned) and patched.
#[unsafe(no_mangle)]
pub extern "C" fn ScriptModuleTerm() -> i32 {
    1
}
