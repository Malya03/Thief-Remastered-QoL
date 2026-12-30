// SPDX-License-Identifier: MPL-2.0
//! The mod's state and files, in safe code: the gameplay state and the mouse bookkeeping behind locks,
//! thief_mousefix.log, the debug log, thief_mousefix.cfg, and the start. The hooks in `ffi` turn the
//! game's calls into calls here.
//!
//! Every hook runs on the game's main thread, except the raw input hook, on SDL's input thread, which
//! takes only [`MOUSE`]. A hook that finds [`MOD`] taken was called from inside another one (a game
//! function the mod calls, calling a hooked one): it does what the game would without the mod. The climb
//! grab check, which the game's jump makes, reads atomics instead (`hooks::REGRAB_OBJ`).

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use mousefix_core::gameplay::State;
use mousefix_core::mouse::{self, Mouse};
use mousefix_core::privacy::mask;
use mousefix_core::settings::Setting;
use mousefix_core::VERSION;

use crate::ffi::{self, Live};

/// The gameplay state (`None` before the start).
pub static MOD: Mutex<Option<State>> = Mutex::new(None);
/// The mouse bookkeeping, shared with SDL's raw input thread (`None` before the start).
pub static MOUSE: Mutex<Option<Mouse>> = Mutex::new(None);
static LOG: Mutex<Option<File>> = Mutex::new(None);
static DBG: Mutex<Option<File>> = Mutex::new(None);
/// thief_mousefix.cfg as a quit is to write it (a change still waiting for its half second).
static PENDING: Mutex<Option<String>> = Mutex::new(None);
static CFG: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
static STATUS: OnceLock<&'static str> = OnceLock::new();
static MODULES_LOGGED: OnceLock<()> = OnceLock::new();

fn lock<T>(m: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    m.lock().ok() // a poisoned lock needs a panic, which aborts (panic = "abort")
}

/// Runs `f` on the gameplay state; `None` if there is none yet or it is taken (a nested hook).
pub fn with_state<R>(f: impl FnOnce(&mut State, &mut Live) -> R) -> Option<R> {
    let mut guard = MOD.try_lock().ok()?;
    let st = guard.as_mut()?;
    Some(f(st, &mut Live))
}

/// Runs `f` on the mouse bookkeeping; `None` before the start.
pub fn with_mouse<R>(f: impl FnOnce(&mut Mouse) -> R) -> Option<R> {
    lock(&MOUSE)?.as_mut().map(f)
}

/// A line of thief_mousefix.log, after the local time. The file is unbuffered and each line is one
/// write, so a crash keeps every line before it and threads do not mix theirs.
pub fn log(line: &str) {
    let t = ffi::local_time();
    let text = format!("{:02}:{:02}:{:02}.{:03} {line}\n", t.hour, t.minute, t.second, t.ms);
    if let Some(Some(f)) = lock(&LOG).as_deref_mut() {
        let _ = f.write_all(text.as_bytes()); // nowhere to report a log that cannot be written
    }
}

/// Whether the debug log (THIEF_MOUSEFIX_DEBUG=<path>) is on.
pub fn debugging() -> bool {
    lock(&DBG).is_some_and(|d| d.is_some())
}

/// A line of the debug log, if on.
pub fn debug(line: &str) {
    if let Some(Some(f)) = lock(&DBG).as_deref_mut() {
        let _ = f.write_all(format!("{line}\n").as_bytes());
    }
}

/// A path for the log, with no user names in it.
#[must_use]
pub fn masked(path: &str) -> String {
    let env = |k| std::env::var(k).ok();
    mask(path, env("USERPROFILE").as_deref(), env("USERNAME").as_deref())
}

/// Writes thief_mousefix.cfg: beside it, then moved over it, so it is always a whole one.
pub fn write_cfg(text: &str) -> bool {
    let Some((cfg, tmp)) = CFG.get() else { return false };
    fs::write(tmp, text).is_ok() && fs::rename(tmp, cfg).is_ok()
}

/// What a quit is to write (`None`: nothing).
pub fn set_pending(text: Option<&str>) {
    if let Some(mut p) = lock(&PENDING) {
        *p = text.map(str::to_owned);
    }
}

/// At process exit (DLL_PROCESS_DETACH), for a quit that skipped SDL_Quit: the change still waiting.
/// It only tries the lock: a thread that held it is gone, and the loader lock is held.
pub fn flush_at_exit() {
    let Ok(mut p) = PENDING.try_lock() else { return };
    if let Some(text) = p.take() {
        write_cfg(&text);
    }
}

/// The poll's hook: SDL gave `d` this frame. The mouse bookkeeping, then each frame's gameplay work.
pub fn poll(d: [f32; 2]) {
    let t = ffi::now_ticks();
    let Some((p, idle)) = with_mouse(|m| (m.poll(t, d), m.idle_ticks)) else { return };
    if let Some(s) = p.report {
        let slowdown = with_state(|st, _| st.settings.on(Setting::SwordSlowdown)).unwrap_or(true);
        log(&mouse::line(&s, t, idle, slowdown));
        if MODULES_LOGGED.set(()).is_ok() {
            log_modules();
        }
    }
    if debugging() && (d != [0.0; 2] || !p.fresh) {
        debug(&format!("P {t} {} {} {} {}", ffi::thread_id(), fmt(d[0]), fmt(d[1]), i32::from(p.fresh)));
    }
    with_state(|st, g| {
        st.options_frame(g);
        st.save_when_due(g, t);
    });
}

fn fmt(v: f32) -> String {
    mousefix_core::cfmt::g(f64::from(v))
}

/// The binder's value for mouse_axisx (0) or mouse_axisy (1); `stock` is the game's.
pub fn axis(stock: i32, axis: usize) -> f32 {
    let t = ffi::now_ticks();
    let v = with_mouse(|m| m.axis(t, stock, axis)).unwrap_or(0.0);
    if debugging() {
        debug(&format!("A {t} {} {axis} {stock} {}", ffi::thread_id(), fmt(v)));
    }
    v
}

/// A frame's turn in angle units (yaw, pitch), rounded with the remainder carried.
pub fn turn(yaw: f32, pitch: f32, speed: i32) -> [i32; 2] {
    let cam = Live.camera();
    let Some(out) = with_state(|st, _| st.turn(yaw, pitch, speed, cam)) else {
        return mousefix_core::turn::Turn::default().units(yaw, pitch, 1.0).units;
    };
    with_mouse(|m| m.turned(out.asked, speed));
    if debugging() {
        let c = with_state(|st, _| st.turn.carry()).unwrap_or_default();
        debug(&format!("T {} {} {} {} {} {:.4} {:.4} {speed}", ffi::now_ticks(), mousefix_core::cfmt::g(out.asked[0]),
                       mousefix_core::cfmt::g(out.asked[1]), out.units[0], out.units[1], c[0], c[1]));
    }
    out.units
}

/// SDL's raw input thread read `n` packets: `mice` relative mouse ones moving `sum`, `got` of them
/// from a call that failed.
pub fn raw(n: u32, mice: u32, got: u32, sum: [i64; 2]) {
    with_mouse(|m| m.raw(mice, got, sum));
    if debugging() {
        debug(&format!("R {} {n} {} {} {got}", ffi::now_ticks(), sum[0], sum[1]));
    }
}

/// Patches the game once (whichever entry point comes first; the other waits for it and gets the same
/// status); "active" or why not. Both entry points run on the game's main thread, as every patched code
/// site does (only SDL's raw input thread is another, and it reaches the mod through an import slot
/// swapped atomically): while the code is patched, the main thread is here, so no thread runs it half
/// written.
pub fn start(started_by: &str) -> &'static str {
    STATUS.get_or_init(|| start_once(started_by))
}

fn start_once(started_by: &str) -> &'static str {
    let dir = open_log();
    let d = ffi::local_time();
    log(&format!("thief_mousefix {VERSION} started by {started_by}, {:04}-{:02}-{:02}", d.year, d.month, d.day));
    log_system();
    let freq = ffi::ticks_per_second();
    let mut st = State::new(freq);
    let text = dir.as_deref().and_then(read_cfg);
    st.load_settings(&mut Live, text.as_deref());
    let skips = (st.settings.on(Setting::SkipLogos), st.settings.on(Setting::SkipIntro));
    if let Some(mut m) = lock(&MOD) {
        *m = Some(st);
    }
    if let Some(mut m) = lock(&MOUSE) {
        *m = Some(Mouse::new(freq));
    }
    if let Some(path) = std::env::var_os("THIEF_MOUSEFIX_DEBUG").filter(|p| !p.is_empty())
        && let (Ok(f), Some(mut d)) = (File::create(path), lock(&DBG))
    {
        *d = Some(f);
    }
    // Patched code calls into this DLL, so it must never unload.
    let (status, options) = if ffi::pin_module() {
        ffi::install(skips)
    } else {
        ("could not pin the module, nothing patched", Err("not installed"))
    };
    if options.is_ok() {
        with_state(|st, _| st.options = true);
    }
    log(&format!("thief_mousefix {VERSION}: {status}"));
    log(&format!("gameplay options: {}", options.err().unwrap_or("active")));
    debug(&format!("S {VERSION} {status}"));
    status
}

/// The engine's own log needs monolog enabled, so the mod writes thief_mousefix.log next to this DLL,
/// anew each run. thief_mousefix.cfg goes there too: returns the folder.
fn open_log() -> Option<PathBuf> {
    let Some(dir) = ffi::own_path().and_then(|p| p.parent().map(PathBuf::from)) else {
        ffi::debug_string("thief_mousefix: could not get the DLL's path: no log, no thief_mousefix.cfg\n");
        return None;
    };
    if let (Ok(f), Some(mut l)) = (File::create(dir.join("thief_mousefix.log")), lock(&LOG)) {
        *l = Some(f);
    }
    Some(dir)
}

/// thief_mousefix.cfg in `dir`, if there is one. One that is there but cannot be read (locked, no access)
/// is left alone: default settings for this run, and nothing saved over it.
fn read_cfg(dir: &Path) -> Option<String> {
    let cfg = dir.join("thief_mousefix.cfg");
    let text = match fs::read(&cfg) {
        Ok(b) => Some(String::from_utf8_lossy(&b).into_owned()),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => {
            log(&format!("thief_mousefix.cfg cannot be read ({e}): default settings, no changes saved"));
            return None;
        }
    };
    let _ = CFG.set((cfg, dir.join("thief_mousefix.cfg.new")));
    text
}

/// What the mod runs on: Windows (or Wine) version, the game exe's build, SDL, and which dxgi.dll the
/// game loaded (the mod's own one starts it with the game).
fn log_system() {
    if let Some((major, minor, build)) = ffi::os_version() {
        let wine = ffi::wine_version().map(|w| format!(", Wine {w}")).unwrap_or_default();
        log(&format!("Windows {major}.{minor} build {build}{wine}"));
    }
    let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let size = fs::metadata(&exe).map(|m| m.len()).unwrap_or(0);
    let v = ffi::sdl_version();
    log(&format!("game {}: {size} bytes, PE time stamp {:#010x}, SDL {}.{}.{}", masked(&exe), ffi::exe_time_stamp(),
                 v / 1_000_000, v / 1000 % 1000, v % 1000));
    if let Some(p) = ffi::module_path("dxgi.dll") {
        log(&format!("dxgi.dll {}", masked(&p)));
    }
    let env = |k| std::env::var(k).ok().filter(|v| !v.is_empty());
    if let Some(p) = env("THIEF_MOUSEFIX_DXGI") {
        log(&format!("dxgi.dll: {}", masked(&p))); // set by dxgi.dll
    }
    // dxgi.dll could not start the mod and wrote why into this log, which open_log has begun anew since
    if let Some(why) = env("THIEF_MOUSEFIX_LOADER") {
        log(&format!("dxgi.dll did not start the mod: {}", masked(&why)));
    }
}

/// Modules from outside the Windows folder: the game's own, and overlays or hooks that could get in the
/// way of input (Steam, Discord, RivaTuner, ReShade...).
fn log_modules() {
    let windir = ffi::windows_dir().map(|w| w.to_ascii_lowercase());
    for m in ffi::modules() {
        if windir.as_ref().is_none_or(|w| !m.to_ascii_lowercase().starts_with(w.as_str())) {
            log(&format!("module {}", masked(&m)));
        }
    }
}

/// The script module's start, at mission load; the status for the engine's log the first time.
pub fn script_module_init(name: Option<&str>) -> Option<&'static str> {
    let status = start("the mod package at mission load");
    log(&format!("mission loading: script module {}", name.unwrap_or("(no name)")));
    static LOGGED: OnceLock<()> = OnceLock::new();
    let first = LOGGED.set(()).is_ok();
    with_state(|st, g| {
        if st.options && !st.scripts_told {
            st.tell_scripts(g);
        }
        if first && st.options && !st.commands_set_up {
            mousefix_core::gameplay::Game::log(
                g,
                "gameplay options: the module started after the game set up input (no dxgi.dll start), so the \
                 toggles, Block Cancels Bow, Thief 2 Speed Tiers, the zoom, detach and run keys and Auto Bunny Hop \
                 are off, and the startup videos were not skipped",
            );
        }
    });
    first.then_some(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfg_is_replaced_whole_and_flushed_at_exit() {
        let dir = std::env::temp_dir().join(format!("thief_mousefix_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (cfg, tmp) = (dir.join("thief_mousefix.cfg"), dir.join("thief_mousefix.cfg.new"));
        fs::create_dir(&cfg).unwrap(); // there, but not to be read as a file
        assert!(read_cfg(&dir).is_none() && !write_cfg("crosshair 1\n") && cfg.is_dir());
        fs::remove_dir(&cfg).unwrap();
        assert!(read_cfg(&dir).is_none()); // none yet: this run's is written there
        assert!(write_cfg("bow_aim_sensitivity 1\n"));
        assert!(write_cfg("bow_aim_sensitivity 0.5\ncrosshair 2\n"));
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "bow_aim_sensitivity 0.5\ncrosshair 2\n");
        assert!(!tmp.exists());
        set_pending(Some("crosshair 3\n"));
        flush_at_exit();
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "crosshair 3\n");
        flush_at_exit(); // nothing pending: nothing written
        set_pending(Some("crosshair 4\n"));
        set_pending(None);
        flush_at_exit();
        assert_eq!(fs::read_to_string(&cfg).unwrap(), "crosshair 3\n");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn paths_are_masked_with_the_environment() {
        let profile = std::env::var("USERPROFILE").unwrap();
        let user = std::env::var("USERNAME").unwrap();
        assert_eq!(masked(&format!("{profile}\\AppData\\x.dll")), "%USERPROFILE%\\AppData\\x.dll");
        if user.len() > 1 {
            assert_eq!(masked(&format!("D:\\{user}\\Thief")), "D:\\%USERNAME%\\Thief");
        }
        assert_eq!(masked("Z:\\home\\someone\\Games"), "Z:\\home\\%USER%\\Games");
    }
}
