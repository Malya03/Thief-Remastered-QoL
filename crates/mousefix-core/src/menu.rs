// SPDX-License-Identifier: MPL-2.0
//! The menu: a mod package cannot replace menu files (only the game's own packages and the active FM's
//! folder can), so the mod edits menu documents as the game opens them (kex RmlUi file interface Open;
//! Close frees the copy), and serves its own pages in place of stock ones.
//!
//! The FOV slider moves in steps of 1 instead of 5, 60 to 135, and the value boxes of Field of View and
//! Mouse Sensitivity become text fields: a click selects the value, type an exact one, Enter (or a click
//! elsewhere) applies it through the slider (clamped to its range); Escape restores the value. Bow Aim
//! Sensitivity is a row of the mod's own on the Controls page, which also links to Mod Settings; the
//! Keyboard Bindings page gets the mod's keys, and its footer takes no clicks (a click on Reset Bind,
//! Clear Bind or Binding ran the Controls page's Revert). Changes come back as a document the menu opens,
//! named [`SETTING_DOC`] + "key=value".

use crate::cfmt::g;
use crate::settings::{Setting as S, Settings};

/// The document name the menu opens for a change, then key=value.
pub const SETTING_DOC: &str = "thief_mousefix:";
/// The Mod Settings page.
pub const MOD_PAGE: &str = "options_mousefix.rml";
/// The Crosshair page, from Mod Settings.
pub const CROSSHAIR_PAGE: &str = "options_crosshair.rml";
/// Goes before </head> of an edited page: the fields' style and the Lua (mousefix.*) the rows call.
pub const MENU_HEAD: &str = include_str!("menu_head.rml");

/// A text field for a slider (the stock value box, made one); `value` is its value attribute.
fn field(slider: &str, value: &str) -> String {
    format!("<input type=\"text\" class=\"mousefix_value\" maxlength=\"9\" data-slider=\"{slider}\" {value} \
             onfocus=\"mousefix.focus(element)\" onkeydown=\"mousefix.key(event, element)\" \
             onblur=\"mousefix.apply(element)\"/>")
}

const FOV_SLIDER: &str = "<kex_range data-value=\"fov\" id=\"fov\" min=\"60.0\" max=\"120.0\" step=\"5\">";
const FOV_SLIDER_NEW: &str = "<kex_range data-value=\"fov\" id=\"fov\" min=\"60.0\" max=\"135.0\" step=\"1\">";
const SENS_SLIDER: &str =
    "<kex_range data-value=\"mouse_sensitivity\" id=\"mouse_sensitivity\" min=\"0.25\" max=\"16\" step=\"0.25\">";
/// Bow Aim Sensitivity goes before Invert Mouse.
const BOW_ROW_BEFORE: &str = "<label class=\"hide_nomouse\" for=\"mouse_invert\">";
/// The way to the Mod Settings page goes first on the Controls page.
const MOD_LINK_BEFORE: &str = "<options_header class=\"hide_nokbm\">";
const MOD_LINK: &str = "<options_header>thief_mousefix</options_header>\n\
<options_link onclick=\"kex.push_menu('options_mousefix.rml')\">Mod Settings</options_link>\n";
/// The mod's keys go after Use Weapon on the Keyboard Bindings page.
pub const ZOOM_BIND_BEFORE: &str = "<shock2_bind filter=\"kbm\" label=\"$bind:use_item\"";
/// The mod's rows of the Keyboard Bindings page.
pub const ZOOM_BIND: &str = "<shock2_bind filter=\"kbm\" label=\"Bow Zoom (thief_mousefix)\" command=\"+mousefix_zoom\" />\n\
<shock2_bind filter=\"kbm\" label=\"Rope/Ladder Safe Detach (thief_mousefix)\" command=\"+mousefix_detach\" />\n\
<shock2_bind filter=\"kbm\" label=\"Run / Walk (thief_mousefix: Speed Tiers)\" command=\"+runon\" />\n";
/// Key binding pages: the footer takes no clicks, and a row without a key shows an empty key.
const BINDS_AFTER: &str = "<link type=\"text/rcss\" href=\"rcss/binds.rcss\" />";
const BINDS_STYLE: &str = "\n<style>\nmenu_action.binds:not(.remains_right) { pointer-events: none; }\n\
shock2_bindbuttons:empty { width: 24dp; height: 34dp; margin-top: 18dp; border: 2dp #696969; border-radius: 6dp; }\n\
</style>";

/// Crosshair styles; the HUD script and the preview's Lua draw them with the same geometry and colors.
pub const CROSSHAIRS: [&str; 9] =
    ["Original", "Dot", "Cross", "Cross + Dot", "Circle", "Circle + Dot", "T-Shape", "T-Shape + Dot", "Brackets"];
/// Crosshair colors.
pub const COLOR_NAMES: [&str; 8] = ["White", "Grey", "Green", "Cyan", "Yellow", "Red", "Magenta", "Orange"];
/// Their RGB, as sq_scripts/thief_mousefix.nut has them.
pub const COLOR_RGB: [&str; 8] = ["#ffffff", "#969696", "#3cff3c", "#00dcff", "#ffe600", "#ff2828", "#ff00ff", "#ff8c00"];

/// What an edit of a stock page depends on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditCtx {
    /// Bow Aim Sensitivity, and its range.
    pub bow_aim: f64,
    /// The gameplay options are active (the Mod Settings link).
    pub options: bool,
    /// The mod's commands are registered (its rows of Keyboard Bindings).
    pub commands: bool,
}

fn find(text: &[u8], what: &str) -> Option<usize> {
    let w = what.as_bytes();
    text.windows(w.len()).position(|x| x == w)
}

/// The stock page `doc` with the mod's rows; `None` if it has none of them (or, needing the head, no
/// </head>). Also returns how many rows were edited.
#[must_use]
pub fn edit(doc: &[u8], ctx: EditCtx) -> Option<(Vec<u8>, i32)> {
    let mut cuts: Vec<(usize, usize, String)> = Vec::new();
    let (mut rows, mut need_head) = (0, false);
    for (slider, new, value) in [
        (FOV_SLIDER, format!("{}{FOV_SLIDER_NEW}", field("fov", "data-attr-value=\"fov\"")),
         "<kex_range_value>{{ fov }}</kex_range_value>"),
        (SENS_SLIDER, format!("{}{SENS_SLIDER}", field("mouse_sensitivity", "data-attr-value=\"mouse_sensitivity\"")),
         "<kex_range_value>{{ mouse_sensitivity }}</kex_range_value>"),
    ] {
        if let (Some(s), Some(b)) = (find(doc, slider), find(doc, value)) {
            cuts.push((s, slider.len(), new));
            cuts.push((b, value.len(), String::new()));
            rows += 1;
            need_head = true;
        }
    }
    if let Some(at) = find(doc, BOW_ROW_BEFORE) {
        let (v, m) = (g(ctx.bow_aim), S::BowAim.meta());
        let row = format!(
            "<label class=\"hide_nomouse\" for=\"mousefix_bow_aim\">\n<kex_label>Bow Aim Sensitivity</kex_label>\n{}\n\
             <kex_range id=\"mousefix_bow_aim\" min=\"{}\" max=\"{}\" step=\"0.05\" value=\"{v}\" \
             onchange=\"mousefix.set(event, element, 'bow_aim_sensitivity')\"></kex_range>\n</label>\n",
            field("mousefix_bow_aim", &format!("id=\"mousefix_bow_aim_value\" value=\"{v}\"")), g(m.min), g(m.max));
        cuts.push((at, 0, row));
        rows += 1;
        need_head = true;
    }
    if let Some(at) = find(doc, MOD_LINK_BEFORE).filter(|_| ctx.options) {
        cuts.push((at, 0, MOD_LINK.into()));
        rows += 1;
    }
    if let Some(at) = find(doc, ZOOM_BIND_BEFORE).filter(|_| ctx.options && ctx.commands) {
        cuts.push((at, 0, ZOOM_BIND.into()));
        rows += 1;
    }
    if let Some(at) = find(doc, BINDS_AFTER) {
        cuts.push((at + BINDS_AFTER.len(), 0, BINDS_STYLE.into()));
        rows += 1;
    }
    if cuts.is_empty() {
        return None;
    }
    if need_head {
        cuts.push((find(doc, "</head>")?, 0, MENU_HEAD.into()));
    }
    cuts.sort_by_key(|c| c.0); // stable: the stock strings do not overlap
    let mut out = Vec::with_capacity(doc.len() + cuts.iter().map(|c| c.2.len()).sum::<usize>());
    let mut at = 0;
    for (pos, len, text) in &cuts {
        out.extend_from_slice(doc.get(at..*pos)?);
        out.extend_from_slice(text.as_bytes());
        at = pos + len;
    }
    out.extend_from_slice(doc.get(at..)?);
    Some((out, rows))
}

/// Whether a served page is the Keyboard Bindings page (whose rows' labels capture_key names).
#[must_use]
pub fn is_binds_page(page: &[u8]) -> bool {
    find(page, ZOOM_BIND_BEFORE).is_some()
}

/// The label of the Keyboard Bindings row for `cmd`, less what is in brackets; `cmd` itself if none.
/// The mod's own rows are not on the page without the dxgi.dll start, but user.bnd can have their keys.
#[must_use]
pub fn action_label(binds_page: Option<&[u8]>, cmd: &str) -> String {
    let want = format!("command=\"{cmd}\"");
    for text in [binds_page.unwrap_or(b""), ZOOM_BIND.as_bytes()] {
        let Some(at) = find(text, &want) else { continue };
        let tag = text.get(..at).and_then(|t| t.iter().rposition(|&c| c == b'<')).unwrap_or(0);
        let Some(label) = text.get(tag..).and_then(|t| find(t, "label=\"")).map(|l| tag + l) else { continue };
        if label >= at {
            continue;
        }
        let rest = text.get(label + 7..).unwrap_or(b"");
        let end = rest.iter().position(|&c| c == b'"' || c == b'(').unwrap_or(rest.len());
        let name = String::from_utf8_lossy(rest.get(..end).unwrap_or(b""));
        return crate::cfmt::cut(name.trim_end_matches(' '), 95).to_owned();
    }
    crate::cfmt::cut(cmd, 95).to_owned()
}

/// A page of the mod's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Options > Controls > Mod Settings.
    ModSettings,
    /// Mod Settings > Crosshair.
    Crosshair,
}

impl Page {
    /// Both.
    pub const ALL: [Page; 2] = [Page::ModSettings, Page::Crosshair];

    /// The name the menu asks for.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Page::ModSettings => MOD_PAGE,
            Page::Crosshair => CROSSHAIR_PAGE,
        }
    }

    /// The stock page of the same length, in the same folder, it is served in place of, so that the
    /// game's own Close can release it.
    #[must_use]
    pub fn from(self) -> &'static str {
        match self {
            Page::ModSettings => "options_controls.rml",
            Page::Crosshair => "options_oummbinds.rml",
        }
    }

    /// For the log.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Page::ModSettings => "Mod Settings",
            Page::Crosshair => "Crosshair",
        }
    }

    /// The page.
    #[must_use]
    pub fn build(self, s: &Settings, commands: bool) -> String {
        match self {
            Page::ModSettings => mod_page(s, commands),
            Page::Crosshair => crosshair_page(s),
        }
    }
}

/// Rows of the mod's pages: a control's id is mf_<key>, and its change goes to the mod.
struct Rows<'a> {
    s: &'a Settings,
    t: String,
}

impl Rows<'_> {
    fn check(&mut self, i: S, label: &str) {
        let k = i.meta().key;
        self.t.push_str(&format!(
            "<label for=\"mf_{k}\">\n<kex_label>{label}</kex_label>\n<kex_checkbox unchecked=\"0\" checked=\"1\" id=\"mf_{k}\" \
             value=\"{}\" onchange=\"mousefix.set(event, element, '{k}')\">\n<div class=\"unchecked\"></div>\n\
             <div class=\"checked\"></div>\n</kex_checkbox>\n</label>\n", i32::from(self.s.on(i))));
    }

    fn choice(&mut self, i: S, label: &str, names: &[&str]) {
        let k = i.meta().key;
        self.t.push_str(&format!(
            "<label for=\"mf_{k}\">\n<kex_label>{label}</kex_label>\n<kex_carousel id=\"mf_{k}\" value=\"{}\" \
             onchange=\"mousefix.set(event, element, '{k}')\">\n", self.s.choice(i)));
        let count = usize::try_from(crate::conv::f64_to_i32(i.meta().max) + 1).unwrap_or(0);
        for (v, name) in names.iter().enumerate().take(count) {
            self.t.push_str(&format!("<option value=\"{v}\">{name}</option>\n"));
        }
        self.t.push_str("</kex_carousel>\n</label>\n");
    }

    fn slider(&mut self, i: S, label: &str, step: f64) {
        let (m, v) = (i.meta(), g(self.s.get(i)));
        let k = m.key;
        self.t.push_str(&format!(
            "<label for=\"mf_{k}\">\n<kex_label>{label}</kex_label>\n{}\n<kex_range id=\"mf_{k}\" min=\"{}\" max=\"{}\" \
             step=\"{}\" value=\"{v}\" onchange=\"mousefix.set(event, element, '{k}')\"></kex_range>\n</label>\n",
            field(&format!("mf_{k}"), &format!("id=\"mf_{k}_value\" value=\"{v}\"")), g(m.min), g(m.max), g(step)));
    }

    fn add(&mut self, text: &str) {
        self.t.push_str(text);
    }
}

/// A page of the mod, with the options template like the Keyboard Bindings page.
fn page_start<'a>(s: &'a Settings, script: &str) -> Rows<'a> {
    let mut t = String::with_capacity(16384);
    t.push_str("<rml>\n<head>\n<link type=\"text/template\" href=\"tpl_options.rml\" />\n<style>\n\
                options_tbutton.controls { color: var(--button-active-color); }\n\
                menu_action.no_binds { display: none; }\n</style>\n");
    t.push_str(MENU_HEAD);
    t.push_str(script);
    t.push_str("</head>\n<body template=\"options\" data-model=\"thief_options\">\n");
    Rows { s, t }
}

/// The Mod Settings page.
#[must_use]
pub fn mod_page(s: &Settings, commands: bool) -> String {
    let mut r = page_start(s, "");
    if !commands {
        r.add("<options_header>Some of these need the mod's dxgi.dll (see README)</options_header>\n");
    }
    r.add("<options_header>Bow</options_header>\n");
    r.check(S::BowAimToggle, "Bow Aim Toggle");
    r.check(S::BlockCancelsBow, "Block Cancels Bow");
    r.slider(S::ZoomDelay, "Bow Zoom Delay (s)", 0.25);
    r.slider(S::ZoomMax, "Bow Zoom Maximum", 0.25);
    r.choice(S::ZoomSens, "Bow Zoom Sens Scaling", &["Off", "Focal (0% MDH)"]);
    r.add("<options_header>Sword</options_header>\n");
    r.check(S::SwordSlowdown, "Turn Slowdown");
    r.check(S::BlockToggle, "Block Toggle");
    r.add("<options_header>Movement</options_header>\n");
    r.check(S::LeanToggle, "Lean Toggle");
    r.check(S::CreepToggle, "Creep Toggle");
    r.check(S::Bhop, "Auto Bunny Hop");
    r.check(S::BhopMantle, "Mantle While Hopping");
    r.choice(S::SpeedTiers, "Thief 2 Speed Tiers", &["Off", "Walk by Default", "Run by Default"]);
    r.add(&format!("<options_header>HUD</options_header>\n\
                    <options_link onclick=\"kex.push_menu('{CROSSHAIR_PAGE}')\">Crosshair</options_link>\n"));
    r.choice(S::Speed, "Speed", &["Off", "Horizontal", "3D"]);
    r.check(S::ToggleHud, "Toggle Indicators");
    r.choice(S::Loot, "Loot Tracker", &["Off", "Found / Total", "Found", "Remaining"]);
    r.check(S::Ghost, "Ghost / Alert");
    r.choice(S::HudPos, "HUD Position", &["Default", "Top Left", "Top Right", "Bottom Left", "Bottom Right"]);
    r.slider(S::HudScale, "HUD Scale (%)", 25.0);
    r.add("<options_header>Startup (from the next launch on)</options_header>\n");
    r.check(S::SkipLogos, "Skip Intro Logos");
    r.check(S::SkipIntro, "Skip Intro Movie");
    r.add("<options_header>Reset (keeps the sensitivities and FOV)</options_header>\n\
           <options_link onclick=\"mousefix.reset(element)\">Reset Mod Settings to Defaults</options_link>\n\
           </body>\n</rml>\n");
    r.t
}

/// The Crosshair page: its settings and a live preview (mousefix.preview, from the values in
/// mousefix.cfg, which mousefix.set keeps up to date).
#[must_use]
pub fn crosshair_page(s: &Settings) -> String {
    let mut script = String::from("<script>\nmousefix.colors = {");
    for c in COLOR_RGB {
        script.push_str(&format!("'{c}', "));
    }
    script.push_str("}\n");
    for i in S::ALL {
        script.push_str(&format!("mousefix.cfg.{} = {}\n", i.meta().key, g(s.get(i))));
    }
    script.push_str("</script>\n");
    let mut r = page_start(s, &script);
    r.add("<options_header>Crosshair (Remastered Graphics only)</options_header>\n\
           <div id=\"mf_preview\" style=\"position: relative; height: 300dp; margin: 12dp 24dp;\"></div>\n");
    r.choice(S::Crosshair, "Style", &CROSSHAIRS);
    r.slider(S::ChSize, "Length", 1.0);
    r.slider(S::ChGap, "Center Gap", 1.0);
    r.slider(S::ChThickness, "Thickness (0: 1 Pixel)", 1.0);
    r.slider(S::ChDot, "Dot Size (0: Line Width)", 1.0);
    r.slider(S::ChOutline, "Outline", 1.0);
    r.slider(S::ChOpacity, "Opacity (%)", 5.0);
    r.choice(S::ChColor, "Color", &COLOR_NAMES);
    r.choice(S::ChHl, "On What Can Be Used", &["No Change", "Color", "Color + Expand"]);
    r.choice(S::ChHlColor, "Highlight Color", &COLOR_NAMES);
    // One line: a longer header wraps over its rule (seen live). The colors are in the README.
    r.add("<options_header>Bow (a bar under the crosshair, not in the preview)</options_header>\n");
    r.check(S::ChBowDraw, "Bow Draw Indicator");
    r.add("</body>\n</rml>\n");
    r.t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_have_every_setting_once() {
        let s = Settings::default();
        let (page, x) = (mod_page(&s, true), crosshair_page(&s));
        for i in S::ALL.into_iter().skip(1).filter(|&i| i != S::KeysSet) {
            let id = format!("id=\"mf_{}\"", i.meta().key);
            assert!(page.contains(&id) != x.contains(&id), "{id} on exactly one page");
            assert_eq!(i.meta().key.starts_with("crosshair"), x.contains(&id));
            assert!(x.contains(&format!("mousefix.cfg.{} = ", i.meta().key)));
        }
        assert!(page.contains("kex.push_menu('options_crosshair.rml')"));
        assert!(!page.contains("need the mod's dxgi.dll"));
        assert!(mod_page(&s, false).contains("need the mod's dxgi.dll"));
        assert!(page.contains("mousefix.reset(element)") && MENU_HEAD.contains("reset=1"));
    }

    #[test]
    fn same_length_stand_ins() {
        for p in Page::ALL {
            assert_eq!(p.name().len(), p.from().len());
            assert!(p.name().len() > 15); // not in the std::string's inline buffer
        }
    }

    #[test]
    fn labels() {
        assert_eq!(action_label(None, "+mousefix_zoom"), "Bow Zoom");
        assert_eq!(action_label(None, "+mousefix_detach"), "Rope/Ladder Safe Detach");
        assert_eq!(action_label(None, "+runon"), "Run / Walk");
        assert_eq!(action_label(None, "+walkfast"), "+walkfast");
        let page = b"<a label=\"$bind:leanleft\" command=\"+leanleft\" />";
        assert_eq!(action_label(Some(page), "+leanleft"), "$bind:leanleft");
    }
}
