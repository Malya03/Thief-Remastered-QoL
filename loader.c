/* SPDX-License-Identifier: MPL-2.0 */
/*
 * dxgi.dll for thief_mousefix: starts the mod when the game starts, before the main menu.
 *
 * Thief1Remastered.exe imports dxgi.dll, so Windows loads this file from the game folder before the
 * system one (dxgi is not a KnownDLL). Proton with DXVK, its default, does the same: it sets
 * dxgi=n (native), which searches the game folder first. On process attach this file only points
 * the exe's import of SDL3.dll!SDL_InitSubSystem at itself; the game's first call to it (its main
 * thread, at startup, before the window, renderer and input exist, outside the loader lock) loads
 * thief_mousefix-windows-x86_64.dll from this file's folder and calls MousefixStart, which patches the
 * game. DllMain loads no DLL and waits on nothing; if it cannot find or swap the slot, it writes why
 * into thief_mousefix.log (CreateFileW, WriteFile) and THIEF_MOUSEFIX_LOADER, as log_failure does when
 * the DLL is missing or does not load. The game then runs as stock until the mod's DML starts the DLL
 * at the first mission, which begins thief_mousefix.log anew and logs THIEF_MOUSEFIX_LOADER in it.
 *
 * Every export of the system dxgi.dll (the set ReShade's dxgi.dll also exports) is a stub that jumps
 * to the same export of the real dxgi.dll, so the arguments pass through untouched whatever they
 * are. The real one is another dxgi.dll set in thief_mousefix.ini (ReShade's or Luma's renamed,
 * dxgi_reshade.dll by default when present; see load_chain), else the system DLL, loaded by full path
 * (a plain "dxgi.dll" would find this file again). Both load at the first SDL_InitSubSystem call (or
 * the first dxgi call, if that comes first), outside the loader lock.
 */
#include <windows.h>

#define EXPORTS(X)                                                                                     \
    X(0, CreateDXGIFactory)                                                                            \
    X(1, CreateDXGIFactory1)                                                                           \
    X(2, CreateDXGIFactory2)                                                                           \
    X(3, DXGID3D10CreateDevice)                                                                        \
    X(4, DXGID3D10CreateLayeredDevice)                                                                 \
    X(5, DXGID3D10ETWRundown)                                                                          \
    X(6, DXGID3D10GetLayeredDeviceSize)                                                                \
    X(7, DXGID3D10RegisterLayers)                                                                      \
    X(8, CompatValue)                                                                                  \
    X(9, CompatString)                                                                                 \
    X(10, DXGIDisableVBlankVirtualization)                                                             \
    X(11, DXGIDumpJournal)                                                                             \
    X(12, DXGIDeclareAdapterRemovalSupport)                                                            \
    X(13, DXGIGetDebugInterface1)                                                                      \
    X(14, DXGIReportAdapterConfiguration)
#define COUNT_EXPORT(i, name) +1
#define NAME_EXPORT(i, name) #name,
#define STUB_EXPORT(i, name) ".globl " #name "\n" #name ":\n    movl $" #i ", %eax\n    jmp dispatch\n"

enum { EXPORT_COUNT = 0 EXPORTS(COUNT_EXPORT) };
static const char *const export_names[EXPORT_COUNT] = {EXPORTS(NAME_EXPORT)};
__attribute__((used)) void *dxgi_real[EXPORT_COUNT]; /* read by the stubs below */

static WCHAR path[32768]; /* this file's path, then a file next to it; no path is longer */
static WCHAR *dir_end;
static INIT_ONCE started = INIT_ONCE_STATIC_INIT, resolved = INIT_ONCE_STATIC_INIT;

/* Tells the mod DLL, which logs it, which dxgi.dll the exports go to: what + file, and when error is
   not 0, that it failed with it. */
static void report(const WCHAR *what, const WCHAR *file, DWORD error)
{
    static WCHAR line[32768 + 128];
    WCHAR digits[12], *d = digits + 11;
    DWORD e = error;

    *d = 0;
    do
        *--d = (WCHAR)(L'0' + e % 10);
    while ((e /= 10) && d > digits);
    lstrcpyW(line, what);
    lstrcatW(line, file);
    if (error) {
        lstrcatW(line, L" (Windows error ");
        lstrcatW(line, d);
        lstrcatW(line, L"), using the system dxgi.dll");
    }
    SetEnvironmentVariableW(L"THIEF_MOUSEFIX_DXGI", line);
}

/* The dxgi.dll to chain to (ReShade's, Luma's), from thief_mousefix.ini next to this file:
       [dxgi]
       chain=dxgi_reshade.dll
   a path relative to this file's folder, or a full path; chain= (empty) turns it off. Without the
   line, dxgi_reshade.dll is chained when it is there. Loaded here, outside the loader lock. */
static HMODULE load_chain(WCHAR *file, DWORD size)
{
    static WCHAR ini[32768], name[32768];
    HMODULE m;
    DWORD n = (DWORD)(dir_end - path);

    if (!dir_end || n + 40 > size)
        return NULL;
    lstrcpynW(ini, path, (int)n + 1);
    lstrcpyW(ini + n, L"thief_mousefix.ini");
    if (!GetPrivateProfileStringW(L"dxgi", L"chain", L"\x01", name, sizeof name / sizeof *name, ini)) {
        report(L"chain= is empty in ", ini, 0);
        return NULL;
    }
    if (name[0] == L'\\' || name[0] == L'/' || (name[0] && name[1] == L':')) {
        lstrcpynW(file, name, (int)size); /* a full path */
    } else {
        lstrcpynW(file, path, (int)n + 1);
        lstrcpynW(file + n, name[0] == 1 ? L"dxgi_reshade.dll" : name, (int)(size - n));
        if (name[0] == 1 && GetFileAttributesW(file) == INVALID_FILE_ATTRIBUTES)
            return NULL;
    }
    if (!(m = LoadLibraryW(file))) {
        report(L"could not load ", file, GetLastError());
    } else if (m == GetModuleHandleW(NULL) || GetProcAddress(m, "MousefixDxgi")) {
        FreeLibrary(m); /* this file again, or another copy of it: would call itself forever */
        report(L"a copy of this dxgi.dll is set as the chain: ", file, ERROR_INVALID_PARAMETER);
        m = NULL;
    } else {
        report(L"chained to ", file, 0);
    }
    return m;
}

static BOOL CALLBACK resolve(INIT_ONCE *once, void *param, void **context)
{
    static WCHAR file[32768];
    HMODULE chain = load_chain(file, sizeof file / sizeof *file), dxgi = NULL;
    UINT n;

    (void)once, (void)param, (void)context;
    for (int i = 0; chain && i < EXPORT_COUNT; i++)
        dxgi_real[i] = (void *)GetProcAddress(chain, export_names[i]);
    for (int i = 0; i < EXPORT_COUNT; i++) {
        if (dxgi_real[i])
            continue;
        if (!dxgi) { /* any export the chained DLL lacks comes from the system one */
            n = GetSystemDirectoryW(file, MAX_PATH);
            if (!n || n >= MAX_PATH)
                return TRUE;
            lstrcpyW(file + n, L"\\dxgi.dll");
            if (!(dxgi = LoadLibraryW(file)))
                return TRUE;
        }
        dxgi_real[i] = (void *)GetProcAddress(dxgi, export_names[i]);
    }
    return TRUE;
}

__attribute__((used)) void dxgi_resolve(void)
{
    InitOnceExecuteOnce(&resolved, resolve, NULL, NULL);
}

/* Exported so that a dxgi.dll configured as the chain can be told to be this one. */
__declspec(dllexport) void MousefixDxgi(void)
{
}

/* Each stub puts its index in eax. dispatch jumps to the real export; dispatch_slow resolves first,
   saving the argument registers around the call. A missing export returns E_FAIL. The first call
   loads the chained dxgi (LoadLibrary): one made from another DLL's DllMain would do that under the
   loader lock. No caller is known to; the game creates its factory from its main thread. */
__asm__(".text\n" EXPORTS(STUB_EXPORT)
        "dispatch:\n"
        "    leaq dxgi_real(%rip), %r10\n"
        "    movq (%r10,%rax,8), %r11\n"
        "    testq %r11, %r11\n"
        "    jz dispatch_slow\n"
        "    jmp *%r11\n"
        "dispatch_slow:\n" /* entered with the caller's return address on top, like a call */
        "    .seh_proc dispatch_slow\n"
        "    pushq %rax\n" /* five pushes on an entry rsp of 8 mod 16, then 0x60: aligned for the call */
        "    .seh_pushreg %rax\n"
        "    pushq %rcx\n"
        "    .seh_pushreg %rcx\n"
        "    pushq %rdx\n"
        "    .seh_pushreg %rdx\n"
        "    pushq %r8\n"
        "    .seh_pushreg %r8\n"
        "    pushq %r9\n"
        "    .seh_pushreg %r9\n"
        "    subq $0x60, %rsp\n"
        "    .seh_stackalloc 0x60\n"
        "    .seh_endprologue\n"
        "    movdqu %xmm0, 0x20(%rsp)\n"
        "    movdqu %xmm1, 0x30(%rsp)\n"
        "    movdqu %xmm2, 0x40(%rsp)\n"
        "    movdqu %xmm3, 0x50(%rsp)\n"
        "    call dxgi_resolve\n"
        "    movdqu 0x20(%rsp), %xmm0\n"
        "    movdqu 0x30(%rsp), %xmm1\n"
        "    movdqu 0x40(%rsp), %xmm2\n"
        "    movdqu 0x50(%rsp), %xmm3\n"
        "    addq $0x60, %rsp\n"
        "    popq %r9\n"
        "    popq %r8\n"
        "    popq %rdx\n"
        "    popq %rcx\n"
        "    popq %rax\n"
        "    leaq dxgi_real(%rip), %r10\n"
        "    movq (%r10,%rax,8), %r11\n"
        "    testq %r11, %r11\n"
        "    jz 1f\n"
        "    jmp *%r11\n"
        "1:  movl $0x80004005, %eax\n"
        "    ret\n"
        "    .seh_endproc\n");

static _Bool (*real_init_subsystem)(UINT32 flags); /* SDL3 returns a C bool */

/* When the mod DLL cannot start, nothing else can say why: write thief_mousefix.log here. Also from
   DllMain, where only kernel32 file calls run (no DLL loads, no waits). */
static void log_failure(const char *what, DWORD error)
{
    char line[256], digits[12], *d = digits + sizeof digits - 1, *msg;
    HANDLE f;
    DWORD written;

    *d = 0;
    do
        *--d = (char)('0' + error % 10);
    while ((error /= 10) && d > digits);
    lstrcpyA(line, "thief_mousefix dxgi.dll: ");
    msg = line + lstrlenA(line);
    lstrcatA(line, what);
    lstrcatA(line, " (Windows error ");
    lstrcatA(line, d);
    lstrcatA(line, ")");
    SetEnvironmentVariableA("THIEF_MOUSEFIX_LOADER", msg); /* for the mod's log, if the DML starts it later */
    lstrcatA(line, "\r\n");
    if (!dir_end) {
        OutputDebugStringA(line);
        return;
    }
    lstrcpyW(dir_end, L"thief_mousefix.log");
    f = CreateFileW(path, GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (f != INVALID_HANDLE_VALUE) {
        WriteFile(f, line, lstrlenA(line), &written, NULL);
        CloseHandle(f);
    }
}

static BOOL CALLBACK start_mod(INIT_ONCE *once, void *param, void **context)
{
    HMODULE mod;
    FARPROC start;

    (void)once, (void)param, (void)context;
    if (!dir_end)
        return TRUE; /* logged in DllMain */
    lstrcpyW(dir_end, L"thief_mousefix-windows-x86_64.dll");
    if (!(mod = LoadLibraryW(path)))
        log_failure("could not load thief_mousefix-windows-x86_64.dll from the game folder", GetLastError());
    else if (!(start = GetProcAddress(mod, "MousefixStart")))
        log_failure("thief_mousefix-windows-x86_64.dll has no MousefixStart (not from this zip?)", GetLastError());
    else
        ((void (*)(void))(void *)start)();
    return TRUE;
}

/* Stands in for SDL_InitSubSystem in the exe's import table: starts the mod once, then passes on. */
static _Bool hook_init_subsystem(UINT32 flags)
{
    dxgi_resolve(); /* first: the mod DLL logs which dxgi.dll it is */
    InitOnceExecuteOnce(&started, start_mod, NULL, NULL);
    return real_init_subsystem(flags);
}

/* The exe's import table slot of SDL3.dll!SDL_InitSubSystem, or NULL (no C runtime here). */
static void **init_subsystem_slot(void)
{
    BYTE *exe = (BYTE *)GetModuleHandleW(NULL);
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(exe + ((IMAGE_DOS_HEADER *)exe)->e_lfanew);
    IMAGE_DATA_DIRECTORY dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];

    if (!dir.VirtualAddress)
        return NULL;
    for (IMAGE_IMPORT_DESCRIPTOR *d = (IMAGE_IMPORT_DESCRIPTOR *)(exe + dir.VirtualAddress); d->Name; d++) {
        IMAGE_THUNK_DATA *names = (IMAGE_THUNK_DATA *)(exe + (d->OriginalFirstThunk ? d->OriginalFirstThunk
                                                                                    : d->FirstThunk));
        if (lstrcmpiA((const char *)(exe + d->Name), "SDL3.dll"))
            continue;
        for (int i = 0; names[i].u1.AddressOfData; i++)
            if (!IMAGE_SNAP_BY_ORDINAL(names[i].u1.Ordinal) &&
                !lstrcmpA((const char *)((IMAGE_IMPORT_BY_NAME *)(exe + names[i].u1.AddressOfData))->Name,
                          "SDL_InitSubSystem"))
                return (void **)(exe + d->FirstThunk) + i;
    }
    return NULL;
}

/* Under the loader lock: nothing here loads a DLL or waits; one import slot is swapped. */
BOOL WINAPI DllMain(HINSTANCE self, DWORD reason, LPVOID reserved)
{
    DWORD n, old;
    void **slot;

    (void)reserved;
    if (reason != DLL_PROCESS_ATTACH)
        return TRUE;
    DisableThreadLibraryCalls(self);
    n = GetModuleFileNameW(self, path, sizeof path / sizeof *path - 40);
    for (DWORD i = 0; n < sizeof path / sizeof *path - 40 && i < n; i++)
        if (path[i] == L'\\' || path[i] == L'/')
            dir_end = path + i + 1;
    if (!dir_end) {
        log_failure("could not get the path of dxgi.dll", GetLastError());
        return TRUE;
    }
    if (!(slot = init_subsystem_slot()) || !VirtualProtect(slot, sizeof *slot, PAGE_READWRITE, &old)) {
        log_failure("the game does not import SDL_InitSubSystem (game updated?), the mod starts at mission load",
                    GetLastError());
        return TRUE;
    }
    real_init_subsystem = (_Bool (*)(UINT32))*slot;
    InterlockedExchangePointer(slot, (void *)hook_init_subsystem);
    VirtualProtect(slot, sizeof *slot, old, &old);
    return TRUE;
}
