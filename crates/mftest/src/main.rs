// SPDX-License-Identifier: MPL-2.0
//! Self-check of thief_mousefix (what test/mftest.c was in 3.x): the signature scanner, every signature
//! against the real exe, the startup video skips, the menu edits on the stock pages, the Mod Settings and
//! Crosshair pages, the settings file and the log's path masking. The gameplay scenarios are cargo tests
//! of mousefix-core (tests/scenarios.rs). build.sh runs it.
//!
//! Run in an empty folder, with the stock pages from the game's base.kpf (menu/options_controls.rml,
//! menu/options_kbmbinds.rml): `mftest options_controls.rml out.rml options_kbmbinds.rml [Thief1Remastered.exe]`
//! Then, in the same folder, check the page's key wrapper: `lua page_keys.lua`.
// A test tool: a failed check is a panic with its line, as assert() was.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
#![deny(warnings)]

use std::fs;

use mousefix_core::gameplay::State;
use mousefix_core::menu::{CROSSHAIR_PAGE, Page};
use mousefix_core::pe::{FileImage, Headers, Image, find_import, u8_at};
use mousefix_core::privacy::mask;
use mousefix_core::settings::{COUNT, Setting, Settings};
use mousefix_core::sig::{
    self, CAPTURE_SITE, CAPTURE_STOCK, Found, INTRO_SKIP, INTRO_STOCK, LOGOS_SKIP, LOGOS_STOCK, MOVIE_JUMP, Pattern,
};
use mousefix_core::signatures::{SIGNATURES, Sig};

fn bytes(img: &FileImage, rva: u32, n: usize) -> Vec<u8> {
    let mut b = vec![0; n];
    assert!(img.read(rva, &mut b));
    b
}

/// One match is found, two count as two; a wildcard byte may differ.
fn check_scanner() {
    let pats: Vec<Pattern> = SIGNATURES.iter().map(|s| Pattern::parse(s.pattern).unwrap()).collect();
    let turn = &pats[Sig::Turn.index()];
    let one = turn.sample(0);
    let mut text = vec![0u8; 2 * sig::MAX_LEN + 64];
    text[7..7 + one.len()].copy_from_slice(&one);
    let r = sig::scan(&text, &pats);
    assert_eq!(r[Sig::Turn.index()], (1, Some(7)));
    assert_eq!(r[Sig::Poll.index()].0, 0);
    let two = turn.sample(0xff);
    let at = 7 + one.len() + 3;
    text[at..at + two.len()].copy_from_slice(&two);
    assert_eq!(sig::scan(&text, &pats)[Sig::Turn.index()].0, 2);
}

/// Every value as in build 27330325, and everything the mod checks before it patches.
fn check_exe(path: &str, log: &mut dyn FnMut(String)) {
    let img = FileImage::new(&fs::read(path).expect("game exe")).expect("a PE image");
    let hdr = Headers::read(&img).expect("PE headers");
    let mut f = Found::scan(&img, &hdr).expect("a .text section");
    assert_eq!(f.resolve(&img, &hdr, 0..sig::FIRST_OPTION, log), 0);
    sig::check_core(&img, &hdr, &f, None, log).unwrap();
    let plan = sig::check_options(&img, &hdr, &mut f, log).unwrap();
    for (v, s) in f.values().iter().zip(SIGNATURES.iter()) {
        assert_eq!(*v, s.known, "{}", s.name);
    }
    assert_eq!(plan.bow_vtbl, sig::BOW_VTBL_KNOWN);
    assert!(f.flags_ok() && f.mode_ok() && f.value(Sig::SetupInputCall) == i64::from(f.at(Sig::MainCmds)));
    assert!(u8_at(&img, f.at(Sig::ModeMake)) == Some(0xe8) && u8_at(&img, f.at(Sig::ModeMakeInit)) == Some(0xe8));
    // je, jne and the capture check: what the patches replace.
    assert_eq!(bytes(&img, f.at(Sig::SkipLogos) + MOVIE_JUMP, 2), LOGOS_STOCK);
    assert_eq!(bytes(&img, f.at(Sig::SkipIntro) + MOVIE_JUMP, 2), INTRO_STOCK);
    assert_eq!(bytes(&img, f.at(Sig::CaptureFilter) + CAPTURE_SITE, 6), CAPTURE_STOCK);
    for name in ["SDL_GetRelativeMouseState", "SDL_Quit", "SDL_InitSubSystem"] {
        assert!(find_import(&img, &hdr, "SDL3.dll", name).is_some(), "{name}");
    }
    assert_eq!(find_import(&img, &hdr, "SDL3.dll", "SDL_GetRelativeMouseState"), Some(f.rva(Sig::Poll)));
    // The video skips: each flag patches its own jump only.
    assert!(sig::movie_patches(&f, false, false).is_empty());
    let p = sig::movie_patches(&f, false, true);
    assert!(p.len() == 1 && p[0].0 == f.at(Sig::SkipIntro) + MOVIE_JUMP && p[0].1 == INTRO_SKIP);
    let p = sig::movie_patches(&f, true, true);
    assert!(p.len() == 2 && p[0].0 == f.at(Sig::SkipLogos) + MOVIE_JUMP && p[0].1 == LOGOS_SKIP);
    println!("signatures: all match build 27330325");
}

fn edit(st: &mut State, path: &str, out: Option<&str>) -> i32 {
    let (data, rows) = st.edit_menu(&fs::read(path).expect("stock page")).unwrap_or_default();
    if let Some(out) = out {
        fs::write(out, data).unwrap();
    }
    rows
}

fn check_pages(args: &[String]) {
    let mut st = State::new(1000);
    st.options = true;
    let rows = edit(&mut st, &args[1], Some(&args[2]));
    println!("controls rows edited: {rows}");
    assert_eq!(rows, 3);
    // The footer's clicks, but no Bow Zoom key without the command.
    assert_eq!(edit(&mut st, &args[3], Some("binds.rml")), 1);
    let b = fs::read_to_string("binds.rml").unwrap();
    assert!(b.contains("pointer-events: none") && !b.contains("+mousefix_zoom"));
    let fallback = st.page(Page::ModSettings);
    assert!(fallback.contains("need the mod's dxgi.dll"));
    fs::write("fallback_page.rml", &fallback).unwrap();
    st.commands_set_up = true;
    assert_eq!(edit(&mut st, &args[3], Some("binds.rml")), 2);
    let b = fs::read_to_string("binds.rml").unwrap();
    for c in ["+mousefix_zoom", "+mousefix_detach", "+runon"] {
        assert!(b.contains(&format!("command=\"{c}\"")), "{c}");
    }
    st.options = false;
    assert_eq!(edit(&mut st, &args[1], None), 2); // options off: no link
    st.options = true;
    let page = st.page(Page::ModSettings);
    let xpage = st.page(Page::Crosshair);
    assert!(xpage.contains("mousefix.cfg.") && page.contains(&format!("kex.push_menu('{CROSSHAIR_PAGE}')")));
    assert!(!page.contains("need the mod's dxgi.dll"));
    fs::write("mod_page.rml", &page).unwrap();
    fs::write("crosshair_page.rml", &xpage).unwrap();
    for s in Setting::ALL.into_iter().skip(1).filter(|&s| s != Setting::KeysSet) {
        let key = s.meta().key;
        let id = format!("id=\"mf_{key}\"");
        assert!(page.contains(&id) != xpage.contains(&id), "{key}: on exactly one page");
        assert_eq!(key.starts_with("crosshair"), xpage.contains(&id), "{key}");
        assert!(xpage.contains(&format!("mousefix.cfg.{key} = ")), "{key}");
    }
}

/// The settings file: written, read back, and every key in its order.
fn check_cfg(log: &mut dyn FnMut(String)) {
    let mut s = Settings::default();
    s.set(Setting::KeysSet.validate(1.0).unwrap());
    s.set(Setting::BowAim.validate(1.0).unwrap()); // as 3.x's mftest left it
    fs::write("mftest.cfg", s.to_cfg(false)).unwrap();
    let text = fs::read_to_string("mftest.cfg").unwrap();
    assert_eq!(text.lines().count(), COUNT);
    let mut back = Settings::default();
    for l in back.load_cfg(&text) {
        log(l);
    }
    assert_eq!(back, s);
    assert!(s.to_cfg(true).ends_with("default_keys_set 0\n"));
}

fn check_masking() {
    let p = Some(r"C:\users\steamuser");
    assert_eq!(mask(r"C:\users\steamuser\AppData\x.dll", p, Some("steamuser")), r"%USERPROFILE%\AppData\x.dll");
    assert_eq!(mask(r"Z:\home\alice\Games\dxgi.dll", None, Some("alice")), r"Z:\home\%USER%\Games\dxgi.dll");
    assert_eq!(mask(r"D:\alice\alicegames\a.dll", None, Some("alice")), r"D:\%USERNAME%\alicegames\a.dll");
    assert_eq!(mask(r"C:\Games\Thief", p, Some("steamuser")), r"C:\Games\Thief");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    assert!(args.len() == 4 || args.len() == 5, "usage: mftest options_controls.rml out.rml options_kbmbinds.rml [exe]");
    let mut log = |l: String| println!("{l}");
    check_scanner();
    if let Some(exe) = args.get(4) {
        check_exe(exe, &mut log);
    }
    check_pages(&args);
    check_cfg(&mut log);
    check_masking();
    println!("all checks passed");
}
