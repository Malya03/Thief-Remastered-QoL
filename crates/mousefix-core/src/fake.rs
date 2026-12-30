// SPDX-License-Identifier: MPL-2.0
//! A fake [`Game`] for the self-checks (tests/scenarios.rs, crates/mftest): command handlers that record
//! their calls, a player mode, a Bow service, an input binder and a key binding row, as test/mftest.c
//! had them in 3.x.
#![allow(missing_docs, clippy::missing_panics_doc)]

use crate::cfmt::atof;
use crate::gameplay::{BindRow, Cmd, Flag, FloatVar, Game, ModeField};

/// The fake game; every field is the test's to set.
#[derive(Clone, Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct FakeGame {
    /// "who:value " per call, as mftest.c's EXPECT read them.
    pub calls: String,
    /// The player's modes; `mode` is the current one's index.
    pub modes: Vec<[u8; 0x60]>,
    pub mode: Option<usize>,
    pub player: i32,
    pub ground: bool,
    pub abort_calls: u32,
    pub equipped: bool,
    pub bow_service: bool,
    pub bow_attack: bool,
    pub sword_out: bool,
    pub blocking: bool,
    pub block_queued: bool,
    pub bow_zoom_on: bool,
    pub input_lock: bool,
    pub climbing: bool,
    /// Whether the last hop could grab a ledge.
    pub hop_mantles: bool,
    /// block_grab's object and tick.
    pub no_grab: (i32, i64),
    pub creep_held: bool,
    pub head_speed: i32,
    pub cam: Option<f32>,
    pub bow_zoom: f32,
    pub arm_time: f32,
    pub zoom_out_start: f32,
    pub zoom_out_from: f32,
    pub now_ms: u32,
    pub ticks: i64,
    /// The last config_set, "name 1 value".
    pub config_log: String,
    pub log: Vec<String>,
    pub has_binder: bool,
    /// key, command, default command.
    pub bound: Vec<(String, String, String)>,
    pub context: i32,
    pub order: u32,
    pub added_at: u32,
    pub set_up_at: u32,
    pub row: Option<BindRow>,
    pub row_label: String,
    pub started: f64,
    pub shown: String,
    /// thief_mousefix.cfg.
    pub file: Option<String>,
    pub pending: Option<String>,
    pub writes: u32,
}

impl FakeGame {
    /// A game in a mission: player 5, mode 0, the Bow service there, full head speed, a camera.
    #[must_use]
    pub fn new() -> FakeGame {
        FakeGame {
            modes: vec![[0; 0x60]],
            mode: Some(0),
            player: 5,
            equipped: true,
            bow_service: true,
            head_speed: 0x6000,
            cam: Some(1.0),
            bow_zoom: 1.0,
            has_binder: true,
            ..FakeGame::default()
        }
    }

    fn rec(&mut self, who: &str, val: &str) {
        self.calls.push_str(&format!("{who}:{val} "));
    }

    /// The calls since the last take.
    pub fn take(&mut self) -> String {
        std::mem::take(&mut self.calls)
    }

    fn offset(f: ModeField) -> usize {
        match f {
            ModeField::Jump => 0x4b,
            ModeField::Slow => 0x4c,
            ModeField::Fast => 0x4d,
            ModeField::Leaning => 0x4e,
        }
    }

    /// The current mode's byte.
    #[must_use]
    pub fn byte(&self, f: ModeField) -> u8 {
        self.mode.and_then(|m| self.modes.get(m)).and_then(|m| m.get(Self::offset(f))).copied().unwrap_or(0)
    }

    /// Sets the current mode's byte.
    pub fn set_byte(&mut self, f: ModeField, v: u8) {
        if let Some(b) = self.mode.and_then(|m| self.modes.get_mut(m)).and_then(|m| m.get_mut(Self::offset(f))) {
            *b = v;
        }
    }

    /// Sets the mode number (+0x24).
    pub fn set_mode_number(&mut self, n: i32) {
        if let Some(m) = self.mode.and_then(|m| self.modes.get_mut(m)) {
            for (d, s) in m.iter_mut().skip(0x24).zip(n.to_le_bytes()) {
                *d = s;
            }
        }
    }

    fn index(&mut self, key: &str) -> usize {
        if let Some(i) = self.bound.iter().position(|b| b.0 == key) {
            return i;
        }
        self.bound.push((key.into(), String::new(), String::new()));
        self.bound.len() - 1
    }

    /// Binds `key` to `cmd` ("" clears it), as user.bnd or the player would.
    pub fn binder_run_bind(&mut self, key: &str, cmd: &str) {
        let i = self.index(key);
        if let Some(b) = self.bound.get_mut(i) {
            cmd.clone_into(&mut b.1);
        }
    }

    /// What `key` is bound to, as the binder's "bind key" gives it.
    pub fn bound_to(&mut self, key: &str) -> String {
        let i = self.index(key);
        self.bound.get(i).map(|b| b.1.clone()).unwrap_or_default()
    }
}

impl Game for FakeGame {
    fn call(&mut self, cmd: Cmd, val: &str, _x: i32) -> usize {
        let who = match cmd {
            Cmd::Block => "block",
            Cmd::Use => "use",
            Cmd::Jump => "jump",
            Cmd::LeanLeft => "left",
            Cmd::LeanRight => "right",
            Cmd::LeanForward => "forward",
            Cmd::Creep => "creep",
            Cmd::Forward => "fwd",
            Cmd::JoyForward => "joy",
            Cmd::RunOn => "run",
        };
        self.rec(who, val);
        let on = u8::from(atof(val) != 0.0);
        match cmd {
            Cmd::LeanLeft | Cmd::LeanRight | Cmd::LeanForward => self.set_byte(ModeField::Leaning, on), // any release ends it
            Cmd::Creep => {
                self.set_byte(ModeField::Slow, on);
                self.creep_held = on != 0;
            }
            _ => {}
        }
        0
    }
    fn hop(&mut self, flat: bool) {
        self.call(Cmd::Jump, "1.0", 1);
        self.hop_mantles = !flat;
    }
    fn flag(&mut self, f: Flag) -> bool {
        match f {
            Flag::BowAttack => self.bow_attack,
            Flag::SwordOut => self.sword_out,
            Flag::Blocking => self.blocking,
            Flag::BlockQueued => self.block_queued,
            Flag::BowZoomOn => self.bow_zoom_on,
            Flag::InputLock => self.input_lock,
            Flag::Climbing => self.climbing,
            Flag::CreepHeld => self.creep_held,
        }
    }
    fn player(&mut self) -> i32 {
        self.player
    }
    fn mode(&mut self) -> Option<usize> {
        self.mode.map(|m| 0x1000 + 0x100 * m)
    }
    fn mode_field(&mut self, f: ModeField) -> u8 {
        self.byte(f)
    }
    fn set_mode_field(&mut self, f: ModeField, v: u8) {
        self.set_byte(f, v);
    }
    fn mode_number(&mut self) -> i32 {
        let m = self.mode.and_then(|m| self.modes.get(m));
        m.map_or(0, |m| i32::from_le_bytes([m[0x24], m[0x25], m[0x26], m[0x27]]))
    }
    fn bow_equipped(&mut self) -> Option<bool> {
        self.bow_service.then_some(self.equipped)
    }
    fn bow_abort(&mut self) -> i32 {
        self.abort_calls += 1;
        self.bow_attack = false;
        1
    }
    fn climb_state(&mut self) {
        self.rec("state", "-");
    }
    fn climb_break(&mut self, obj: i32) {
        self.rec("break", &format!("{obj},0,0"));
    }
    fn block_grab(&mut self, obj: i32, until: i64) {
        self.no_grab = (obj, until);
    }
    fn on_ground(&mut self, obj: i32) -> bool {
        assert_eq!(obj, 5);
        self.ground
    }
    fn config_set(&mut self, name: &str, value: i64) {
        self.config_log = format!("{name} 1 {value}");
    }
    fn now_ticks(&mut self) -> i64 {
        self.ticks
    }
    fn log(&mut self, line: &str) {
        self.log.push(line.into());
    }
    fn head_speed(&mut self) -> i32 {
        self.head_speed
    }
    fn camera_zoom(&mut self) -> Option<f32> {
        self.cam
    }
    fn set_camera_zoom(&mut self, z: f32) {
        if let Some(c) = self.cam.as_mut() {
            *c = z;
        }
    }
    fn float(&mut self, v: FloatVar) -> f32 {
        match v {
            FloatVar::BowZoom => self.bow_zoom,
            FloatVar::ArmTime => self.arm_time,
            FloatVar::ZoomOutStart => self.zoom_out_start,
            FloatVar::ZoomOutFrom => self.zoom_out_from,
        }
    }
    fn set_float(&mut self, v: FloatVar, x: f32) {
        *match v {
            FloatVar::BowZoom => &mut self.bow_zoom,
            FloatVar::ArmTime => &mut self.arm_time,
            FloatVar::ZoomOutStart => &mut self.zoom_out_start,
            FloatVar::ZoomOutFrom => &mut self.zoom_out_from,
        } = x;
    }
    fn now_ms(&mut self) -> u32 {
        self.now_ms
    }
    fn binder(&mut self) -> bool {
        self.has_binder
    }
    fn binder_run(&mut self, line: &str) -> Option<String> {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["binddef", key, cmd] => {
                let i = self.index(key);
                if let Some(b) = self.bound.get_mut(i) {
                    (*cmd).clone_into(&mut b.2);
                }
                None
            }
            ["bind", key, cmd] => {
                let i = self.index(key);
                if let Some(b) = self.bound.get_mut(i) {
                    (*cmd).clone_into(&mut b.1);
                }
                None
            }
            ["bind", key] => Some(self.bound_to(key)),
            _ => None,
        }
    }
    fn binder_context(&mut self) -> i32 {
        self.context
    }
    fn set_binder_context(&mut self, c: i32) {
        self.context = c;
    }
    fn binder_first_key(&mut self, cmd: &str) -> String {
        self.bound.iter().rev().find(|b| b.1 == cmd).map(|b| b.0.clone()).unwrap_or_default()
    }
    fn binder_add_commands(&mut self) {
        self.order += 1;
        self.added_at = self.order;
    }
    fn setup_input(&mut self) {
        self.order += 1;
        self.set_up_at = self.order;
        self.binder_run("bind g +use_item"); // user.bnd
    }
    fn make_mode(&mut self) {
        self.rec("make", "-");
    }
    fn bind_row(&mut self) -> Option<BindRow> {
        self.row.clone()
    }
    fn bind_started(&mut self) -> f64 {
        self.started
    }
    fn redraw_row(&mut self, label: &str) {
        label.clone_into(&mut self.shown);
    }
    fn write_cfg(&mut self, text: &str) -> bool {
        self.writes += 1;
        self.file = Some(text.into());
        true
    }
    fn cfg_pending(&mut self, text: Option<&str>) {
        self.pending = text.map(str::to_owned);
    }
}
