// SPDX-License-Identifier: MPL-2.0
//! The loader: the Win32 calls it makes, the export stubs, and the start of the mod.
#![deny(clippy::undocumented_unsafe_blocks, clippy::multiple_unsafe_ops_per_block, unsafe_op_in_unsafe_fn)]
// Function items to the addresses Win32 takes: there is no conversion but `as`.
#![allow(clippy::as_conversions, clippy::fn_to_numeric_cast_any)]

use core::cell::UnsafeCell;
use core::ffi::{c_char, c_void, CStr};
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

type Handle = *mut c_void;
type InitOnceFn = unsafe extern "system" fn(*mut usize, *mut c_void, *mut *mut c_void) -> i32;

const DLL_PROCESS_ATTACH: u32 = 1;
const PAGE_READWRITE: u32 = 0x04;
const GENERIC_WRITE: u32 = 0x4000_0000;
const FILE_SHARE_READ: u32 = 1;
const CREATE_ALWAYS: u32 = 2;
const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
const ERROR_INVALID_PARAMETER: u32 = 87;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetModuleFileNameW(module: Handle, buf: *mut u16, size: u32) -> u32;
    fn DisableThreadLibraryCalls(module: Handle) -> i32;
    fn VirtualProtect(at: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
    fn InitOnceExecuteOnce(once: *mut usize, f: InitOnceFn, param: *mut c_void, context: *mut *mut c_void) -> i32;
    fn LoadLibraryW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: Handle) -> i32;
    fn GetSystemDirectoryW(buf: *mut u16, size: u32) -> u32;
    fn GetPrivateProfileStringW(
        app: *const u16,
        key: *const u16,
        default: *const u16,
        out: *mut u16,
        size: u32,
        file: *const u16,
    ) -> u32;
    fn GetFileAttributesW(name: *const u16) -> u32;
    fn SetEnvironmentVariableW(name: *const u16, value: *const u16) -> i32;
    fn SetEnvironmentVariableA(name: *const c_char, value: *const c_char) -> i32;
    fn CreateFileW(name: *const u16, access: u32, share: u32, sa: *mut c_void, disp: u32, flags: u32, t: Handle)
    -> Handle;
    fn WriteFile(file: Handle, buf: *const c_void, size: u32, written: *mut u32, overlapped: *mut c_void) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    safe fn GetLastError() -> u32;
    fn OutputDebugStringA(text: *const c_char);
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    // SAFETY: ud2 raises an illegal instruction exception: the process ends (panic = "abort").
    unsafe { core::arch::asm!("ud2", options(noreturn)) }
}

/// An ASCII string as a NUL-terminated UTF-16 array (N = its length + 1). Only evaluated at compile time
/// (`w!`), where an index out of bounds fails the build.
#[allow(clippy::indexing_slicing, clippy::cast_lossless)]
const fn ascii_wide<const N: usize>(s: &str) -> [u16; N] {
    let mut w = [0u16; N];
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() && i + 1 < N {
        w[i] = b[i] as u16;
        i += 1;
    }
    w
}

/// A wide string literal: `&'static [u16]` with its NUL.
macro_rules! w {
    ($s:literal) => {{
        const N: usize = $s.len() + 1;
        const W: [u16; N] = ascii_wide::<N>($s);
        &W
    }};
}

/// A static buffer. Each one has one user, and that user's calls never overlap: DllMain (under the
/// loader lock, before anything else of this DLL runs) or an InitOnce callback (which runs once).
struct Buf<T, const N: usize>(UnsafeCell<[T; N]>);

// SAFETY: see Buf: each buffer's accesses are serialized by the loader lock or by InitOnce.
unsafe impl<T, const N: usize> Sync for Buf<T, N> {}

impl<T: Copy, const N: usize> Buf<T, N> {
    const fn new(zero: T) -> Self {
        Buf(UnsafeCell::new([zero; N]))
    }

    /// The buffer.
    ///
    /// # Safety
    /// The caller must be its one user (see [`Buf`]), with no other reference to it alive.
    #[allow(clippy::mut_from_ref)]
    unsafe fn get(&self) -> &mut [T; N] {
        // SAFETY: the caller's guarantee.
        unsafe { &mut *self.0.get() }
    }
}

const PATH_MAX: usize = 32768;

/// This file's path (DllMain writes it; read-only after).
static PATH: Buf<u16, PATH_MAX> = Buf::new(0);
/// The length of its folder, with the separator (0: unknown).
static DIR: AtomicUsize = AtomicUsize::new(0);
static MOD_FILE: Buf<u16, PATH_MAX> = Buf::new(0);
static LOG_FILE: Buf<u16, PATH_MAX> = Buf::new(0);
static LOG_LINE: Buf<u8, 512> = Buf::new(0);
static INI: Buf<u16, PATH_MAX> = Buf::new(0);
static CHAIN_NAME: Buf<u16, PATH_MAX> = Buf::new(0);
static CHAIN_FILE: Buf<u16, PATH_MAX> = Buf::new(0);
static SYSTEM_FILE: Buf<u16, 300> = Buf::new(0);
static REPORT: Buf<u16, { PATH_MAX + 128 }> = Buf::new(0);
/// INIT_ONCE for starting the mod, and for resolving the real exports.
static STARTED: AtomicUsize = AtomicUsize::new(0);
static RESOLVED: AtomicUsize = AtomicUsize::new(0);
/// SDL3's SDL_InitSubSystem, as the exe's import held it.
static REAL_INIT: AtomicUsize = AtomicUsize::new(0);

/// The exports, in stub order; the real ones (0 until resolved, or when missing) are read by dispatch.
static NAMES: [&CStr; 15] = [
    c"CreateDXGIFactory",
    c"CreateDXGIFactory1",
    c"CreateDXGIFactory2",
    c"DXGID3D10CreateDevice",
    c"DXGID3D10CreateLayeredDevice",
    c"DXGID3D10ETWRundown",
    c"DXGID3D10GetLayeredDeviceSize",
    c"DXGID3D10RegisterLayers",
    c"CompatValue",
    c"CompatString",
    c"DXGIDisableVBlankVirtualization",
    c"DXGIDumpJournal",
    c"DXGIDeclareAdapterRemovalSupport",
    c"DXGIGetDebugInterface1",
    c"DXGIReportAdapterConfiguration",
];
static DXGI_REAL: [AtomicUsize; 15] = [const { AtomicUsize::new(0) }; 15];

/// Copies `parts` (each up to its NUL) into `dst`, NUL-terminated; its length, or None if no room.
fn join<T: Copy + Default + PartialEq>(dst: &mut [T], parts: &[&[T]]) -> Option<usize> {
    let mut n = 0;
    for part in parts {
        for &c in part.iter().take_while(|&&c| c != T::default()) {
            *dst.get_mut(n)? = c;
            n += 1;
        }
    }
    *dst.get_mut(n)? = T::default();
    Some(n)
}

/// The decimal digits of `v`, in a buffer, and where they start.
fn digits(mut v: u32) -> ([u8; 11], usize) {
    let mut d = [0u8; 11];
    let mut i = 10;
    loop {
        i -= 1;
        if let Some(slot) = d.get_mut(i) {
            *slot = b'0' + u8::try_from(v % 10).unwrap_or(0);
        }
        v /= 10;
        if v == 0 || i == 0 {
            return (d, i);
        }
    }
}

/// This file's folder, with the separator.
fn dir() -> Option<&'static [u16]> {
    let n = DIR.load(Ordering::Acquire);
    // SAFETY: PATH is written only by DllMain, before DIR is set; read-only from then on.
    let path: &'static [u16; PATH_MAX] = unsafe { PATH.get() };
    (n != 0).then(|| path.get(..n)).flatten()
}

/// Tells the mod DLL, which logs it, which dxgi.dll the exports go to: what + file, and when error is
/// not 0, that it failed with it. From resolve only.
fn report(what: &[u16], file: &[u16], error: u32) {
    // SAFETY: REPORT's one user is resolve (InitOnce).
    let line = unsafe { REPORT.get() };
    let (d, at) = digits(error);
    let mut dw = [0u16; 11];
    for (w, &c) in dw.iter_mut().zip(d.get(at..).unwrap_or_default()) {
        *w = u16::from(c);
    }
    let ok = if error == 0 {
        join(line, &[what, file])
    } else {
        join(line, &[what, file, w!(" (Windows error "), &dw, w!("), using the system dxgi.dll")])
    };
    if ok.is_some() {
        // SAFETY: both strings are NUL-terminated.
        unsafe { SetEnvironmentVariableW(w!("THIEF_MOUSEFIX_DXGI").as_ptr(), line.as_ptr()) };
    }
}

/// When the mod DLL cannot start, nothing else can say why: writes thief_mousefix.log here. Also from
/// DllMain, where only kernel32 file calls run (no DLL loads, no waits).
fn log_failure(what: &[u8], error: u32) {
    const HEAD: &[u8] = b"thief_mousefix dxgi.dll: ";
    // SAFETY: LOG_LINE's users are DllMain and start_mod, which never overlap (start_mod runs after
    // DllMain has returned, once).
    let line = unsafe { LOG_LINE.get() };
    let (d, at) = digits(error);
    let Some(n) = join(line, &[HEAD, what, b" (Windows error ", d.get(at..).unwrap_or_default(), b")"]) else {
        return;
    };
    let msg = line.get(HEAD.len()..).unwrap_or_default();
    // SAFETY: both strings are NUL-terminated; for the mod's log, if the DML starts it later.
    unsafe { SetEnvironmentVariableA(c"THIEF_MOUSEFIX_LOADER".as_ptr(), msg.as_ptr().cast()) };
    let Some(n) = join(line.get_mut(n..).unwrap_or_default(), &[b"\r\n"]).map(|m| m + n) else { return };
    let Some(dir) = dir() else {
        // SAFETY: NUL-terminated.
        unsafe { OutputDebugStringA(line.as_ptr().cast()) };
        return;
    };
    // SAFETY: LOG_FILE's users are those of LOG_LINE.
    let file = unsafe { LOG_FILE.get() };
    if join(file, &[dir, w!("thief_mousefix.log")]).is_none() {
        return;
    }
    // SAFETY: a NUL-terminated path; no security attributes, no template.
    let f = unsafe {
        CreateFileW(file.as_ptr(), GENERIC_WRITE, FILE_SHARE_READ, ptr::null_mut(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL,
                    ptr::null_mut())
    };
    if f.is_null() || f.addr() == usize::MAX {
        return;
    }
    let mut written = 0;
    // SAFETY: `n` bytes of `line`, to the file just opened.
    unsafe { WriteFile(f, line.as_ptr().cast(), u32::try_from(n).unwrap_or(0), &raw mut written, ptr::null_mut()) };
    // SAFETY: the handle just opened, closed once.
    unsafe { CloseHandle(f) };
}

/// The dxgi.dll to chain to (ReShade's, Luma's), from thief_mousefix.ini next to this file:
/// `[dxgi]` `chain=dxgi_reshade.dll`, a path relative to this file's folder, or a full path; `chain=`
/// (empty) turns it off. Without the line, dxgi_reshade.dll is chained when it is there.
fn load_chain() -> Handle {
    let Some(dir) = dir() else { return ptr::null_mut() };
    // SAFETY: INI's one user is resolve (InitOnce).
    let ini = unsafe { INI.get() };
    // SAFETY: CHAIN_NAME's one user is resolve (InitOnce).
    let name = unsafe { CHAIN_NAME.get() };
    // SAFETY: CHAIN_FILE's one user is resolve (InitOnce).
    let file = unsafe { CHAIN_FILE.get() };
    if join(ini, &[dir, w!("thief_mousefix.ini")]).is_none() {
        return ptr::null_mut();
    }
    let size = u32::try_from(name.len()).unwrap_or(0);
    // SAFETY: NUL-terminated strings, and `name` has room for `size` units.
    let got = unsafe {
        GetPrivateProfileStringW(w!("dxgi").as_ptr(), w!("chain").as_ptr(), w!("\u{1}").as_ptr(), name.as_mut_ptr(),
                                 size, ini.as_ptr())
    };
    if got == 0 {
        report(w!("chain= is empty in "), ini, 0);
        return ptr::null_mut();
    }
    let (c0, c1) = (name[0], name[1]);
    let full = c0 == u16::from(b'\\') || c0 == u16::from(b'/') || (c0 != 0 && c1 == u16::from(b':'));
    let default = c0 == 1;
    let joined = if full {
        join(file, &[name])
    } else {
        join(file, &[dir, if default { w!("dxgi_reshade.dll") } else { &name[..] }])
    };
    if joined.is_none() {
        return ptr::null_mut();
    }
    // SAFETY: a NUL-terminated path.
    if default && unsafe { GetFileAttributesW(file.as_ptr()) } == INVALID_FILE_ATTRIBUTES {
        return ptr::null_mut();
    }
    // SAFETY: a NUL-terminated path; outside the loader lock (resolve runs from a game call).
    let m = unsafe { LoadLibraryW(file.as_ptr()) };
    if m.is_null() {
        report(w!("could not load "), file, GetLastError());
        return m;
    }
    // SAFETY: NULL asks for the exe.
    let exe = unsafe { GetModuleHandleW(ptr::null()) };
    // SAFETY: a module just loaded, a NUL-terminated name.
    let copy = m == exe || !unsafe { GetProcAddress(m, c"MousefixDxgi".as_ptr()) }.is_null();
    if copy {
        // this file again, or another copy of it: would call itself forever
        // SAFETY: the module just loaded, freed once.
        unsafe { FreeLibrary(m) };
        report(w!("a copy of this dxgi.dll is set as the chain: "), file, ERROR_INVALID_PARAMETER);
        return ptr::null_mut();
    }
    report(w!("chained to "), file, 0);
    m
}

unsafe extern "system" fn resolve(_: *mut usize, _: *mut c_void, _: *mut *mut c_void) -> i32 {
    let chain = load_chain();
    let mut dxgi: Handle = ptr::null_mut();
    for (real, name) in DXGI_REAL.iter().zip(NAMES.iter()) {
        if !chain.is_null() {
            // SAFETY: a loaded module, a NUL-terminated name.
            real.store(unsafe { GetProcAddress(chain, name.as_ptr()) }.addr(), Ordering::Release);
        }
        if real.load(Ordering::Acquire) != 0 {
            continue;
        }
        if dxgi.is_null() {
            // any export the chained DLL lacks comes from the system one
            // SAFETY: SYSTEM_FILE's one user is resolve (InitOnce).
            let file = unsafe { SYSTEM_FILE.get() };
            // SAFETY: `file` has room for 260 units.
            let n = unsafe { GetSystemDirectoryW(file.as_mut_ptr(), 260) };
            let Some(n) = usize::try_from(n).ok().filter(|&n| n != 0 && n < 260) else { return 1 };
            if join(file.get_mut(n..).unwrap_or_default(), &[w!("\\dxgi.dll")]).is_none() {
                return 1;
            }
            // SAFETY: a NUL-terminated full path; outside the loader lock.
            dxgi = unsafe { LoadLibraryW(file.as_ptr()) };
            if dxgi.is_null() {
                return 1;
            }
        }
        // SAFETY: a loaded module, a NUL-terminated name.
        real.store(unsafe { GetProcAddress(dxgi, name.as_ptr()) }.addr(), Ordering::Release);
    }
    1
}

/// Resolves the real exports once (from dispatch, or the SDL_InitSubSystem hook).
extern "C" fn dxgi_resolve() {
    // SAFETY: an INIT_ONCE (a pointer-sized static, initially 0) and its callback.
    unsafe { InitOnceExecuteOnce(RESOLVED.as_ptr(), resolve, ptr::null_mut(), ptr::null_mut()) };
}

/// Exported so that a dxgi.dll configured as the chain can be told to be this one.
#[unsafe(no_mangle)]
pub extern "C" fn MousefixDxgi() {}

// Each stub puts its index in eax. dispatch jumps to the real export; dispatch_slow resolves first,
// saving the argument registers around the call. A missing export returns E_FAIL. The first call loads
// the chained dxgi (LoadLibrary): one made from another DLL's DllMain would do that under the loader
// lock. No caller is known to; the game creates its factory from its main thread.
core::arch::global_asm!(
    ".text",
    ".p2align 4",
    "thief_dxgi_dispatch:",
    "    leaq {real}(%rip), %r10",
    "    movq (%r10,%rax,8), %r11",
    "    testq %r11, %r11",
    "    jz thief_dxgi_dispatch_slow",
    "    jmp *%r11",
    "thief_dxgi_dispatch_slow:", // entered with the caller's return address on top, like a call
    "    .seh_proc thief_dxgi_dispatch_slow",
    "    pushq %rax", // five pushes on an entry rsp of 8 mod 16, then 0x60: aligned for the call
    "    .seh_pushreg %rax",
    "    pushq %rcx",
    "    .seh_pushreg %rcx",
    "    pushq %rdx",
    "    .seh_pushreg %rdx",
    "    pushq %r8",
    "    .seh_pushreg %r8",
    "    pushq %r9",
    "    .seh_pushreg %r9",
    "    subq $0x60, %rsp",
    "    .seh_stackalloc 0x60",
    "    .seh_endprologue",
    "    movdqu %xmm0, 0x20(%rsp)",
    "    movdqu %xmm1, 0x30(%rsp)",
    "    movdqu %xmm2, 0x40(%rsp)",
    "    movdqu %xmm3, 0x50(%rsp)",
    "    call {resolve}",
    "    movdqu 0x20(%rsp), %xmm0",
    "    movdqu 0x30(%rsp), %xmm1",
    "    movdqu 0x40(%rsp), %xmm2",
    "    movdqu 0x50(%rsp), %xmm3",
    "    addq $0x60, %rsp",
    "    popq %r9",
    "    popq %r8",
    "    popq %rdx",
    "    popq %rcx",
    "    popq %rax",
    "    leaq {real}(%rip), %r10",
    "    movq (%r10,%rax,8), %r11",
    "    testq %r11, %r11",
    "    jz .Lthief_dxgi_missing",
    "    jmp *%r11",
    ".Lthief_dxgi_missing:",
    "    movl $0x80004005, %eax",
    "    ret",
    "    .seh_endproc",
    real = sym DXGI_REAL,
    resolve = sym dxgi_resolve,
    options(att_syntax),
);

macro_rules! stubs {
    ($($i:literal $name:ident),* $(,)?) => {
        $(
            /// A stub of the system dxgi.dll's export of this name.
            #[unsafe(naked)]
            #[unsafe(no_mangle)]
            pub extern "C" fn $name() {
                core::arch::naked_asm!(concat!("mov eax, ", $i), "jmp thief_dxgi_dispatch")
            }
        )*
    };
}

stubs! {
    0 CreateDXGIFactory,
    1 CreateDXGIFactory1,
    2 CreateDXGIFactory2,
    3 DXGID3D10CreateDevice,
    4 DXGID3D10CreateLayeredDevice,
    5 DXGID3D10ETWRundown,
    6 DXGID3D10GetLayeredDeviceSize,
    7 DXGID3D10RegisterLayers,
    8 CompatValue,
    9 CompatString,
    10 DXGIDisableVBlankVirtualization,
    11 DXGIDumpJournal,
    12 DXGIDeclareAdapterRemovalSupport,
    13 DXGIGetDebugInterface1,
    14 DXGIReportAdapterConfiguration,
}

unsafe extern "system" fn start_mod(_: *mut usize, _: *mut c_void, _: *mut *mut c_void) -> i32 {
    let Some(dir) = dir() else { return 1 }; // logged in DllMain
    // SAFETY: MOD_FILE's one user is start_mod (InitOnce).
    let file = unsafe { MOD_FILE.get() };
    if join(file, &[dir, w!("thief_mousefix-windows-x86_64.dll")]).is_none() {
        return 1;
    }
    // SAFETY: a NUL-terminated path; the game's main thread, outside the loader lock.
    let m = unsafe { LoadLibraryW(file.as_ptr()) };
    if m.is_null() {
        log_failure(b"could not load thief_mousefix-windows-x86_64.dll from the game folder", GetLastError());
        return 1;
    }
    // SAFETY: a loaded module, a NUL-terminated name.
    let start = unsafe { GetProcAddress(m, c"MousefixStart".as_ptr()) };
    if start.is_null() {
        log_failure(b"thief_mousefix-windows-x86_64.dll has no MousefixStart (not from this zip?)", GetLastError());
        return 1;
    }
    // SAFETY: the mod's MousefixStart: extern "C" fn(), non-null.
    let start = unsafe { core::mem::transmute::<*mut c_void, extern "C" fn()>(start) };
    start();
    1
}

/// Stands in for SDL_InitSubSystem in the exe's import table: starts the mod once, then passes on.
extern "C" fn hook_init_subsystem(flags: u32) -> bool {
    dxgi_resolve(); // first: the mod DLL logs which dxgi.dll it is
    // SAFETY: an INIT_ONCE and its callback.
    unsafe { InitOnceExecuteOnce(STARTED.as_ptr(), start_mod, ptr::null_mut(), ptr::null_mut()) };
    let real = REAL_INIT.load(Ordering::Acquire);
    // SAFETY: SDL3's SDL_InitSubSystem (SDL_InitFlags -> C bool), saved before the slot pointed here.
    let real = unsafe { core::mem::transmute::<usize, extern "C" fn(u32) -> bool>(real) };
    real(flags)
}

/// Reads a `T` of the exe's loaded image.
///
/// # Safety
/// `at` must be inside the exe's headers or import tables, which the loader mapped and has read.
unsafe fn peek<T: Copy>(at: usize) -> T {
    // SAFETY: the caller's guarantee.
    unsafe { ptr::with_exposed_provenance::<T>(at).read_unaligned() }
}

/// Whether the NUL-terminated string at `at` (in the exe's import tables) is `s`.
///
/// # Safety
/// As [`peek`], for the string's bytes up to `s.len()` + 1.
unsafe fn name_is(at: usize, s: &[u8], ignore_case: bool) -> bool {
    for (i, &c) in s.iter().chain(&[0]).enumerate() {
        // SAFETY: the caller's guarantee; the string ends at its NUL, which stops the loop.
        let b: u8 = unsafe { peek(at + i) };
        let same = if ignore_case { b.eq_ignore_ascii_case(&c) } else { b == c };
        if !same {
            return false;
        }
    }
    true
}

/// The exe's import table slot of SDL3.dll!SDL_InitSubSystem.
fn init_subsystem_slot() -> Option<usize> {
    // SAFETY: NULL asks for the exe.
    let exe = unsafe { GetModuleHandleW(ptr::null()) }.addr();
    // SAFETY: the exe's DOS header (e_lfanew), mapped by the loader.
    let nt = exe + usize::try_from(unsafe { peek::<u32>(exe + 0x3c) }).ok()?;
    // SAFETY: as above: the optional header's import directory entry (DataDirectory[1] of PE32+).
    let dir = usize::try_from(unsafe { peek::<u32>(nt + 24 + 120) }).ok()?;
    if dir == 0 {
        return None;
    }
    let mut d = exe + dir;
    loop {
        // SAFETY: an import descriptor: Name at +12, FirstThunk at +16, OriginalFirstThunk at 0.
        let name = usize::try_from(unsafe { peek::<u32>(d + 12) }).ok()?;
        if name == 0 {
            return None;
        }
        // SAFETY: as above.
        let first = usize::try_from(unsafe { peek::<u32>(d + 16) }).ok()?;
        // SAFETY: as above.
        let original = usize::try_from(unsafe { peek::<u32>(d) }).ok()?;
        // SAFETY: the DLL's name, NUL-terminated.
        if unsafe { name_is(exe + name, b"SDL3.dll", true) } {
            let names = exe + if original != 0 { original } else { first };
            for i in 0.. {
                // SAFETY: the import name table, ended by a 0 entry.
                let thunk: u64 = unsafe { peek(names + 8 * i) };
                if thunk == 0 {
                    break;
                }
                let by_name = thunk >> 63 == 0;
                let hint = usize::try_from(thunk & 0x7fff_ffff).ok()?;
                // SAFETY: IMAGE_IMPORT_BY_NAME: a hint, then the NUL-terminated name.
                if by_name && unsafe { name_is(exe + hint + 2, b"SDL_InitSubSystem", false) } {
                    return Some(exe + first + 8 * i);
                }
            }
        }
        d += 20;
    }
}

// The DLL's entry point (the link's -e), a symbol the linker sees but the export table does not list.
core::arch::global_asm!(
    ".text",
    ".p2align 4",
    ".globl thief_dxgi_entry",
    "thief_dxgi_entry:",
    "    jmp {main}",
    main = sym dll_main,
    options(att_syntax),
);

/// Under the loader lock: nothing here loads a DLL or waits; one import slot is swapped.
extern "system" fn dll_main(module: Handle, reason: u32, _reserved: *mut c_void) -> i32 {
    if reason != DLL_PROCESS_ATTACH {
        return 1;
    }
    // SAFETY: this DLL's own handle.
    unsafe { DisableThreadLibraryCalls(module) };
    // SAFETY: PATH's writer is DllMain, before anything else of this DLL runs.
    let path = unsafe { PATH.get() };
    let cap = u32::try_from(PATH_MAX - 40).unwrap_or(0);
    // SAFETY: `path` has room for `cap` units.
    let n = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), cap) };
    let n = usize::try_from(n).unwrap_or(0);
    let dir = if n == 0 || n >= PATH_MAX - 40 {
        0
    } else {
        path.iter().take(n).rposition(|&c| c == u16::from(b'\\') || c == u16::from(b'/')).map_or(0, |i| i + 1)
    };
    if dir == 0 {
        log_failure(b"could not get the path of dxgi.dll", GetLastError());
        return 1;
    }
    DIR.store(dir, Ordering::Release);
    let mut old = 0;
    let swapped = init_subsystem_slot().is_some_and(|slot| {
        // SAFETY: the exe's import slot, made writable for one pointer.
        if unsafe { VirtualProtect(ptr::with_exposed_provenance_mut(slot), 8, PAGE_READWRITE, &raw mut old) } == 0 {
            return false;
        }
        // SAFETY: the import slot: an aligned pointer, writable now, which other threads only read.
        let atomic = unsafe { AtomicUsize::from_ptr(ptr::with_exposed_provenance_mut(slot)) };
        REAL_INIT.store(atomic.load(Ordering::Acquire), Ordering::Release);
        atomic.store((hook_init_subsystem as *const ()).addr(), Ordering::Release);
        // SAFETY: puts the protection back.
        unsafe { VirtualProtect(ptr::with_exposed_provenance_mut(slot), 8, old, &raw mut old) };
        true
    });
    if !swapped {
        log_failure(b"the game does not import SDL_InitSubSystem (game updated?), the mod starts at mission load",
                    GetLastError());
    }
    1
}
