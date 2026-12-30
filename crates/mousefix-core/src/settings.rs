// SPDX-License-Identifier: MPL-2.0
//! The settings, kept in thief_mousefix.cfg as "key value" lines. 3.2 wrote and read only
//! bow_aim_sensitivity, from the first line, where it stays. A value gets into [`Settings`] only as a
//! [`Value`], which only [`Setting::validate`] makes: in range, finite, and whole unless the setting is a
//! slider with fractional steps (choices and checks are indexes).

use crate::cfmt::{cut, g, strtod};

/// Whether a setting takes fractions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A check, a choice (its index) or a slider in whole steps.
    Whole,
    /// A slider with fractional steps.
    Real,
}

/// What a setting is: its key in the cfg and the menu, default, range, and the Dark config variable that
/// hands it to the HUD script (sq_scripts/thief_mousefix.nut), if any.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Meta {
    /// Its key in thief_mousefix.cfg and in the menu's changes.
    pub key: &'static str,
    /// Its default (the HUD script's Refresh repeats those it reads).
    pub default: f64,
    /// The least value.
    pub min: f64,
    /// The greatest value.
    pub max: f64,
    /// The script variable, set as an int.
    pub script: Option<&'static str>,
    /// Whole or fractional.
    pub kind: Kind,
}

macro_rules! settings {
    ($($id:ident = ($key:literal, $def:literal, $min:literal, $max:literal, $script:expr, $kind:ident),)*) => {
        /// One setting; the order is that of thief_mousefix.cfg.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(usize)]
        pub enum Setting {
            $(#[doc = $key] $id,)*
        }

        impl Setting {
            /// Every setting, in order.
            pub const ALL: [Setting; COUNT] = [$(Setting::$id),*];

            /// What it is.
            #[must_use]
            pub const fn meta(self) -> Meta {
                match self {
                    $(Setting::$id => Meta {
                        key: $key, default: $def, min: $min, max: $max, script: $script, kind: Kind::$kind,
                    },)*
                }
            }
        }
    };
}

/// How many settings there are.
pub const COUNT: usize = 33;

settings! {
    BowAim = ("bow_aim_sensitivity", 0.25, 0.1, 1.0, None, Real), // turn with the bow drawn / normal
    BowAimToggle = ("bow_aim_toggle", 0.0, 0.0, 1.0, None, Whole),
    BlockCancelsBow = ("block_cancels_bow", 1.0, 0.0, 1.0, None, Whole),
    ZoomDelay = ("bow_zoom_delay", 3.0, 0.0, 10.0, None, Real), // seconds fully drawn before the auto zoom
    ZoomMax = ("bow_zoom_max", 3.0, 1.0, 5.0, None, Real),
    SwordSlowdown = ("sword_turn_slowdown", 1.0, 0.0, 1.0, None, Whole),
    BlockToggle = ("block_toggle", 0.0, 0.0, 1.0, None, Whole),
    LeanToggle = ("lean_toggle", 0.0, 0.0, 1.0, None, Whole),
    CreepToggle = ("creep_toggle", 0.0, 0.0, 1.0, None, Whole),
    Bhop = ("auto_bhop", 0.0, 0.0, 1.0, None, Whole),
    BhopMantle = ("bhop_mantle", 1.0, 0.0, 1.0, None, Whole),
    Crosshair = ("crosshair", 0.0, 0.0, 8.0, Some("mousefix_crosshair"), Whole), // see menu::CROSSHAIRS
    ChSize = ("crosshair_size", 4.0, 1.0, 20.0, Some("mousefix_ch_size"), Whole), // HUD units, 480 to the height
    ChGap = ("crosshair_gap", 2.0, 0.0, 10.0, Some("mousefix_ch_gap"), Whole),
    ChThickness = ("crosshair_thickness", 0.0, 0.0, 3.0, Some("mousefix_ch_thickness"), Whole), // 0: 1 px lines
    ChOpacity = ("crosshair_opacity", 100.0, 10.0, 100.0, Some("mousefix_ch_opacity"), Whole),
    Speed = ("speed_hud", 0.0, 0.0, 2.0, Some("mousefix_speed"), Whole), // off, horizontal, 3D
    ToggleHud = ("toggle_indicators", 0.0, 0.0, 1.0, Some("mousefix_toggles"), Whole),
    Loot = ("loot_tracker", 0.0, 0.0, 3.0, Some("mousefix_loot"), Whole), // off, found / total, found, remaining
    ChDot = ("crosshair_dot_size", 0.0, 0.0, 6.0, Some("mousefix_ch_dot"), Whole), // 0: as wide as the lines
    ChColor = ("crosshair_color", 1.0, 0.0, 7.0, Some("mousefix_ch_color"), Whole), // see menu::COLOR_NAMES
    ChHlColor = ("crosshair_highlight_color", 0.0, 0.0, 7.0, Some("mousefix_ch_hl_color"), Whole),
    ChOutline = ("crosshair_outline", 0.0, 0.0, 2.0, Some("mousefix_ch_outline"), Whole), // dark border
    ChHl = ("crosshair_highlight", 1.0, 0.0, 2.0, Some("mousefix_ch_hl"), Whole), // none, color, expand
    ZoomSens = ("bow_zoom_sens_scaling", 0.0, 0.0, 1.0, None, Whole), // off, focal length (0% MDH)
    SpeedTiers = ("thief2_speed_tiers", 0.0, 0.0, 2.0, None, Whole), // off, walk by default, run by default
    HudPos = ("hud_position", 0.0, 0.0, 4.0, Some("mousefix_hud_pos"), Whole), // default, 4 corners
    HudScale = ("hud_scale", 100.0, 50.0, 300.0, Some("mousefix_hud_scale"), Whole), // % of the text readouts
    Ghost = ("ghost_hud", 0.0, 0.0, 1.0, Some("mousefix_ghost"), Whole),
    ChBowDraw = ("crosshair_bow_draw", 0.0, 0.0, 1.0, Some("mousefix_bow_draw"), Whole), // bar under it
    SkipLogos = ("skip_intro_logos", 1.0, 0.0, 1.0, None, Whole),
    SkipIntro = ("skip_intro_movie", 1.0, 0.0, 1.0, None, Whole),
    KeysSet = ("default_keys_set", 0.0, 0.0, 1.0, None, Whole), // the default keys were bound: on no page
}

impl Setting {
    /// Its place in [`Setting::ALL`].
    #[must_use]
    #[allow(clippy::as_conversions)] // lossless: the enum is repr(usize)
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The setting with this key.
    #[must_use]
    pub fn find(key: &str) -> Option<Setting> {
        Setting::ALL.into_iter().find(|s| s.meta().key == key)
    }

    /// `v` as a value of this setting, if it is one: in range (so not NaN) and whole unless fractional.
    #[must_use]
    pub fn validate(self, v: f64) -> Option<Value> {
        let m = self.meta();
        let whole = v.fract() == 0.0;
        (v >= m.min && v <= m.max && (m.kind == Kind::Real || whole)).then_some(Value { setting: self, value: v })
    }
}

/// A valid value of a setting.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Value {
    setting: Setting,
    value: f64,
}

impl Value {
    /// The setting it is for.
    #[must_use]
    pub fn setting(self) -> Setting {
        self.setting
    }

    /// The value.
    #[must_use]
    pub fn get(self) -> f64 {
        self.value
    }
}

/// Every setting's value.
#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    values: [f64; COUNT],
}

impl Default for Settings {
    fn default() -> Self {
        Settings { values: Setting::ALL.map(|s| s.meta().default) }
    }
}

/// A change the menu sent (see menu::SETTING_DOC).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MenuChange {
    /// "reset=1": Reset to Defaults.
    Reset,
    /// "key=value".
    Set(Value),
    /// Anything else: unknown key, no number, trailing text, out of range, fractional where whole.
    Ignored,
}

/// A line of thief_mousefix.cfg at least this long (without its newline) is ignored whole, as 3.x did.
pub const CFG_LINE_MAX: usize = 127;

impl Settings {
    /// The value of `s`.
    #[must_use]
    pub fn get(&self, s: Setting) -> f64 {
        self.values.get(s.index()).copied().unwrap_or(s.meta().default)
    }

    /// Whether `s` is on (not 0).
    #[must_use]
    pub fn on(&self, s: Setting) -> bool {
        self.get(s) != 0.0
    }

    /// `s` as an index (a choice), C's `(int)`.
    #[must_use]
    pub fn choice(&self, s: Setting) -> i32 {
        crate::conv::f64_to_i32(self.get(s))
    }

    /// Sets a value.
    pub fn set(&mut self, v: Value) {
        if let Some(slot) = self.values.get_mut(v.setting.index()) {
            *slot = v.value;
        }
    }

    /// thief_mousefix.cfg's lines: each valid one sets its setting; returns what the log says of the others
    /// (unknown key, value out of range, too long). Text after the number is ignored, as sscanf did, and so
    /// is the byte order mark some editors put first.
    pub fn load_cfg(&mut self, text: &str) -> Vec<String> {
        let mut ignored = Vec::new();
        for line in text.trim_start_matches('\u{feff}').split_inclusive('\n') {
            let body = line.trim_end_matches('\n').trim_end_matches('\r');
            if body.len() >= CFG_LINE_MAX && line.ends_with('\n') || body.len() > CFG_LINE_MAX {
                ignored.push(format!("thief_mousefix.cfg: ignored a line over {} characters", CFG_LINE_MAX - 1));
                continue;
            }
            let trimmed = body.trim_start_matches([' ', '\t', '\r', '\x0b', '\x0c']);
            let key_len = trimmed.find(|c: char| c.is_ascii_whitespace()).unwrap_or(trimmed.len());
            let (key, rest) = trimmed.split_at(key_len);
            let value = strtod(rest).and_then(|(v, _)| Setting::find(key).and_then(|s| s.validate(v)));
            match value {
                Some(v) if key_len <= 63 => self.set(v),
                _ if !body.trim_matches([' ', '\t', '\r']).is_empty() => {
                    ignored.push(format!("thief_mousefix.cfg: ignored {}", cut(body, 60)));
                }
                _ => {}
            }
        }
        ignored
    }

    /// thief_mousefix.cfg as it is to be; default_keys_set as 0 while `keys_unsaved` (see
    /// gameplay::State::set_default_keys).
    #[must_use]
    pub fn to_cfg(&self, keys_unsaved: bool) -> String {
        Setting::ALL
            .into_iter()
            .map(|s| {
                let v = if s == Setting::KeysSet && keys_unsaved { 0.0 } else { self.get(s) };
                format!("{} {}\n", s.meta().key, g(v))
            })
            .collect()
    }

    /// "key value, key value, ..." for the log, at most 1023 bytes of whole entries.
    #[must_use]
    pub fn summary(&self) -> String {
        let mut text = String::new();
        for s in Setting::ALL {
            let entry = format!("{}{} {}", if text.is_empty() { "" } else { ", " }, s.meta().key, g(self.get(s)));
            if text.len() + entry.len() >= 1024 {
                break;
            }
            text.push_str(&entry);
        }
        text
    }
}

/// A change from the menu: "reset=1", or "key=value" with nothing after the number.
#[must_use]
pub fn parse_menu(text: &str) -> MenuChange {
    if text == "reset=1" {
        return MenuChange::Reset;
    }
    let Some((key, value)) = text.split_once('=') else { return MenuChange::Ignored };
    if key.len() >= 40 {
        return MenuChange::Ignored;
    }
    match (Setting::find(key), strtod(value)) {
        (Some(s), Some((v, used))) if used == value.len() => s.validate(v).map_or(MenuChange::Ignored, MenuChange::Set),
        _ => MenuChange::Ignored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table() {
        assert_eq!(Setting::ALL.len(), COUNT);
        for (i, s) in Setting::ALL.into_iter().enumerate() {
            assert_eq!(s.index(), i);
            let m = s.meta();
            assert!(s.validate(m.default).is_some(), "{} default in range", m.key);
            assert_eq!(Setting::find(m.key), Some(s));
        }
    }

    #[test]
    fn validation_rejects_bad_values() {
        assert!(Setting::BowAim.validate(f64::NAN).is_none());
        assert!(Setting::BowAim.validate(f64::INFINITY).is_none());
        assert!(Setting::HudPos.validate(2.5).is_none());
        assert!(Setting::BlockToggle.validate(0.5).is_none());
        assert!(Setting::ChOpacity.validate(5.0).is_none());
        assert!(Setting::ZoomMax.validate(2.75).is_some());
        for bad in ["block_toggle=2", "nokey=1", "bow_zoom_delay=abc", "bow_zoom_delay=", "=1", "bow_zoom_delay=3x",
                    "crosshair_opacity=5", "bow_aim_sensitivity=nan", "x", "hud_position=2.5", "block_toggle=0.5",
                    "crosshair_size=4.5"] {
            assert_eq!(parse_menu(bad), MenuChange::Ignored, "{bad}");
        }
        assert_eq!(parse_menu("reset=1"), MenuChange::Reset);
        assert!(matches!(parse_menu("bow_zoom_delay=1.25"), MenuChange::Set(v) if v.get() == 1.25));
        assert!(matches!(parse_menu("crosshair= 2"), MenuChange::Set(v) if v.get() == 2.0));
    }

    #[test]
    fn cfg_round_trip() {
        let mut s = Settings::default();
        s.set(Setting::ZoomDelay.validate(1.25).unwrap());
        let text = s.to_cfg(false);
        assert!(text.starts_with("bow_aim_sensitivity 0.25\nbow_aim_toggle 0\n"));
        let mut t = Settings::default();
        assert!(t.load_cfg(&text).is_empty());
        assert_eq!(t, s);
        assert!(s.to_cfg(true).contains("default_keys_set 0\n"));
    }

    #[test]
    fn cfg_lines() {
        let mut s = Settings::default();
        let long = format!("crosshair_gap 1{}crosshair 3\ncrosshair_size 7\n", " ".repeat(200));
        let log = s.load_cfg(&long);
        assert_eq!(log, ["thief_mousefix.cfg: ignored a line over 126 characters"]);
        assert_eq!((s.get(Setting::Crosshair), s.get(Setting::ChSize), s.get(Setting::ChGap)), (0.0, 7.0, 2.0));
        let mut s = Settings::default();
        let log = s.load_cfg("bow_aim_sensitivity 1\r\nloot_tracker 1\nhud_position 2.5\nbow_zoom_max 2.75\n\n  \nzzz 1\n");
        assert_eq!(log, ["thief_mousefix.cfg: ignored hud_position 2.5", "thief_mousefix.cfg: ignored zzz 1"]);
        assert_eq!((s.get(Setting::BowAim), s.get(Setting::Loot), s.get(Setting::ZoomMax)), (1.0, 1.0, 2.75));
        assert_eq!(s.get(Setting::HudPos), 0.0);
        let mut s = Settings::default();
        assert!(s.load_cfg("\u{feff}bow_aim_sensitivity 0.75\n").is_empty()); // Notepad's UTF-8 with BOM
        assert_eq!(s.get(Setting::BowAim), 0.75);
        s.load_cfg("crosshair 3trailing\n"); // sscanf's %lf stops at the text
        assert_eq!(s.get(Setting::Crosshair), 3.0);
        assert!(Settings::default().summary().starts_with("bow_aim_sensitivity 0.25, bow_aim_toggle 0, "));
    }
}
