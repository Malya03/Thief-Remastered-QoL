// SPDX-License-Identifier: MPL-2.0
//! The self-check test/mftest.c had in 3.x, against the fake game: settings file and menu changes, turn
//! scale, bow zoom and its sensitivity scaling, the bow draw state, command hooks (toggles, bow cancel,
//! speed tiers, safe detach, a load, a mode made at the old address), the bunny hop, the input set-up,
//! default keys and the key conflict warning. In the same order, with the same expectations.
// Test code: a failed check is a panic with its line.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]

use mousefix_core::fake::FakeGame;
use mousefix_core::gameplay::{BindRow, Cmd, ModeField, State};
use mousefix_core::menu::{self, MENU_HEAD};
use mousefix_core::settings::Setting as S;
use mousefix_core::turn::{BOW_PULL_SPEED, SWORD_SPEED};

fn set(st: &mut State, s: S, v: f64) {
    st.settings.set(s.validate(v).unwrap());
}

fn get(st: &State, s: S) -> f64 {
    st.settings.get(s)
}

fn press(st: &mut State, g: &mut FakeGame, cmd: Cmd, down: bool) {
    st.command(g, cmd, if down { "1.0" } else { "0" }, 0);
}

fn click(st: &mut State, g: &mut FakeGame, cmd: Cmd) {
    press(st, g, cmd, true);
    press(st, g, cmd, false);
}

fn call(st: &mut State, g: &mut FakeGame, cmd: Cmd, val: &str) {
    st.command(g, cmd, val, 0);
}

fn load(st: &mut State, g: &mut FakeGame) {
    let text = g.file.clone();
    st.load_settings(g, text.as_deref());
}

fn due(st: &mut State, g: &mut FakeGame) {
    let t = st.save_due();
    st.save_when_due(g, t);
}

#[track_caller]
fn expect(g: &mut FakeGame, want: &str) {
    assert_eq!(g.take(), want);
}

/// Without the gameplay options' mission state yet: no player, no Bow service (as mftest.c's zeroed
/// game image before its command hooks part).
fn fresh() -> (State, FakeGame) {
    let mut st = State::new(1000);
    st.options = true;
    let mut g = FakeGame::new();
    (g.mode, g.player, g.bow_service) = (None, 0, false);
    g.ticks = 10_000;
    (st, g)
}

#[test]
fn settings_file_and_menu_changes() {
    let (mut st, mut g) = fresh();
    // The 3.2 file, then menu changes, saved 0.5 s after the last one.
    g.file = Some("bow_aim_sensitivity 1\n".into());
    load(&mut st, &mut g);
    assert_eq!((get(&st, S::BowAim), get(&st, S::ZoomDelay), get(&st, S::BlockCancelsBow)), (1.0, 3.0, 1.0));
    for bad in ["block_toggle=2", "nokey=1", "bow_zoom_delay=abc", "bow_zoom_delay=", "=1", "bow_zoom_delay=3x",
                "crosshair_opacity=5", "bow_aim_sensitivity=nan", "x", "hud_position=2.5", "block_toggle=0.5",
                "crosshair_size=4.5"] {
        st.menu_setting(&mut g, bad);
    }
    assert_eq!(g.log.last().map(String::as_str), Some("menu setting ignored: \"crosshair_size=4.5\""));
    assert_eq!((get(&st, S::BlockToggle), get(&st, S::ZoomDelay), get(&st, S::ChOpacity), get(&st, S::HudPos),
                get(&st, S::ChSize)), (0.0, 3.0, 100.0, 0.0, 4.0));
    st.scripts_told = true;
    st.menu_setting(&mut g, "crosshair=2");
    assert_eq!(g.config_log, "mousefix_crosshair 1 2");
    st.menu_setting(&mut g, "bow_zoom_delay=1.25");
    st.menu_setting(&mut g, "block_toggle=1");
    let at = st.save_due();
    assert!(at != 0 && g.pending.is_some());
    st.save_when_due(&mut g, at - 1); // not yet: nothing written
    assert_eq!(g.file.as_deref(), Some("bow_aim_sensitivity 1\n"));
    st.save_when_due(&mut g, at);
    assert!(st.save_due() == 0 && g.pending.is_none());
    for (s, v) in [(S::BlockToggle, 0.0), (S::ZoomDelay, 3.0), (S::Crosshair, 0.0), (S::BowAim, 0.25)] {
        set(&mut st, s, v);
    }
    load(&mut st, &mut g);
    assert_eq!((get(&st, S::BlockToggle), get(&st, S::ZoomDelay), get(&st, S::Crosshair), get(&st, S::BowAim)),
               (1.0, 1.25, 2.0, 1.0));
    assert!(g.file.as_deref().unwrap().starts_with("bow_aim_sensitivity 1\n")); // 3.2 reads line 1
    // A quit inside the 0.5 s: SDL_Quit writes it, else process exit does (the pending text).
    st.menu_setting(&mut g, "creep_toggle=1");
    st.hook_sdl_quit(&mut g);
    assert!(st.save_due() == 0 && g.pending.is_none());
    st.menu_setting(&mut g, "creep_toggle=0");
    g.file = g.pending.take(); // DllMain at process exit
    set(&mut st, S::CreepToggle, 1.0);
    load(&mut st, &mut g);
    assert_eq!((get(&st, S::CreepToggle), get(&st, S::BlockToggle)), (0.0, 1.0));
    st.menu_setting(&mut g, "creep_toggle=1");
    st.hook_sdl_quit(&mut g);
    set(&mut st, S::CreepToggle, 0.0);
    load(&mut st, &mut g);
    assert_eq!(get(&st, S::CreepToggle), 1.0);
    st.menu_setting(&mut g, "creep_toggle=0");
    due(&mut st, &mut g);
    // Reset to Defaults: all but bow_aim_sensitivity (Controls page), and saved even with nothing changed.
    for c in ["bow_aim_sensitivity=0.5", "loot_tracker=1", "crosshair_size=9", "skip_intro_logos=0"] {
        st.menu_setting(&mut g, c);
    }
    set(&mut st, S::KeysSet, 1.0); // the keys were set once: a reset does not bring them back
    due(&mut st, &mut g);
    st.menu_setting(&mut g, "reset=1");
    assert!(st.save_due() != 0);
    assert_eq!((get(&st, S::BowAim), get(&st, S::Loot), get(&st, S::ChSize), get(&st, S::BlockToggle)), (0.5, 0.0, 4.0, 0.0));
    for s in S::ALL.into_iter().skip(1) {
        assert_eq!(get(&st, s), if s == S::KeysSet { 1.0 } else { s.meta().default }, "{s:?}");
    }
    assert_eq!((get(&st, S::SkipLogos), get(&st, S::SkipIntro)), (1.0, 1.0));
    due(&mut st, &mut g);
    st.menu_setting(&mut g, "reset=1");
    assert!(st.save_due() != 0);
    due(&mut st, &mut g);
    st.menu_setting(&mut g, "bow_aim_sensitivity=1");
    due(&mut st, &mut g);
    assert!(st.page(menu::Page::ModSettings).contains("mousefix.reset(element)") && MENU_HEAD.contains("reset=1"));
    for (s, v) in [(S::BlockToggle, 0.0), (S::ZoomDelay, 3.0), (S::Crosshair, 0.0)] {
        set(&mut st, s, v);
    }
    // A line too long for 3.x's buffer is skipped whole.
    g.file = Some(format!("crosshair_gap 1{}crosshair 3\ncrosshair_size 7\n", " ".repeat(200)));
    load(&mut st, &mut g);
    assert_eq!((get(&st, S::Crosshair), get(&st, S::ChSize), get(&st, S::ChGap)), (0.0, 7.0, 2.0));
    set(&mut st, S::ChSize, 4.0);
    // A 3.5 file: the 3.6 keys keep their defaults; a fractional choice is ignored.
    g.file = Some("bow_aim_sensitivity 1\nloot_tracker 1\nhud_position 2.5\nbow_zoom_max 2.75\n".into());
    load(&mut st, &mut g);
    assert_eq!((get(&st, S::Loot), get(&st, S::HudPos), get(&st, S::ZoomMax), get(&st, S::SpeedTiers),
                get(&st, S::HudScale), get(&st, S::Ghost), get(&st, S::ZoomSens)), (1.0, 0.0, 2.75, 0.0, 100.0, 0.0, 0.0));
}

#[test]
fn turn_zoom_and_draw() {
    let (mut st, mut g) = fresh();
    set(&mut st, S::BowAim, 1.0);
    let mut m = mousefix_core::mouse::Mouse::new(1000);
    let turn = |m: &mut mousefix_core::mouse::Mouse, st: &mut State, yaw: f32, pitch: f32, speed: i32, cam: Option<f32>| {
        let o = st.turn(yaw, pitch, speed, cam);
        m.turned(o.asked, speed);
        o.units
    };
    // Bow drawn (game / 4) becomes bow_aim x normal; sword (game / 2) normal if its slowdown is off.
    assert_eq!(turn(&mut m, &mut st, -180.0 * 10.0 / 4.0, 180.0 * 6.0 / 4.0, BOW_PULL_SPEED, None), [-10, 6]);
    assert_eq!(turn(&mut m, &mut st, -180.0 * 10.0 / 2.0, 0.0, SWORD_SPEED, None)[0], -5); // slowdown on: as the game
    set(&mut st, S::SwordSlowdown, 0.0);
    assert_eq!(turn(&mut m, &mut st, -180.0 * 10.0 / 2.0, 0.0, SWORD_SPEED, None)[0], -10);
    st.options = false; // never undone without the options
    assert_eq!(turn(&mut m, &mut st, -180.0 * 10.0 / 2.0, 0.0, SWORD_SPEED, None)[0], -5);
    st.options = true;
    assert_eq!(turn(&mut m, &mut st, -180.0 * 10.0, 0.0, 0x6000, None)[0], -10);
    assert_eq!((m.stats.bow, m.stats.sword, m.stats.slowed), (1, 3, 0));
    set(&mut st, S::SwordSlowdown, 1.0);

    // Bow zoom: stock 3 s then 1.5/s up to the max; the key zooms at once, also with Bow Zoom off.
    g.bow_zoom_on = true;
    g.head_speed = BOW_PULL_SPEED;
    g.arm_time = 2.9;
    st.bow_zoom(&mut g, true, 1.0);
    assert_eq!((g.cam, g.bow_zoom), (Some(1.0), 1.0));
    g.arm_time = 3.5;
    st.bow_zoom(&mut g, true, 1.0);
    g.arm_time = 4.0;
    st.bow_zoom(&mut g, true, 1.0);
    assert_eq!((g.cam, g.bow_zoom), (Some(1.75), 1.75));
    g.arm_time = 9.0;
    st.bow_zoom(&mut g, true, 1.0);
    assert_eq!(g.cam, Some(3.0));
    g.now_ms = 10_000;
    st.bow_zoom(&mut g, false, 0.0); // released: zoom-out starts
    assert_eq!((g.zoom_out_start, g.cam), (10_001.0, Some(3.0))); // odd: never 0, the "none" value
    g.now_ms = 10_100;
    st.bow_zoom(&mut g, false, 0.0);
    assert!((g.cam.unwrap() - 2.65).abs() < 1e-5);
    g.now_ms = 10_600;
    st.bow_zoom(&mut g, false, 0.0);
    assert_eq!((g.cam, g.bow_zoom, g.zoom_out_start), (Some(1.0), 1.0, 0.0));
    g.bow_zoom_on = false;
    g.arm_time = 0.5;
    st.zoom_command("1.0");
    st.bow_zoom(&mut g, true, 1.0);
    g.arm_time = 1.0;
    st.bow_zoom(&mut g, true, 1.0);
    assert_eq!(g.cam, Some(1.75));
    g.head_speed = 0x3000; // not fully drawn: no zoom from the key
    st.bow_zoom(&mut g, true, 1.0);
    assert_eq!(g.zoom_out_start, 10_601.0);
    // A zoom cut off (a load, a weapon switch) and a new draw at an earlier arm time: from 1, not below.
    g.head_speed = BOW_PULL_SPEED;
    g.arm_time = 5.0;
    st.bow_zoom(&mut g, true, 1.0);
    g.arm_time = 0.2;
    st.bow_zoom(&mut g, true, 1.0);
    assert!(g.cam.unwrap() >= 1.0 && g.cam.unwrap() <= 1.75);
    g.arm_time = 0.4;
    st.bow_zoom(&mut g, true, 1.0);
    assert!((g.cam.unwrap() - g.bow_zoom).abs() < 1e-6 && g.cam.unwrap() > 1.0);
    st.zoom_command("0");

    // Bow Zoom Sens Scaling: the turn divided by the zoom, also on top of Bow Aim Sensitivity.
    st.reset_turn();
    assert_eq!(turn(&mut m, &mut st, -180.0 * 10.0, 0.0, 0x6000, Some(2.0))[0], -10); // off
    set(&mut st, S::ZoomSens, 1.0);
    assert_eq!(turn(&mut m, &mut st, -180.0 * 10.0, 0.0, 0x6000, Some(2.0))[0], -5);
    set(&mut st, S::BowAim, 0.5);
    assert_eq!(turn(&mut m, &mut st, -180.0 * 40.0 / 4.0, 0.0, BOW_PULL_SPEED, Some(2.0))[0], -10); // 40 x 0.5 / 2
    assert_eq!(turn(&mut m, &mut st, -180.0 * 40.0 / 4.0, 0.0, BOW_PULL_SPEED, Some(1.0))[0], -20);
    st.options = false; // the camera is not read without the options
    assert_eq!(turn(&mut m, &mut st, -180.0 * 10.0, 0.0, BOW_PULL_SPEED, Some(2.0))[0], -20);
    st.options = true;
    set(&mut st, S::ZoomSens, 0.0);

    // Bow Draw Indicator: the draw bow_zoom gets, as a state the HUD script colors.
    st.scripts_told = true;
    g.head_speed = 0x6000;
    st.options_frame(&mut g);
    set(&mut st, S::ChBowDraw, 1.0);
    for (pull, attack, last) in [(0.1, true, "mousefix_bow_draw_state 1 1"), (0.15, true, "mousefix_bow_draw_pct 1 15"),
                                 (0.16, true, "mousefix_bow_draw_state 1 2"), (0.99, true, "mousefix_bow_draw_pct 1 99"),
                                 (1.0, true, "mousefix_bow_draw_state 1 3"), (1.0, false, "mousefix_bow_draw_state 1 0")] {
        g.bow_attack = attack;
        st.bow_zoom(&mut g, attack, pull);
        st.options_frame(&mut g);
        assert_eq!(g.config_log, last, "{pull}");
    }
    assert_eq!(st.bow_pull(), -1.0);
}

/// The mission part of mftest.c: a player, its mode, the Bow service.
fn mission() -> (State, FakeGame) {
    let (mut st, mut g) = fresh();
    st.scripts_told = true;
    (g.mode, g.player, g.bow_service) = (Some(0), 5, true);
    st.options_frame(&mut g); // a mission is on: the player's mode as it is from here
    expect(&mut g, "");
    (st, g)
}

#[test]
fn toggles_tiers_and_loads() {
    let (mut st, mut g) = mission();
    // Toggles off: everything passes through.
    for c in [Cmd::Block, Cmd::Use, Cmd::LeanLeft, Cmd::Creep] {
        click(&mut st, &mut g, c);
    }
    expect(&mut g, "block:1.0 block:0 use:1.0 use:0 left:1.0 left:0 creep:1.0 creep:0 ");
    for v in ["4", "0", "-4"] {
        call(&mut st, &mut g, Cmd::Forward, v);
    }
    expect(&mut g, "fwd:4 fwd:0 fwd:-4 ");

    // Thief 2 Speed Tiers: forward 4 (+walkfast) walks; walk, slow and back keep their values.
    set(&mut st, S::SpeedTiers, 1.0);
    for v in ["4", "0", "2", "1", "-4"] {
        call(&mut st, &mut g, Cmd::Forward, v);
    }
    expect(&mut g, "fwd:2 fwd:0 fwd:2 fwd:1 fwd:-4 ");
    // The stick (forward < 0): halved unless Run is held, and Run changes it at once.
    for v in ["-1", "-0.5", "0.8"] {
        call(&mut st, &mut g, Cmd::JoyForward, v);
    }
    expect(&mut g, "joy:-0.5 joy:-0.25 joy:0.8 ");
    call(&mut st, &mut g, Cmd::JoyForward, "-1");
    call(&mut st, &mut g, Cmd::RunOn, "1.0");
    call(&mut st, &mut g, Cmd::RunOn, "0");
    expect(&mut g, "joy:-0.5 run:1.0 joy:-1 run:0 joy:-0.5 ");
    call(&mut st, &mut g, Cmd::JoyForward, "0");
    call(&mut st, &mut g, Cmd::RunOn, "1.0");
    call(&mut st, &mut g, Cmd::RunOn, "0");
    expect(&mut g, "joy:0 run:1.0 run:0 ");
    set(&mut st, S::SpeedTiers, 0.0);
    call(&mut st, &mut g, Cmd::JoyForward, "-1");
    call(&mut st, &mut g, Cmd::RunOn, "1.0");
    call(&mut st, &mut g, Cmd::RunOn, "0");
    expect(&mut g, "joy:-1 run:1.0 run:0 ");
    call(&mut st, &mut g, Cmd::JoyForward, "0");
    g.take();

    // The creep key and Run together, Walk by Default: the game has the first one pressed win, so creep
    // is let go and pressed again behind Run. The indicator shows creep by the creep key only.
    set(&mut st, S::SpeedTiers, 1.0);
    set(&mut st, S::CreepToggle, 1.0);
    click(&mut st, &mut g, Cmd::Creep);
    st.options_frame(&mut g);
    assert_eq!(g.config_log, "mousefix_toggle_state 1 1");
    call(&mut st, &mut g, Cmd::RunOn, "1.0");
    g.set_byte(ModeField::Fast, 1); // the game: doubled
    st.options_frame(&mut g);
    assert_eq!(g.config_log, "mousefix_toggle_state 1 0");
    g.set_byte(ModeField::Fast, 0);
    call(&mut st, &mut g, Cmd::RunOn, "0");
    st.options_frame(&mut g);
    assert_eq!(g.config_log, "mousefix_toggle_state 1 1");
    click(&mut st, &mut g, Cmd::Creep);
    expect(&mut g, "creep:1.0 creep:0 run:1.0 creep:1.0 run:0 creep:0 ");

    // Run by Default: forward stays 4, the Run / Walk key is the game's creep, and the creep key also
    // makes forward 2. A held forward key and the stick follow at once.
    set(&mut st, S::SpeedTiers, 2.0);
    call(&mut st, &mut g, Cmd::Forward, "4");
    call(&mut st, &mut g, Cmd::RunOn, "1.0");
    assert_ne!(g.byte(ModeField::Slow), 0);
    st.options_frame(&mut g); // walking is not creeping
    assert_eq!(g.config_log, "mousefix_toggle_state 1 0");
    expect(&mut g, "fwd:4 creep:1.0 fwd:4 ");
    click(&mut st, &mut g, Cmd::Creep); // both: creep
    expect(&mut g, "creep:1.0 fwd:2 ");
    call(&mut st, &mut g, Cmd::RunOn, "0"); // Walk let go: the toggled creep stays
    expect(&mut g, "creep:1.0 fwd:2 ");
    click(&mut st, &mut g, Cmd::Creep);
    expect(&mut g, "creep:0 fwd:4 ");
    call(&mut st, &mut g, Cmd::Forward, "0");
    call(&mut st, &mut g, Cmd::RunOn, "1.0");
    set(&mut st, S::SpeedTiers, 0.0); // changed while Walk is held: its release still ends the walk
    call(&mut st, &mut g, Cmd::RunOn, "0");
    expect(&mut g, "fwd:0 creep:1.0 creep:0 ");
    set(&mut st, S::SpeedTiers, 2.0);
    call(&mut st, &mut g, Cmd::JoyForward, "-1");
    click(&mut st, &mut g, Cmd::Creep);
    click(&mut st, &mut g, Cmd::Creep);
    call(&mut st, &mut g, Cmd::JoyForward, "0");
    expect(&mut g, "joy:-1 creep:1.0 joy:-0.5 creep:0 joy:-1 joy:0 ");

    // A save loads with the creep toggled on and the Walk, forward and stick inputs held: the game makes
    // a new mode, at no speed. Nothing stays latched, and the next creep press creeps.
    call(&mut st, &mut g, Cmd::Forward, "4");
    call(&mut st, &mut g, Cmd::JoyForward, "-1");
    call(&mut st, &mut g, Cmd::RunOn, "1.0");
    click(&mut st, &mut g, Cmd::Creep);
    assert!(st.creeping(&mut g) && st.latched().walk_held);
    g.take();
    st.options_frame(&mut g); // the same mode: nothing
    expect(&mut g, "");
    g.modes.push([0; 0x60]);
    g.mode = Some(1);
    g.player = 0;
    st.options_frame(&mut g); // still loading
    assert!(st.creeping(&mut g));
    g.player = 5;
    st.options_frame(&mut g);
    expect(&mut g, "creep:0 ");
    let l = st.latched();
    assert!(!l.creep_on && !l.walk_held && !g.creep_held && l.forward_key == 0.0 && l.joy_forward == 0.0);
    call(&mut st, &mut g, Cmd::RunOn, "0"); // the Walk key let go after the load
    click(&mut st, &mut g, Cmd::Creep);
    expect(&mut g, "run:0 creep:1.0 "); // creeps, and starts no walk by itself
    assert!(st.creeping(&mut g));
    st.menu_setting(&mut g, "creep_toggle=0"); // turned off while creeping: lets go
    expect(&mut g, "creep:0 ");
    assert!(!st.latched().creep_on && !g.creep_held);
    g.mode = Some(0);
    st.options_frame(&mut g);
    expect(&mut g, "");

    // A load that makes the new mode where the old one was: the address tells nothing, the call that
    // makes it does, and every key the mod follows counts as let go.
    set(&mut st, S::CreepToggle, 1.0);
    call(&mut st, &mut g, Cmd::Forward, "4");
    call(&mut st, &mut g, Cmd::JoyForward, "-1");
    call(&mut st, &mut g, Cmd::RunOn, "1.0");
    click(&mut st, &mut g, Cmd::Creep);
    press(&mut st, &mut g, Cmd::Use, true);
    press(&mut st, &mut g, Cmd::Jump, true);
    st.hold(true, true, true);
    let l = st.latched();
    assert!(st.creeping(&mut g) && l.walk_held && l.run_held && l.use_down && l.jump_key);
    g.take();
    st.hook_make_mode(&mut g);
    expect(&mut g, "make:- ");
    st.options_frame(&mut g);
    expect(&mut g, "creep:0 ");
    let l = st.latched();
    assert!(!l.creep_on && !l.walk_held && !l.run_held && !l.use_down && !l.jump_key && !l.zoom_key && !l.keep_block
            && !l.keep_use && !l.keep_creep && !l.keep_lean[1] && l.lean.is_none() && l.forward_key == 0.0
            && l.joy_forward == 0.0);
    st.options_frame(&mut g); // told once
    expect(&mut g, "");
    press(&mut st, &mut g, Cmd::Use, false); // the keys' own releases still pass
    press(&mut st, &mut g, Cmd::Jump, false);
    click(&mut st, &mut g, Cmd::Creep);
    expect(&mut g, "use:0 jump:0 creep:1.0 "); // and the next creep press creeps
    assert!(g.log.iter().any(|l| l == "player mode made anew at the old address: held keys and toggles let go"));

    // Loaded with a toggled block or draw on, the weapon out before and after: the next press is a press.
    set(&mut st, S::BlockToggle, 1.0);
    set(&mut st, S::BowAimToggle, 1.0);
    g.sword_out = true;
    click(&mut st, &mut g, Cmd::Block);
    assert!(st.latched().block);
    st.hook_make_mode(&mut g);
    st.options_frame(&mut g);
    g.take();
    assert!(!st.latched().block);
    click(&mut st, &mut g, Cmd::Block);
    expect(&mut g, "block:1.0 ");
    g.sword_out = false;
    st.options_frame(&mut g);
    g.take();
    click(&mut st, &mut g, Cmd::Use);
    g.bow_attack = true;
    assert!(st.latched().aim);
    st.hook_make_mode(&mut g);
    st.options_frame(&mut g);
    g.take();
    assert!(!st.latched().aim);
    click(&mut st, &mut g, Cmd::Use);
    expect(&mut g, "use:1.0 ");
    g.cam = Some(3.0); // saved zoomed in
    st.hook_make_mode(&mut g);
    st.options_frame(&mut g);
    assert_eq!(g.cam, Some(1.0));
}

/// The Keyboard Bindings page as the mod serves it, enough of it for the rows' labels.
const BINDS: &str = "<head><link type=\"text/rcss\" href=\"rcss/binds.rcss\" /></head>\n\
<shock2_bind filter=\"kbm\" label=\"$bind:leanleft\" command=\"+leanleft\" />\n\
<shock2_bind filter=\"kbm\" label=\"$bind:use_item\" command=\"+use_item\" />\n";

#[test]
fn keys_setup_and_conflicts() {
    let (mut st, mut g) = mission();
    // Default keys: bound once, only where the command has no key and the key is free; binddef always.
    g.binder_run_bind("t", "+leanleft");
    g.binder_run_bind("h", "+mousefix_detach");
    set(&mut st, S::KeysSet, 0.0);
    st.set_default_keys(&mut g);
    assert_eq!((g.bound_to("f"), g.bound_to("g"), g.context), ("+runon".into(), String::new(), 0));
    assert!(g.bound_to("t") == "+leanleft" && get(&st, S::KeysSet) == 1.0 && st.keys_unsaved() && st.save_due() == 0);
    assert!(g.bound.iter().any(|b| b.0 == "g" && b.2 == "+mousefix_detach"));
    g.binder_run_bind("f", ""); // cleared by the player: stays so
    st.set_default_keys(&mut g);
    assert_eq!(g.bound_to("f"), "");
    // Another setting saved meanwhile, then a crash: the file has the keys as not set, so the next start
    // binds them again; a quit saves that they are.
    st.menu_setting(&mut g, "loot_tracker=1");
    due(&mut st, &mut g);
    st.restart();
    set(&mut st, S::KeysSet, 1.0); // the next start
    load(&mut st, &mut g);
    assert_eq!((get(&st, S::KeysSet), get(&st, S::Loot)), (0.0, 1.0));
    st.set_default_keys(&mut g);
    assert!(st.keys_unsaved() && st.save_due() == 0);
    st.hook_sdl_quit(&mut g);
    assert!(!st.keys_unsaved() && st.save_due() == 0);
    set(&mut st, S::KeysSet, 0.0);
    load(&mut st, &mut g);
    assert_eq!(get(&st, S::KeysSet), 1.0);
    st.menu_setting(&mut g, "loot_tracker=0");
    due(&mut st, &mut g);

    // The input set-up: the mod's commands before the game's (which reads user.bnd), then the keys.
    g.bound.clear();
    set(&mut st, S::KeysSet, 0.0);
    st.commands_set_up = false;
    st.hook_setup_input(&mut g);
    assert!(st.commands_set_up && g.added_at == 1 && g.set_up_at == 2);
    assert_eq!((g.bound_to("g"), g.bound_to("t")), ("+use_item".into(), "+mousefix_zoom".into()));
    g.has_binder = false; // no binder: the game's set-up still runs
    st.hook_setup_input(&mut g);
    assert!(g.added_at == 1 && g.set_up_at == 3);
    g.has_binder = true;
    g.bound.clear();
    g.binder_run_bind("t", "+leanleft");
    g.binder_run_bind("h", "+mousefix_detach");

    // The warning: a key in use shows its action and is taken by a second press, not at once.
    assert!(st.edit_menu(BINDS.as_bytes()).is_some() && st.binds_page().is_some());
    g.row = Some(BindRow { filter: 2, command: "+runon".into() });
    g.started = 1.0;
    let mut mods = 1;
    assert!(!st.capture_key(&mut g, "k", &mut mods)); // free
    // The game translates the name at the start (seen live: "Move Forward uses ...").
    assert!(st.capture_key(&mut g, "t", &mut mods));
    assert_eq!(g.shown, "$bind:leanleft uses this key: press it again to replace");
    assert_eq!(mods, 1);
    assert!(st.capture_key(&mut g, "t", &mut mods)); // too soon
    assert!(st.capture_key(&mut g, "h", &mut mods) && g.shown.contains("Rope/Ladder Safe Detach uses this key"));
    g.ticks += 450;
    assert!(st.capture_key(&mut g, "t", &mut mods)); // asks anew
    g.ticks += 450;
    assert!(!st.capture_key(&mut g, "t", &mut mods));
    assert_eq!(g.log.last().map(String::as_str), Some("key t: from +leanleft to +runon"));
    g.started = 2.0; // another capture
    assert!(st.capture_key(&mut g, "t", &mut mods));
    g.binder_run_bind("t+ctrl", "+mousefix_zoom");
    assert!(st.capture_key(&mut g, "t+ctrl", &mut mods) && g.shown.contains("Bow Zoom uses this key"));
    assert!(st.capture_key(&mut g, "ctrl", &mut mods) && mods == 0); // its Ctrl, let go
    assert!(!st.capture_key(&mut g, "ctrl", &mut mods)); // pressed anew: a free key like any other
    g.binder_run_bind("t", "+runon");
    assert!(!st.capture_key(&mut g, "t", &mut mods)); // the row's own key
    g.binder_run_bind("t", "+leanleft");
    g.row = Some(BindRow { filter: 1, command: "+runon".into() }); // gamepad rows as in the game
    assert!(!st.capture_key(&mut g, "t", &mut mods));
    g.row = None;
    assert!(!st.capture_key(&mut g, "t", &mut mods));
    g.row = Some(BindRow { filter: 2, command: "+runon".into() });
    g.has_binder = false;
    assert!(!st.capture_key(&mut g, "t", &mut mods));
}

#[test]
fn detach_bow_block_lean_creep_hop() {
    let (mut st, mut g) = mission();
    // Safe Detach: only while climbing (after the game's climb state update), with no push, then no grab
    // by the player for a while; a release, input off (mode 7) or no climb does nothing.
    st.detach_command(&mut g, "1.0");
    expect(&mut g, "state:- ");
    assert_eq!(g.no_grab, (0, 0));
    g.climbing = true;
    st.detach_command(&mut g, "0");
    g.set_mode_number(7);
    st.detach_command(&mut g, "1.0");
    expect(&mut g, "");
    g.set_mode_number(0);
    g.input_lock = true; // the game's movement commands ignore input then
    st.detach_command(&mut g, "1.0");
    expect(&mut g, "");
    g.input_lock = false;
    st.detach_command(&mut g, "1.0");
    expect(&mut g, "state:- break:5,0,0 ");
    assert_eq!(g.no_grab, (5, g.ticks + 400));
    g.climbing = false;

    // Block Cancels Bow: no block reaches the game, the arrow is aborted, nothing stays latched.
    set(&mut st, S::BlockToggle, 1.0);
    g.bow_attack = true;
    click(&mut st, &mut g, Cmd::Block);
    expect(&mut g, "");
    assert!(g.abort_calls == 1 && !st.latched().block);
    press(&mut st, &mut g, Cmd::Use, true); // held, no Bow Aim Toggle: the release is sent at once,
    g.bow_attack = true;
    click(&mut st, &mut g, Cmd::Block);
    expect(&mut g, "use:1.0 use:0 ");
    press(&mut st, &mut g, Cmd::Use, false); // and the button's own release never shoots
    expect(&mut g, "");
    assert!(g.abort_calls == 2 && !st.latched().block && !st.latched().keep_use);
    (g.equipped, g.sword_out) = (false, true); // back to the sword: block works as a toggle
    click(&mut st, &mut g, Cmd::Block);
    expect(&mut g, "block:1.0 ");
    assert!(st.latched().block);
    g.blocking = true;
    click(&mut st, &mut g, Cmd::Block); // second press ends it
    expect(&mut g, "block:0 ");
    assert!(!st.latched().block);
    g.blocking = false;
    click(&mut st, &mut g, Cmd::Block);
    click(&mut st, &mut g, Cmd::Use); // an attack ends a toggled block
    expect(&mut g, "block:1.0 block:0 use:1.0 use:0 ");
    click(&mut st, &mut g, Cmd::Block);
    g.sword_out = false; // sword put away while blocking
    st.options_frame(&mut g);
    expect(&mut g, "block:1.0 block:0 ");
    assert!(!st.latched().block);
    g.sword_out = true;
    click(&mut st, &mut g, Cmd::Block);
    st.menu_setting(&mut g, "block_toggle=0"); // turned off while blocking: the kept release goes out
    expect(&mut g, "block:1.0 block:0 ");
    assert!(!st.latched().block && get(&st, S::BlockToggle) == 0.0);
    g.sword_out = false;

    // Bow Aim Toggle: click draws, the next click shoots; Block cancels a toggled draw.
    g.equipped = true;
    set(&mut st, S::BowAimToggle, 1.0);
    click(&mut st, &mut g, Cmd::Use);
    g.bow_attack = true;
    click(&mut st, &mut g, Cmd::Use);
    expect(&mut g, "use:1.0 use:0 ");
    g.bow_attack = false;
    click(&mut st, &mut g, Cmd::Use);
    g.bow_attack = true;
    click(&mut st, &mut g, Cmd::Block);
    expect(&mut g, "use:1.0 use:0 ");
    assert!(g.abort_calls == 3 && !st.latched().aim);
    click(&mut st, &mut g, Cmd::Use); // a draw that ended on its own:
    g.bow_attack = false; // the next click draws anew
    press(&mut st, &mut g, Cmd::Use, true);
    expect(&mut g, "use:1.0 use:0 use:1.0 ");
    press(&mut st, &mut g, Cmd::Use, false);
    expect(&mut g, "");
    st.menu_setting(&mut g, "bow_aim_toggle=0"); // turned off while drawn: the kept release goes out
    expect(&mut g, "use:0 ");
    assert!(!st.latched().aim && get(&st, S::BowAimToggle) == 0.0);
    // The bow put away drawn (a weapon switch): the toggle lets it go, and the sword's attack is its own.
    set(&mut st, S::BowAimToggle, 1.0);
    click(&mut st, &mut g, Cmd::Use);
    st.options_frame(&mut g); // the bow is still out: the draw stays
    expect(&mut g, "use:1.0 ");
    assert!(st.latched().aim && g.config_log == "mousefix_toggle_state 1 32");
    g.equipped = false;
    st.options_frame(&mut g);
    expect(&mut g, "use:0 ");
    assert!(!st.latched().aim && !st.latched().keep_use && g.config_log == "mousefix_toggle_state 1 0");
    click(&mut st, &mut g, Cmd::Use);
    expect(&mut g, "use:1.0 use:0 ");
    g.equipped = true;
    set(&mut st, S::BowAimToggle, 0.0);

    // Lean Toggle: press leans, the same key ends it, another key switches at once.
    set(&mut st, S::LeanToggle, 1.0);
    click(&mut st, &mut g, Cmd::LeanLeft);
    assert!(g.byte(ModeField::Leaning) != 0 && st.latched().lean == Some(0));
    click(&mut st, &mut g, Cmd::LeanRight);
    assert!(g.byte(ModeField::Leaning) != 0 && st.latched().lean == Some(1));
    click(&mut st, &mut g, Cmd::LeanForward);
    click(&mut st, &mut g, Cmd::LeanForward);
    assert!(g.byte(ModeField::Leaning) == 0 && st.latched().lean.is_none());
    expect(&mut g, "left:1.0 right:1.0 forward:1.0 forward:0 ");
    press(&mut st, &mut g, Cmd::LeanLeft, true);
    g.set_byte(ModeField::Leaning, 0); // the game ended the lean itself
    press(&mut st, &mut g, Cmd::LeanLeft, false);
    press(&mut st, &mut g, Cmd::LeanLeft, true);
    expect(&mut g, "left:1.0 left:1.0 ");
    press(&mut st, &mut g, Cmd::LeanLeft, false);
    click(&mut st, &mut g, Cmd::LeanLeft);
    expect(&mut g, "left:0 ");
    click(&mut st, &mut g, Cmd::LeanRight);
    st.menu_setting(&mut g, "lean_toggle=0"); // turned off while leaning: the lean ends
    expect(&mut g, "right:1.0 right:0 ");
    assert!(st.latched().lean.is_none() && g.byte(ModeField::Leaning) == 0);
    st.menu_setting(&mut g, "lean_toggle=1");
    click(&mut st, &mut g, Cmd::LeanLeft);
    g.set_byte(ModeField::Leaning, 0); // ended by the game: nothing to let go
    st.menu_setting(&mut g, "lean_toggle=0");
    expect(&mut g, "left:1.0 ");
    assert!(st.latched().lean.is_none());

    // Creep Toggle.
    set(&mut st, S::CreepToggle, 1.0);
    click(&mut st, &mut g, Cmd::Creep);
    assert_ne!(g.byte(ModeField::Slow), 0);
    st.options_frame(&mut g); // Toggle Indicators: creep is bit 0
    assert_eq!(g.config_log, "mousefix_toggle_state 1 1");
    click(&mut st, &mut g, Cmd::Creep);
    assert_eq!(g.byte(ModeField::Slow), 0);
    expect(&mut g, "creep:1.0 creep:0 ");
    set(&mut st, S::CreepToggle, 0.0);

    // Auto Bunny Hop: jump held, a landing jumps again; Mantle While Hopping off clears jump held.
    set(&mut st, S::Bhop, 1.0);
    press(&mut st, &mut g, Cmd::Jump, true);
    g.ground = false;
    st.options_frame(&mut g);
    g.ground = true;
    st.options_frame(&mut g);
    st.options_frame(&mut g);
    expect(&mut g, "jump:1.0 jump:1.0 ");
    assert!(g.hop_mantles);
    g.set_byte(ModeField::Jump, 1);
    set(&mut st, S::BhopMantle, 0.0);
    g.ground = false;
    st.options_frame(&mut g);
    g.ground = true;
    st.options_frame(&mut g);
    assert!(!g.hop_mantles && g.byte(ModeField::Jump) == 0);
    press(&mut st, &mut g, Cmd::Jump, false);
    g.ground = false;
    st.options_frame(&mut g);
    g.ground = true;
    st.options_frame(&mut g);
    expect(&mut g, "jump:1.0 jump:0 ");
}
