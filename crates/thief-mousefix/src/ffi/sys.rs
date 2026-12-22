// SPDX-License-Identifier: MPL-2.0
//! The Win32 calls the mod makes, declared here (no binding crate), and safe wrappers of them.

use core::ffi::{c_char, c_void, CStr};
use core::ptr;
use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

/// A Win32 HANDLE or HMODULE.
pub type Handle = *mut c_void;

pub const PAGE_READWRITE: u32 = 0x04;
pub const PAGE_EXECUTE_READ: u32 = 0x20;
pub const PAGE_EXECUTE_READWRITE: u32 = 0x40;
pub const MEM_COMMIT: u32 = 0x1000;
pub const MEM_RESERVE: u32 = 0x2000;
const GET_MODULE_HANDLE_EX_FLAG_PIN: u32 = 1;
const GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT: u32 = 2;
const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 4;
const TH32CS_SNAPMODULE: u32 = 8;
pub const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
pub const DLL_PROCESS_DETACH: u32 = 0;

/// SYSTEMTIME.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub ms: u16,
}

/// MODULEENTRY32W.
#[repr(C)]
struct ModuleEntry32W {
    size: u32,
    module_id: u32,
    process_id: u32,
    glbl_usage: u32,
    proc_usage: u32,
    base: *mut u8,
    base_size: u32,
    module: Handle,
    name: [u16; 256],
    exe_path: [u16; 260],
}

/// OSVERSIONINFOW.
#[repr(C)]
struct OsVersionInfoW {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    csd: [u16; 128],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetModuleHandleExW(flags: u32, name: *const u16, out: *mut Handle) -> i32;
    fn GetModuleFileNameW(module: Handle, buf: *mut u16, size: u32) -> u32;
    pub fn GetProcAddress(module: Handle, name: *const c_char) -> *mut c_void;
    pub fn VirtualAlloc(at: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
    pub fn VirtualProtect(at: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
    pub fn FlushInstructionCache(process: Handle, at: *const c_void, size: usize) -> i32;
    pub safe fn GetCurrentProcess() -> Handle;
    pub safe fn GetLastError() -> u32;
    safe fn GetCurrentThreadId() -> u32;
    fn QueryPerformanceCounter(t: *mut i64) -> i32;
    fn QueryPerformanceFrequency(f: *mut i64) -> i32;
    fn GetLocalTime(t: *mut SystemTime);
    fn GetWindowsDirectoryW(buf: *mut u16, size: u32) -> u32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
    fn Module32FirstW(snap: Handle, entry: *mut ModuleEntry32W) -> i32;
    fn Module32NextW(snap: Handle, entry: *mut ModuleEntry32W) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn OutputDebugStringA(text: *const c_char);
}

/// A NUL-terminated UTF-16 copy of `s`.
pub fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(buf.get(..n).unwrap_or_default()).to_string_lossy().into_owned()
}

/// A loaded module by name (as GetModuleHandleW takes it).
pub fn module(name: &str) -> Option<usize> {
    let w = wide(name);
    // SAFETY: `w` is NUL-terminated and outlives the call.
    let h = unsafe { GetModuleHandleW(w.as_ptr()) };
    (!h.is_null()).then(|| h.addr())
}

/// The game's exe, as loaded.
pub fn exe_base() -> usize {
    // SAFETY: NULL asks for the process's exe, which is always loaded.
    let h = unsafe { GetModuleHandleW(ptr::null()) };
    h.addr()
}

/// An export of a loaded module.
pub fn proc_address(module: usize, name: &CStr) -> Option<usize> {
    // SAFETY: `module` is a loaded module (from GetModuleHandleW), `name` is NUL-terminated.
    let p = unsafe { GetProcAddress(ptr::with_exposed_provenance_mut(module), name.as_ptr()) };
    (!p.is_null()).then(|| p.expose_provenance())
}

fn file_name(module: Handle) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let cap = u32::try_from(buf.len()).ok()?;
    // SAFETY: `buf` has room for `cap` UTF-16 units.
    let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), cap) };
    (n != 0 && n < cap).then(|| from_wide(&buf))
}

/// The full path of a loaded module.
#[must_use]
pub fn module_path(name: &str) -> Option<String> {
    file_name(ptr::with_exposed_provenance_mut(module(name)?))
}

/// Any address inside this DLL's image.
static ANCHOR: u8 = 0;

fn own_module(flags: u32) -> Option<Handle> {
    let mut h: Handle = ptr::null_mut();
    let at = ptr::from_ref(&ANCHOR).cast::<u16>();
    // SAFETY: FROM_ADDRESS takes `at` as an address in a module (this DLL's static); `h` is written.
    let ok = unsafe { GetModuleHandleExW(flags | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, at, &raw mut h) };
    (ok != 0).then_some(h)
}

/// This DLL's path.
#[must_use]
pub fn own_path() -> Option<PathBuf> {
    file_name(own_module(GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT)?).map(PathBuf::from)
}

/// Pins this DLL: patched code calls into it, so it must never unload.
pub fn pin_module() -> bool {
    own_module(GET_MODULE_HANDLE_EX_FLAG_PIN).is_some()
}

/// QueryPerformanceCounter.
#[must_use]
pub fn now_ticks() -> i64 {
    let mut t = 0;
    // SAFETY: `t` is written.
    unsafe { QueryPerformanceCounter(&raw mut t) };
    t
}

/// QueryPerformanceFrequency (never 0 on XP and later).
#[must_use]
pub fn ticks_per_second() -> i64 {
    let mut f = 0;
    // SAFETY: `f` is written.
    unsafe { QueryPerformanceFrequency(&raw mut f) };
    f.max(1)
}

/// The local time.
#[must_use]
pub fn local_time() -> SystemTime {
    let mut t = SystemTime::default();
    // SAFETY: `t` is a SYSTEMTIME, written.
    unsafe { GetLocalTime(&raw mut t) };
    t
}

/// The calling thread's id.
#[must_use]
pub fn thread_id() -> u32 {
    GetCurrentThreadId()
}

/// The Windows folder.
#[must_use]
pub fn windows_dir() -> Option<String> {
    let mut buf = [0u16; 260];
    // SAFETY: `buf` has room for 260 units.
    let n = unsafe { GetWindowsDirectoryW(buf.as_mut_ptr(), 260) };
    (n != 0 && n < 260).then(|| from_wide(&buf))
}

/// The paths of the modules loaded in the process.
#[must_use]
pub fn modules() -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: a module snapshot of this process (pid 0).
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0) };
    if snap.is_null() || snap.addr() == usize::MAX {
        return out;
    }
    let mut m = ModuleEntry32W {
        size: u32::try_from(size_of::<ModuleEntry32W>()).unwrap_or(0),
        module_id: 0,
        process_id: 0,
        glbl_usage: 0,
        proc_usage: 0,
        base: ptr::null_mut(),
        base_size: 0,
        module: ptr::null_mut(),
        name: [0; 256],
        exe_path: [0; 260],
    };
    // SAFETY: `snap` is a module snapshot; `m` is a MODULEENTRY32W with its size set.
    let mut ok = unsafe { Module32FirstW(snap, &raw mut m) };
    while ok != 0 {
        out.push(from_wide(&m.exe_path));
        // SAFETY: as above.
        ok = unsafe { Module32NextW(snap, &raw mut m) };
    }
    // SAFETY: the snapshot handle, closed once.
    unsafe { CloseHandle(snap) };
    out
}

/// The Windows version (major, minor, build), as RtlGetVersion gives it (no compatibility shims).
#[must_use]
pub fn os_version() -> Option<(u32, u32, u32)> {
    type RtlGetVersion = unsafe extern "system" fn(*mut OsVersionInfoW) -> i32;
    let addr = proc_address(module("ntdll.dll")?, c"RtlGetVersion")?;
    // SAFETY: RtlGetVersion has this signature.
    let f = unsafe { func::<RtlGetVersion>(addr) }?;
    let mut v = OsVersionInfoW { size: 0, major: 0, minor: 0, build: 0, platform: 0, csd: [0; 128] };
    v.size = u32::try_from(size_of::<OsVersionInfoW>()).ok()?;
    // SAFETY: ntdll's RtlGetVersion, given an OSVERSIONINFOW with its size set.
    let r = unsafe { f(&raw mut v) };
    (r == 0).then_some((v.major, v.minor, v.build))
}

/// Wine's version, under Wine.
#[must_use]
pub fn wine_version() -> Option<String> {
    type WineGetVersion = unsafe extern "C" fn() -> *const c_char;
    let addr = proc_address(module("ntdll.dll")?, c"wine_get_version")?;
    // SAFETY: wine_get_version has this signature.
    let f = unsafe { func::<WineGetVersion>(addr) }?;
    // SAFETY: Wine's ntdll export, which takes nothing and returns a static string.
    let p = unsafe { f() };
    if p.is_null() {
        return None;
    }
    // SAFETY: a NUL-terminated static string of Wine's.
    let s = unsafe { CStr::from_ptr(p) };
    Some(s.to_string_lossy().into_owned())
}

/// SDL's version as SDL3 gives it (major * 1000000 + minor * 1000 + patch), 0 without SDL3.
#[must_use]
pub fn sdl_version() -> i32 {
    type SdlGetVersion = unsafe extern "C" fn() -> i32;
    let Some(addr) = module("SDL3.dll").and_then(|m| proc_address(m, c"SDL_GetVersion")) else { return 0 };
    // SAFETY: SDL3's SDL_GetVersion has this signature.
    let Some(f) = (unsafe { func::<SdlGetVersion>(addr) }) else { return 0 };
    // SAFETY: SDL3's SDL_GetVersion takes nothing.
    unsafe { f() }
}

/// The exe's link time stamp (identifies the build).
#[must_use]
pub fn exe_time_stamp() -> u32 {
    super::game::MemImage::new(exe_base()).map_or(0, |(_, h)| h.time_stamp)
}

/// OutputDebugStringA, for what has no log to go to.
pub fn debug_string(text: &str) {
    let mut t: Vec<u8> = text.bytes().filter(|&b| b != 0).collect();
    t.push(0);
    // SAFETY: `t` is NUL-terminated.
    unsafe { OutputDebugStringA(t.as_ptr().cast()) };
}

/// A function at `addr`, as the type `F`; `None` for 0.
///
/// # Safety
/// `F` must be a function pointer type. Calling the result is up to its caller, who must know that the
/// code at `addr` has that signature.
pub unsafe fn func<F: Copy>(addr: usize) -> Option<F> {
    if addr == 0 || size_of::<F>() != size_of::<usize>() {
        return None;
    }
    // SAFETY: F is a function pointer type (this function's contract), the size of usize, whose only
    // validity requirement, non-null, was checked.
    Some(unsafe { core::mem::transmute_copy::<usize, F>(&addr) })
}
