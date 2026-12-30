// SPDX-License-Identifier: MPL-2.0
//! The gameplay options, the key bindings and the settings' life, as a state machine over the game,
//! which it reaches only through [`Game`] (the game DLL implements it over the game's memory; the
//! tests over a fake).
//!
//! The toggles wrap the game's command handlers in its static command tables, and the mod registers
//! commands of its own; the engine copies those tables when it sets up input, before the first mission,
//! so these, the default keys and the skipped startup videos need the dxgi.dll start.

use crate::cfmt::{atof, cut, g as fmt_g};
use crate::conv::{f64_to_f32, lround, lroundf, u32_to_f32};
use crate::menu::{self, EditCtx, Page, SETTING_DOC};
use crate::settings::{parse_menu, MenuChange, Setting as S, Settings, Value};
use crate::turn::{self, Turn, BOW_PULL_SPEED, SWORD_SPEED};

/// A game command the mod wraps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    /// block
    Block,
    /// use_weapon
    Use,
    /// jump
    Jump,
    /// leanleft
    LeanLeft,
    /// leanright
    LeanRight,
    /// leanforward
    LeanForward,
    /// creepon
    Creep,
    /// forward
    Forward,
    /// joyforward
    JoyForward,
    /// runon
    RunOn,
}

impl Cmd {
    /// The name its handler is called with (the handlers of use_weapon and joyforward read it).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Cmd::Block => "block",
            Cmd::Use => "use_weapon",
            Cmd::Jump => "jump",
            Cmd::LeanLeft => "leanleft",
            Cmd::LeanRight => "leanright",
            Cmd::LeanForward => "leanforward",
            Cmd::Creep => "creepon",
            Cmd::Forward => "forward",
            Cmd::JoyForward => "joyforward",
            Cmd::RunOn => "runon",
        }
    }
}

/// An int of the game's the mod reads (true: not 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    /// A bow attack (draw or hold) is on.
    BowAttack,
    /// The sword is equipped.
    SwordOut,
    /// Blocking.
    Blocking,
    /// Block pressed before the sword was ready.
    BlockQueued,
    /// Options > Game > Bow Zoom.
    BowZoomOn,
    /// Movement commands are ignored (the game's own check).
    InputLock,
    /// The player holds a rope or ladder, as of the last climb state.
    Climbing,
    /// creepon is on, as of the last press or release.
    CreepHeld,
}

/// A byte of the player's mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeField {
    /// Jump held, as far as mantling goes.
    Jump,
    /// Half or double speed.
    Slow,
    /// Double.
    Fast,
    /// Leaning.
    Leaning,
}

/// A float of the game's the bow zoom reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FloatVar {
    /// The bow's zoom.
    BowZoom,
    /// Seconds into the arm motion (the hold, once drawn).
    ArmTime,
    /// The game time (ms) the zoom-out began, 0 before.
    ZoomOutStart,
    /// The zoom it began from.
    ZoomOutFrom,
}

/// The key binding row waiting for a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindRow {
    /// The keys it takes; 2: keyboard and mouse.
    pub filter: i32,
    /// Its command.
    pub command: String,
}

/// The game, as the mod uses it.
pub trait Game {
    /// Calls the game's handler of `cmd` ("+cmd" bind: "1.0" on press, "0" on release); its result.
    fn call(&mut self, cmd: Cmd, val: &str, x: i32) -> usize;
    /// Jumps as [`Cmd::Jump`] pressed does. `flat`: grabbing no ledge, not even one the player already stands
    /// at, which the game checks inside that jump.
    fn hop(&mut self, flat: bool);
    /// An int of the game's.
    fn flag(&mut self, f: Flag) -> bool;
    /// The player object, 0 if none.
    fn player(&mut self) -> i32;
    /// The player's mode (its address, which identifies it), if any.
    fn mode(&mut self) -> Option<usize>;
    /// A byte of the player's mode (0 without one).
    fn mode_field(&mut self, f: ModeField) -> u8;
    /// Sets a byte of the player's mode.
    fn set_mode_field(&mut self, f: ModeField, v: u8);
    /// The mode number (7: input off).
    fn mode_number(&mut self) -> i32;
    /// The Bow script service's IsEquipped; `None` without the service.
    fn bow_equipped(&mut self) -> Option<bool>;
    /// The Bow service's AbortAttack: no shot, the arrow goes back to the quiver.
    fn bow_abort(&mut self) -> i32;
    /// Refreshes the climbing flag (and the jump's ground flags).
    fn climb_state(&mut self);
    /// Lets go of a rope or ladder without the jump-off.
    fn climb_break(&mut self, obj: i32);
    /// No rope or ladder grab for `obj` until tick `until`. Kept outside [`State`]: the jump handler, called
    /// with the state taken, runs the grab check too.
    fn block_grab(&mut self, obj: i32, until: i64);
    /// Whether the object stands on something.
    fn on_ground(&mut self, obj: i32) -> bool;
    /// Sets a Dark config variable (an int) for the HUD script.
    fn config_set(&mut self, name: &str, value: i64);
    /// The tick count (QueryPerformanceCounter).
    fn now_ticks(&mut self) -> i64;
    /// A line of thief_mousefix.log.
    fn log(&mut self, line: &str);
    /// A line of the debug log (THIEF_MOUSEFIX_DEBUG), if on.
    fn debug(&mut self, line: &str) {
        let _ = line;
    }
    /// The head speed: the turn is divided by 0x6000 / it.
    fn head_speed(&mut self) -> i32;
    /// The zoom the bow multiplies the view by (the camera's [1]); `None` without a camera.
    fn camera_zoom(&mut self) -> Option<f32>;
    /// Sets it.
    fn set_camera_zoom(&mut self, z: f32);
    /// A float of the bow zoom's.
    fn float(&mut self, v: FloatVar) -> f32;
    /// Sets it.
    fn set_float(&mut self, v: FloatVar, x: f32);
    /// The game time, ms.
    fn now_ms(&mut self) -> u32;
    /// Whether the input binder is there (its vtable the one checked).
    fn binder(&mut self) -> bool;
    /// Runs a binder command line; its text (`None` for none).
    fn binder_run(&mut self, line: &str) -> Option<String>;
    /// The binder's context (1: in game).
    fn binder_context(&mut self) -> i32;
    /// Sets it.
    fn set_binder_context(&mut self, c: i32);
    /// The first key `cmd` is bound to, "" if none.
    fn binder_first_key(&mut self, cmd: &str) -> String;
    /// Registers the mod's commands (+mousefix_zoom, +mousefix_detach) with the binder.
    fn binder_add_commands(&mut self);
    /// The game's input set-up (command tables, then user.bnd).
    fn setup_input(&mut self);
    /// The game's call that makes the player's mode.
    fn make_mode(&mut self);
    /// The key binding row waiting for a key, if any.
    fn bind_row(&mut self) -> Option<BindRow>;
    /// When it began to wait.
    fn bind_started(&mut self) -> f64;
    /// Draws the row anew with `label` (then puts its own label back).
    fn redraw_row(&mut self, label: &str);
    /// Writes thief_mousefix.cfg (beside it, then over it); whether it worked.
    fn write_cfg(&mut self, text: &str) -> bool;
    /// The cfg text a quit is to write (`None`: nothing to write).
    fn cfg_pending(&mut self, text: Option<&str>);
}

const DOWN: &str = "1.0";
const UP: &str = "0";
/// The draw a release shoots from; below, the arrow goes back (0x140455f11: > 0.15).
pub const BOW_READY: f32 = 0.15;
/// After Safe Detach, no rope or ladder grab for this long.
pub const REGRAB_MS: i64 = 400;
/// A key in use: a second press sooner than this (a wheel notch) does not replace.
pub const CONFIRM_MS: i64 = 400;
/// Default keys of the mod's commands, free in the game's own bindings.
pub const DEFAULT_KEYS: [(&str, &str); 3] = [("f", "+runon"), ("g", "+mousefix_detach"), ("t", "+mousefix_zoom")];

fn pressed(val: &str) -> bool {
    atof(val) != 0.0
}

fn lean_cmd(i: usize) -> Cmd {
    match i {
        0 => Cmd::LeanLeft,
        1 => Cmd::LeanRight,
        _ => Cmd::LeanForward,
    }
}

fn bare_modifier(key: &str) -> bool {
    matches!(key, "ctrl" | "alt" | "shift")
}

/// Where a menu document goes (see [`State::route`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// A change, taken; the menu gets no document.
    Handled,
    /// A page of the mod's.
    Page(Page),
    /// A stock document, maybe edited.
    Stock,
}

/// Everything the mod keeps between calls.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools)] // the C module's flags, one each
pub struct State {
    /// The settings.
    pub settings: Settings,
    /// The gameplay options are active (their signatures and checks passed).
    pub options: bool,
    /// The engine set up input after the mod hooked it.
    pub commands_set_up: bool,
    /// The script variables are set (config is up by the first menu).
    pub scripts_told: bool,
    /// Ticks in a second.
    pub idle_ticks: i64,
    /// The turn's remainder.
    pub turn: Turn,
    zoom_key: bool,
    jump_key: bool,
    bow_pull: f32,
    run_held: bool,
    walk_held: bool,
    creep_on: bool,
    forward_key: f64,
    joy_forward: f64,
    block_latched: bool,
    aim_latched: bool,
    lean_held: Option<usize>,
    keep_block: bool,
    keep_use: bool,
    keep_lean: [bool; 3],
    keep_creep: bool,
    use_down: bool,
    keys_unsaved: bool,
    save_due: i64,
    cfg_text: String,
    airborne: bool,
    known_mode: Option<usize>,
    known_made: u32,
    modes_made: u32,
    told_toggles: i32,
    told_pct: i32,
    told_state: i32,
    zooming: bool,
    zoom_from: f32,
    zoom_since: f32,
    zoom_out_ms: u32,
    asked: String,
    let_go: String,
    asked_in: f64,
    asked_at: i64,
    binds_page: Option<Vec<u8>>,
}

impl State {
    /// A fresh state: default settings, options off until the install says otherwise.
    #[must_use]
    pub fn new(idle_ticks: i64) -> State {
        State {
            settings: Settings::default(),
            options: false,
            commands_set_up: false,
            scripts_told: false,
            idle_ticks,
            turn: Turn::default(),
            zoom_key: false,
            jump_key: false,
            bow_pull: -1.0,
            run_held: false,
            walk_held: false,
            creep_on: false,
            forward_key: 0.0,
            joy_forward: 0.0,
            block_latched: false,
            aim_latched: false,
            lean_held: None,
            keep_block: false,
            keep_use: false,
            keep_lean: [false; 3],
            keep_creep: false,
            use_down: false,
            keys_unsaved: false,
            save_due: 0,
            cfg_text: String::new(),
            airborne: false,
            known_mode: None,
            known_made: 0,
            modes_made: 0,
            told_toggles: -1,
            told_pct: -1,
            told_state: -1,
            zooming: false,
            zoom_from: 0.0,
            zoom_since: 0.0,
            zoom_out_ms: 0,
            asked: String::new(),
            let_go: String::new(),
            asked_in: 0.0,
            asked_at: 0,
            binds_page: None,
        }
    }

    fn on(&self, s: S) -> bool {
        self.settings.on(s)
    }

    fn tiers(&self) -> i32 {
        self.settings.choice(S::SpeedTiers)
    }

    /// The handler of a wrapped command, called by the game.
    pub fn command(&mut self, g: &mut impl Game, cmd: Cmd, val: &str, x: i32) -> usize {
        match cmd {
            Cmd::Block => self.hook_block(g, val, x),
            Cmd::Use => self.hook_use(g, val, x),
            Cmd::Jump => {
                self.jump_key = pressed(val);
                g.call(Cmd::Jump, val, x)
            }
            Cmd::LeanLeft => self.lean(g, 0, val, x),
            Cmd::LeanRight => self.lean(g, 1, val, x),
            Cmd::LeanForward => self.lean(g, 2, val, x),
            Cmd::Creep => self.hook_creep(g, val, x),
            Cmd::Forward => self.hook_forward(g, val, x),
            Cmd::JoyForward => self.hook_joyforward(g, val, x),
            Cmd::RunOn => self.hook_runon(g, val, x),
        }
    }

    fn bow_out(g: &mut impl Game) -> bool {
        g.bow_equipped() == Some(true)
    }

    fn release_block(&mut self, g: &mut impl Game) {
        self.block_latched = false;
        g.call(Cmd::Block, UP, 0);
    }

    fn hook_block(&mut self, g: &mut impl Game, val: &str, x: i32) -> usize {
        if !pressed(val) {
            if self.keep_block {
                self.keep_block = false;
                return 0;
            }
            return g.call(Cmd::Block, val, x);
        }
        self.keep_block = false;
        if self.on(S::BlockCancelsBow) && g.flag(Flag::BowAttack) && Self::bow_out(g) {
            let r = g.bow_abort();
            g.log(&format!("block cancelled the bow attack ({r})"));
            self.keep_block = true; // the game never sees this press: nothing queued for the sword
            if self.aim_latched || self.use_down {
                self.aim_latched = false;
                g.call(Cmd::Use, UP, 0); // the draw is over: its release now, before any new draw
                self.keep_use = self.use_down; // held (no toggle): its own release would come later
            }
            return 0;
        }
        if self.on(S::BlockToggle) && g.flag(Flag::SwordOut) {
            self.keep_block = true;
            if self.block_latched || g.flag(Flag::Blocking) || g.flag(Flag::BlockQueued) {
                self.release_block(g);
                return 0;
            }
            self.block_latched = true;
        }
        g.call(Cmd::Block, val, x)
    }

    fn hook_use(&mut self, g: &mut impl Game, val: &str, x: i32) -> usize {
        if !pressed(val) {
            self.use_down = false;
            if self.keep_use {
                self.keep_use = false;
                return 0;
            }
            return g.call(Cmd::Use, val, x);
        }
        self.keep_use = false;
        self.use_down = true;
        if self.block_latched && g.flag(Flag::SwordOut) {
            self.release_block(g); // an attack ends a toggled block
        }
        if self.on(S::BowAimToggle) && Self::bow_out(g) {
            self.keep_use = true;
            if self.aim_latched {
                self.aim_latched = false;
                if g.flag(Flag::BowAttack) {
                    return g.call(Cmd::Use, UP, x); // the second click shoots
                }
                g.call(Cmd::Use, UP, x); // the draw ended on its own (11 s, weapon switch): draw anew
            }
            self.aim_latched = true;
        }
        g.call(Cmd::Use, val, x)
    }

    fn leaning(g: &mut impl Game) -> bool {
        g.mode().is_some() && g.mode_field(ModeField::Leaning) != 0
    }

    /// Lean Toggle: a press leans until the next press of that key; from another lean the game leans the
    /// new way at once. The game ends a lean by itself too (it needs the player standing on the ground).
    fn lean(&mut self, g: &mut impl Game, i: usize, val: &str, x: i32) -> usize {
        let cmd = lean_cmd(i);
        let keep = self.keep_lean.get(i).copied().unwrap_or(false);
        let set_keep = |s: &mut Self, v: bool| {
            if let Some(k) = s.keep_lean.get_mut(i) {
                *k = v;
            }
        };
        if !pressed(val) {
            if keep {
                set_keep(self, false);
                return 0;
            }
            return g.call(cmd, val, x);
        }
        set_keep(self, false);
        if !self.on(S::LeanToggle) {
            return g.call(cmd, val, x);
        }
        set_keep(self, true);
        if self.lean_held.is_some() && !Self::leaning(g) {
            self.lean_held = None;
        }
        if self.lean_held == Some(i) {
            self.lean_held = None;
            return g.call(cmd, UP, x);
        }
        let r = g.call(cmd, val, x);
        self.lean_held = Self::leaning(g).then_some(i);
        r
    }

    fn release_lean(&mut self, g: &mut impl Game) {
        let held = self.lean_held.take();
        if let Some(i) = held.filter(|_| Self::leaning(g)) {
            g.call(lean_cmd(i), UP, 0); // else the game has ended it
        }
    }

    /// Whether the player creeps by the creep key (held or toggled), not by the Walk key.
    pub fn creeping(&self, g: &mut impl Game) -> bool {
        self.creep_on && g.flag(Flag::CreepHeld)
    }

    /// A save or a mission loaded: the game has made the player's mode anew, at no speed, but its creep
    /// flag and what the mod remembers of the keys are left from before, so the first creep press would
    /// end a creep that is not there. As if every key the mod follows were let go.
    fn new_player(&mut self, g: &mut impl Game) {
        if self.creep_on || self.walk_held {
            g.call(Cmd::Creep, UP, 0);
        }
        (self.creep_on, self.walk_held, self.run_held, self.use_down) = (false, false, false, false);
        (self.keep_block, self.keep_use, self.keep_creep, self.keep_lean) = (false, false, false, [false; 3]);
        (self.zoom_key, self.jump_key) = (false, false);
        self.lean_held = None; // the new mode does not lean
        (self.block_latched, self.aim_latched) = (false, false); // nor block or draw, with the weapon still out
        (self.forward_key, self.joy_forward) = (0.0, 0.0);
        // The game saves the camera's zoom but loads with the bow put away: made zoomed in, a save would stay
        // so until the next shot.
        if g.camera_zoom().is_some_and(|z| z > 1.0) {
            g.set_camera_zoom(1.0);
        }
    }

    /// Stands in for the two calls that make the player's mode: a load, a new mission.
    pub fn hook_make_mode(&mut self, g: &mut impl Game) {
        g.make_mode();
        self.modes_made = self.modes_made.wrapping_add(1);
    }

    /// Creep on or off. The Walk key is the game's creep too (it halves the run), and creeping then has
    /// the forward key walk, for half of that.
    fn set_creep(&mut self, g: &mut impl Game, on: bool, x: i32) -> usize {
        self.creep_on = on;
        let r = g.call(Cmd::Creep, if on || self.walk_held { DOWN } else { UP }, x);
        if self.tiers() == 2 {
            self.retier(g);
        }
        r
    }

    fn hook_creep(&mut self, g: &mut impl Game, val: &str, x: i32) -> usize {
        if !pressed(val) {
            if self.keep_creep {
                self.keep_creep = false;
                return 0;
            }
            return self.set_creep(g, false, x);
        }
        self.keep_creep = false;
        if self.on(S::CreepToggle) && g.mode().is_some() {
            self.keep_creep = true;
            if self.creeping(g) {
                return self.set_creep(g, false, x);
            }
        }
        self.set_creep(g, true, x)
    }

    /// The +mousefix_zoom command: zoom while held.
    pub fn zoom_command(&mut self, val: &str) {
        self.zoom_key = pressed(val);
    }

    /// Speed Tiers, Walk by Default (Thief 2): the forward key (+walkfast, forward 4, 11) walks (forward
    /// 2, 5.5), which also sets the game's walk flag, so +runon doubles it and +creepon halves it.
    /// Run by Default: the forward key runs, +runon is the Walk key (see set_creep), and creeping makes
    /// forward 4 a 2, so the creep key still gives 2.75.
    fn hook_forward(&mut self, g: &mut impl Game, val: &str, x: i32) -> usize {
        let tiers = self.tiers();
        self.forward_key = atof(val);
        let walk = self.forward_key == 4.0 && (tiers == 1 || (tiers == 2 && self.creeping(g)));
        g.call(Cmd::Forward, if walk { "2" } else { val }, x)
    }

    /// The stick gives speed -2 x its value (forward is < 0) and no walk flag, so neither the walk tier
    /// nor Run reach it: Walk by Default halves its forward instead, unless Run is held, and Run by
    /// Default halves it while creeping (the game halves it once more).
    fn hook_joyforward(&mut self, g: &mut impl Game, val: &str, x: i32) -> usize {
        let tiers = self.tiers();
        self.joy_forward = atof(val);
        let halve = if tiers == 1 { !self.run_held } else { tiers == 2 && self.creeping(g) };
        if self.joy_forward.partial_cmp(&0.0) != Some(core::cmp::Ordering::Less) || !halve {
            return g.call(Cmd::JoyForward, val, x);
        }
        let half = fmt_g(self.joy_forward / 2.0);
        g.call(Cmd::JoyForward, &half, x)
    }

    /// The tier changed: a held forward key (Run by Default; else the game does it) and the stick get
    /// their new speed at once, not at the next press or move.
    fn retier(&mut self, g: &mut impl Game) {
        if self.tiers() == 2 && self.forward_key == 4.0 {
            self.hook_forward(g, "4", 0);
        }
        if self.tiers() != 0 && self.joy_forward < 0.0 {
            let last = fmt_g(self.joy_forward);
            self.hook_joyforward(g, &last, 0);
        }
    }

    /// The Run / Walk key. The game has whichever of creep and run came first win while both are held:
    /// with Walk by Default, Run wins (the creep is let go and pressed again behind it).
    fn hook_runon(&mut self, g: &mut impl Game, val: &str, x: i32) -> usize {
        let down = pressed(val);
        self.run_held = down;
        if down && self.tiers() == 2 {
            self.walk_held = true;
            return self.set_creep(g, self.creep_on, x);
        }
        if self.walk_held {
            self.walk_held = false;
            return self.set_creep(g, self.creep_on, x);
        }
        let over = down && self.tiers() == 1 && self.creeping(g);
        if over {
            g.call(Cmd::Creep, UP, x);
        }
        let r = g.call(Cmd::RunOn, val, x);
        if over {
            g.call(Cmd::Creep, DOWN, x);
        }
        self.retier(g);
        r
    }

    /// Safe Detach: as crouch with crouch_unmount set (the game's crouch command does the same calls), and
    /// no grab for [`REGRAB_MS`], so falling along the rope or ladder does not catch it again at once.
    pub fn detach_command(&mut self, g: &mut impl Game, val: &str) {
        let player = g.player();
        // mode 7 and the lock: input off, as the game's movement commands check
        if !pressed(val) || player == 0 || (g.mode().is_some() && g.mode_number() == 7) || g.flag(Flag::InputLock) {
            return;
        }
        g.climb_state();
        if !g.flag(Flag::Climbing) {
            return;
        }
        let until = g.now_ticks() + self.idle_ticks * REGRAB_MS / 1000;
        g.block_grab(player, until);
        g.climb_break(player);
        g.log("safe detach from a rope or ladder");
    }

    fn key_command(g: &mut impl Game, key: &str) -> Option<String> {
        g.binder_run(&format!("bind {key}")).filter(|c| !c.is_empty())
    }

    /// Default keys of the mod's commands, free in the game's own bindings. They are what Reset Bind and
    /// Reset All Binds give, and the first time the mod runs (default_keys_set) it binds each one whose
    /// command has no key and whose key does nothing. The game writes user.bnd, with the keys, when it
    /// quits or the options close, so that it ran is saved only at the game's quit (keys_unsaved):
    /// after a crash the next start binds them again (where still free), not never.
    pub fn set_default_keys(&mut self, g: &mut impl Game) {
        let context = g.binder_context();
        g.set_binder_context(1);
        for (key, cmd) in DEFAULT_KEYS {
            g.binder_run(&format!("binddef {key} {cmd}"));
            if self.on(S::KeysSet) {
                continue;
            }
            let has = g.binder_first_key(cmd);
            let used = Self::key_command(g, key);
            if has.is_empty() && used.is_none() {
                g.binder_run(&format!("bind {key} {cmd}"));
            }
            let what = match (&has, &used) {
                (h, _) if !h.is_empty() => format!("has a key, {h}"),
                (_, Some(u)) => format!("taken by {u}"),
                _ => "bound".into(),
            };
            g.log(&format!("default key {key} for {cmd}: {what}"));
        }
        g.set_binder_context(context);
        if !self.on(S::KeysSet) {
            if let Some(v) = S::KeysSet.validate(1.0) {
                self.settings.set(v);
            }
            self.keys_unsaved = true; // saved as 0 until the quit
        }
    }

    /// Replaces the engine's call that sets up input (command tables, then user.bnd): registers the mod's
    /// commands first. The engine copies the command tables here, hooked ones included.
    pub fn hook_setup_input(&mut self, g: &mut impl Game) {
        let binder = g.binder();
        self.commands_set_up = true;
        if binder {
            g.binder_add_commands();
        } else {
            g.log("input binder not found: no +mousefix_zoom and +mousefix_detach commands");
        }
        g.setup_input();
        if binder {
            self.set_default_keys(g);
        }
    }

    /// From the binder's key capture: whether it is to ignore `key` and wait on. The game gives a key to
    /// the new action and silently takes it from the old one: here a key another action uses shows that
    /// action in the row, and only a second press takes it. Another key or Escape works as usual.
    pub fn capture_key(&mut self, g: &mut impl Game, key: &str, modifiers: &mut u32) -> bool {
        let row = g.bind_row();
        let Some(row) = row.filter(|r| r.filter == 2) else { return false };
        if !g.binder() {
            return false;
        }
        let started = g.bind_started();
        if self.asked_in != started {
            self.asked.clear();
            self.let_go.clear();
        }
        let held = format!("+{}", cut(key, 8));
        let modifier = if bare_modifier(key) { self.let_go.find(&held) } else { None };
        if key.is_empty() || modifier.is_some() {
            if let Some(p) = modifier {
                self.let_go.replace_range(p..=p, " "); // the modifier of the key asked about, let go
            }
            *modifiers = 0;
            return true;
        }
        let used = Self::key_command(g, key);
        let Some(used) = used.filter(|u| *u != row.command) else { return false };
        let again = self.asked == key;
        let now = g.now_ticks();
        if again && now - self.asked_at >= self.idle_ticks * CONFIRM_MS / 1000 {
            g.log(&format!("key {key}: from {used} to {}", row.command));
            return false;
        }
        if bare_modifier(key) {
            *modifiers = 0;
        }
        cut(key, 127).clone_into(&mut self.let_go);
        if again {
            return true;
        }
        cut(key, 127).clone_into(&mut self.asked);
        self.asked_in = started;
        self.asked_at = now;
        let who = menu::action_label(self.binds_page.as_deref(), &used);
        let text = format!("{who} uses this key: press it again to replace");
        g.redraw_row(cut(&text, 159)); // the capture's end draws all rows with their own labels
        true
    }

    /// Replaces the bow zoom update, which a bow attack calls each frame (`active`: drawing or held;
    /// `pull`: how far) and the bow code until the zoom has worn off. Options > Game > Bow Zoom still
    /// starts the zoom after the set delay, the +mousefix_zoom key at once while held, either way only
    /// with the bow fully drawn, at the stock 1.5 per second up to the set maximum; it falls 3.5 per second.
    pub fn bow_zoom(&mut self, g: &mut impl Game, active: bool, pull: f32) {
        let drawn = active && g.head_speed() == BOW_PULL_SPEED; // the 'bowpull' hold: arm time counts it
        self.bow_pull = if active { pull } else { -1.0 }; // pull: min(1, arm time / full draw time)
        if g.camera_zoom().is_none() {
            return;
        }
        let t = g.float(FloatVar::ArmTime);
        if drawn && ((g.flag(Flag::BowZoomOn) && f64::from(t) > self.settings.get(S::ZoomDelay)) || self.zoom_key) {
            if !self.zooming || t < self.zoom_since {
                // t < since: a zoom cut off by a load or weapon switch
                self.zooming = true;
                let z = g.float(FloatVar::BowZoom);
                self.zoom_from = if z > 1.0 { z } else { 1.0 };
                self.zoom_since = t;
            }
            g.set_float(FloatVar::ZoomOutStart, 0.0); // the next zoom-out starts from wherever this ends
            let mut z = self.zoom_from + (t - self.zoom_since) * 1.5;
            if f64::from(z) > self.settings.get(S::ZoomMax) {
                z = f64_to_f32(self.settings.get(S::ZoomMax));
            }
            if z < 1.0 {
                z = 1.0;
            }
            g.set_float(FloatVar::BowZoom, z);
            g.set_camera_zoom(z);
            return;
        }
        self.zooming = false;
        let mut z = g.float(FloatVar::BowZoom);
        if z > 1.0 {
            let now = g.now_ms();
            if g.float(FloatVar::ZoomOutStart) == 0.0 {
                g.set_float(FloatVar::ZoomOutStart, u32_to_f32(now | 1)); // nonzero: the game's "zooming out"
                g.set_float(FloatVar::ZoomOutFrom, z);
                self.zoom_out_ms = now; // the game's float copy loses ms after 4.6 h
            } else {
                z = g.float(FloatVar::ZoomOutFrom) - u32_to_f32(now.wrapping_sub(self.zoom_out_ms)) * 0.0035;
                g.set_float(FloatVar::BowZoom, z);
            }
            if f64::from(z) < 1.04 {
                g.set_float(FloatVar::BowZoom, 1.0);
                g.set_camera_zoom(1.0);
                g.set_float(FloatVar::ZoomOutStart, 0.0);
                return;
            }
        }
        g.set_camera_zoom(z);
    }

    /// The draw the bow zoom was last given (0 to 1), -1 with no bow attack.
    #[must_use]
    pub fn bow_pull(&self) -> f32 {
        self.bow_pull
    }

    /// A frame's turn: with the bow drawn (divided by 4) the turn becomes Bow Aim Sensitivity x normal; a
    /// sword swing or block (divided by 2) turns at normal speed if its slowdown is off. With Bow Zoom
    /// Sens Scaling the turn is divided by the zoom (it multiplies the focal length): the same mouse
    /// motion moves the same distance on screen, zoomed or not (0% monitor distance match).
    pub fn turn(&mut self, yaw: f32, pitch: f32, speed: i32, cam: Option<f32>) -> turn::Out {
        let mut k = if speed == BOW_PULL_SPEED {
            f64::from(turn::FULL_SPEED / BOW_PULL_SPEED) * self.settings.get(S::BowAim)
        } else if speed == SWORD_SPEED && self.options && !self.on(S::SwordSlowdown) {
            f64::from(turn::FULL_SPEED / SWORD_SPEED)
        } else {
            1.0
        };
        if let Some(c) = cam.filter(|&c| self.options && self.on(S::ZoomSens) && c > 1.0) {
            k /= f64::from(c);
        }
        self.turn.units(yaw, pitch, k)
    }

    /// What the toggles hold now, for the HUD's Toggle Indicators (mousefix_toggle_state, bits): 1 creep,
    /// 2 lean left, 4 lean right, 8 lean forward, 16 block, 32 bow aim.
    fn tell_toggles(&mut self, g: &mut impl Game) {
        let mode = g.mode().is_some();
        let lean = self.lean_held.filter(|_| mode && g.mode_field(ModeField::Leaning) != 0);
        let creep = self.on(S::CreepToggle)
            && mode
            && g.mode_field(ModeField::Slow) != 0
            && g.mode_field(ModeField::Fast) == 0
            && self.creeping(g);
        let s = i32::from(creep)
            | lean.map_or(0, |l| 2 << l)
            | i32::from(self.block_latched) << 4
            | i32::from(self.aim_latched) << 5;
        if self.scripts_told && s != self.told_toggles {
            g.config_set("mousefix_toggle_state", i64::from(s));
            self.told_toggles = s;
        }
    }

    /// The Bow Draw Indicator: mousefix_bow_draw_pct (0 to 100) and mousefix_bow_draw_state: 0 no draw,
    /// 1 drawing (a release would not shoot yet), 2 a release shoots, 3 fully drawn.
    fn tell_bow(&mut self, g: &mut impl Game) {
        let pull = if g.flag(Flag::BowAttack) { self.bow_pull } else { -1.0 }; // no zoom call once put away
        let state = if pull < 0.0 { 0 } else if pull >= 1.0 { 3 } else if pull > BOW_READY { 2 } else { 1 };
        let pct = if pull < 0.0 { 0 } else { lroundf(pull * 100.0) };
        if !self.scripts_told || !self.on(S::ChBowDraw) {
            return;
        }
        if pct != self.told_pct {
            self.told_pct = pct;
            g.config_set("mousefix_bow_draw_pct", i64::from(pct));
        }
        if state != self.told_state {
            self.told_state = state;
            g.config_set("mousefix_bow_draw_state", i64::from(state));
        }
    }

    /// Each frame, from the mouse poll (menus included).
    pub fn options_frame(&mut self, g: &mut impl Game) {
        if !self.options {
            return;
        }
        if self.block_latched && !g.flag(Flag::SwordOut) {
            self.release_block(g); // the sword went away blocking: no block waits for its return
        }
        if self.aim_latched && !Self::bow_out(g) {
            // the bow went away drawn (weapon switch, death, load)
            (self.aim_latched, self.keep_use) = (false, false);
            if !self.use_down {
                g.call(Cmd::Use, UP, 0); // the release the toggle kept
            }
        }
        let (mode, player) = (g.mode(), g.player());
        if mode.is_some() && player != 0 && (mode != self.known_mode || self.modes_made != self.known_made) {
            if self.known_mode.is_some() {
                g.log(&format!("player mode made anew{}: held keys and toggles let go",
                               if mode == self.known_mode { " at the old address" } else { "" }));
            }
            self.known_mode = mode;
            self.known_made = self.modes_made;
            self.new_player(g);
        }
        self.tell_toggles(g);
        self.tell_bow(g);
        if !self.on(S::Bhop) || !self.jump_key || mode.is_none() || player == 0 {
            self.airborne = false;
            return;
        }
        if !g.on_ground(player) {
            self.airborne = true;
            return;
        }
        if self.airborne {
            self.airborne = false;
            let flat = !self.on(S::BhopMantle);
            g.hop(flat); // landed with jump held: jump again
            if flat && g.mode().is_some() {
                g.set_mode_field(ModeField::Jump, 0); // jump is not held as far as mantling goes
            }
            let t = g.now_ticks();
            g.debug(&format!("J {t}"));
        }
    }

    fn tell_script(&self, g: &mut impl Game, s: S) {
        if let Some(name) = s.meta().script.filter(|_| self.scripts_told) {
            g.config_set(name, lround(self.settings.get(s)));
        }
    }

    /// Hands every setting to the HUD script, once config is up.
    pub fn tell_scripts(&mut self, g: &mut impl Game) {
        self.scripts_told = true;
        for s in S::ALL {
            self.tell_script(g, s);
        }
    }

    fn set_save_due(&mut self, g: &mut impl Game, due: i64) {
        self.save_due = due;
        g.cfg_pending((due != 0).then_some(self.cfg_text.as_str()));
    }

    fn format_settings(&mut self, g: &mut impl Game) {
        self.cfg_text = self.settings.to_cfg(self.keys_unsaved);
        if self.save_due != 0 {
            g.cfg_pending(Some(&self.cfg_text));
        }
    }

    /// When thief_mousefix.cfg is to be written (0: not).
    #[must_use]
    pub fn save_due(&self) -> i64 {
        self.save_due
    }

    /// Whether default_keys_set is 1 but the cfg gets 0 until the game quits.
    #[must_use]
    pub fn keys_unsaved(&self) -> bool {
        self.keys_unsaved
    }

    /// For tests: forgets that the default keys wait for the quit (a new start).
    pub fn restart(&mut self) {
        self.keys_unsaved = false;
    }

    fn apply_setting(&mut self, g: &mut impl Game, v: Value) {
        let s = v.setting();
        if self.settings.get(s) == v.get() {
            return; // a control reporting the value it was given
        }
        self.settings.set(v);
        let off = v.get() == 0.0;
        if s == S::BlockToggle && off && self.block_latched {
            self.release_block(g); // the toggle's block would wait for a press the game now passes on
        }
        if s == S::BowAimToggle && off && self.aim_latched {
            self.aim_latched = false;
            g.call(Cmd::Use, UP, 0); // the release the toggle kept
        }
        if s == S::CreepToggle && off && self.creep_on {
            self.set_creep(g, false, 0);
        }
        if s == S::LeanToggle && off && self.lean_held.is_some() {
            self.release_lean(g);
        }
        self.tell_script(g, s);
        g.log(&format!("{} {}", s.meta().key, fmt_g(v.get())));
        self.format_settings(g);
        let due = g.now_ticks() + self.idle_ticks / 2;
        self.set_save_due(g, due);
    }

    /// key=value from the menu: used from the next frame on, and saved soon after. reset=1 is Reset to
    /// Defaults: every Mod Settings value; bow_aim_sensitivity is on the Controls page and stays.
    pub fn menu_setting(&mut self, g: &mut impl Game, text: &str) {
        match parse_menu(text) {
            MenuChange::Reset => {
                for s in S::ALL.into_iter().filter(|&s| s != S::BowAim && s != S::KeysSet) {
                    if let Some(v) = s.validate(s.meta().default) {
                        self.apply_setting(g, v);
                    }
                }
                g.log("Mod Settings reset to defaults");
                self.format_settings(g);
                let due = g.now_ticks() + self.idle_ticks / 2;
                self.set_save_due(g, due);
            }
            MenuChange::Set(v) => self.apply_setting(g, v),
            MenuChange::Ignored => g.log(&format!("menu setting ignored: \"{}\"", cut(text, 40))),
        }
    }

    /// Each frame: writes thief_mousefix.cfg 0.5 s after the last change, so a dragged slider is one
    /// write, and leaving the menu by any way loses nothing. A quit sooner than that writes it in
    /// [`State::hook_sdl_quit`], or failing that at process exit (the pending text).
    pub fn save_when_due(&mut self, g: &mut impl Game, t: i64) {
        if self.save_due == 0 || t < self.save_due {
            return;
        }
        self.set_save_due(g, 0);
        let ok = g.write_cfg(&self.cfg_text);
        g.log(if ok { "settings saved" } else { "settings not saved: could not write thief_mousefix.cfg" });
    }

    /// The game's normal quit (SDL_Quit), before it goes on.
    pub fn hook_sdl_quit(&mut self, g: &mut impl Game) {
        if self.keys_unsaved {
            // the game has written user.bnd by now, its default keys with it
            self.keys_unsaved = false;
            self.format_settings(g);
            if self.save_due == 0 {
                let now = g.now_ticks();
                self.set_save_due(g, now);
            }
        }
        let due = self.save_due;
        self.save_when_due(g, due);
    }

    /// Reads thief_mousefix.cfg's text (`None`: there is none) and logs what it took.
    pub fn load_settings(&mut self, g: &mut impl Game, text: Option<&str>) {
        for line in text.map(|t| self.settings.load_cfg(t)).unwrap_or_default() {
            g.log(&line);
        }
        g.log(&format!("settings ({}): {}", if text.is_some() { "thief_mousefix.cfg" } else { "defaults, no thief_mousefix.cfg" },
                       self.settings.summary()));
    }

    /// A menu document the game opens (`path` as the menu asked for it): a change, a page of the mod's,
    /// or a stock one.
    pub fn route(&mut self, g: &mut impl Game, path: &[u8]) -> Route {
        if self.options && !self.scripts_told {
            self.tell_scripts(g); // config is up by the first menu
        }
        if let Some(text) = path.strip_prefix(SETTING_DOC.as_bytes()).filter(|t| !t.is_empty()) {
            self.menu_setting(g, &String::from_utf8_lossy(text));
            return Route::Handled;
        }
        let ends_with = |name: &str| {
            path.len() >= name.len() && path.get(path.len() - name.len()..).is_some_and(|t| t.eq_ignore_ascii_case(name.as_bytes()))
        };
        match Page::ALL.into_iter().find(|p| self.options && ends_with(p.name())) {
            Some(p) => Route::Page(p),
            None => Route::Stock,
        }
    }

    /// A page of the mod's, as it is now.
    #[must_use]
    pub fn page(&self, p: Page) -> String {
        p.build(&self.settings, self.commands_set_up)
    }

    /// A stock menu document with the mod's rows, and how many; `None` if it has none.
    pub fn edit_menu(&mut self, doc: &[u8]) -> Option<(Vec<u8>, i32)> {
        let ctx = EditCtx { bow_aim: self.settings.get(S::BowAim), options: self.options, commands: self.commands_set_up };
        let (page, rows) = menu::edit(doc, ctx)?;
        if menu::is_binds_page(&page) {
            self.binds_page = Some(page.clone());
        }
        Some((page, rows))
    }

    /// The Keyboard Bindings page as last served.
    #[must_use]
    pub fn binds_page(&self) -> Option<&[u8]> {
        self.binds_page.as_deref()
    }

    /// Forgets the Keyboard Bindings page (as without the dxgi.dll start, where it is never edited).
    pub fn forget_binds_page(&mut self) {
        self.binds_page = None;
    }

    /// Test views of the toggles' state.
    #[must_use]
    pub fn latched(&self) -> Latched {
        Latched {
            block: self.block_latched,
            aim: self.aim_latched,
            lean: self.lean_held,
            keep_use: self.keep_use,
            keep_block: self.keep_block,
            keep_creep: self.keep_creep,
            keep_lean: self.keep_lean,
            use_down: self.use_down,
            creep_on: self.creep_on,
            walk_held: self.walk_held,
            run_held: self.run_held,
            jump_key: self.jump_key,
            zoom_key: self.zoom_key,
            forward_key: self.forward_key,
            joy_forward: self.joy_forward,
        }
    }

    /// For tests: sets what a test needs held.
    pub fn hold(&mut self, zoom_key: bool, keep_block: bool, keep_lean_right: bool) {
        self.zoom_key = zoom_key;
        self.keep_block = keep_block;
        if let Some(k) = self.keep_lean.get_mut(1) {
            *k = keep_lean_right;
        }
    }

    /// For tests: drops the turn's remainder.
    pub fn reset_turn(&mut self) {
        self.turn = Turn::default();
    }
}

/// What the toggles hold, for tests.
#[derive(Clone, Copy, Debug, PartialEq)]
#[allow(clippy::struct_excessive_bools, missing_docs)]
pub struct Latched {
    pub block: bool,
    pub aim: bool,
    pub lean: Option<usize>,
    pub keep_use: bool,
    pub keep_block: bool,
    pub keep_creep: bool,
    pub keep_lean: [bool; 3],
    pub use_down: bool,
    pub creep_on: bool,
    pub walk_held: bool,
    pub run_held: bool,
    pub jump_key: bool,
    pub zoom_key: bool,
    pub forward_key: f64,
    pub joy_forward: f64,
}
