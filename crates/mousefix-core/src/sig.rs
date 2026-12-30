// SPDX-License-Identifier: MPL-2.0
//! Finding the game: every piece of code the mod patches, calls or reads the data of is found by a byte
//! signature (signatures.rs, made by tools/make_signatures.py), each of which must match exactly once in
//! .text. Addresses of data come from the RIP-relative operands inside the matched code and must land in
//! a data section (code, for the calls the mod replaces); offsets in the game's structures come from that
//! code too. If a signature for the mouse fix fails, nothing is patched; if one for the gameplay options
//! fails, only those stay off. The log names each one that failed.

use crate::gameplay::Cmd;
use crate::pe::{f64_at, i32_at, i8_at, ptr_rva, u64_at, Headers, Image};
use crate::signatures::{Sig, COUNT, SIGNATURES};

/// What a signature gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Site {
    /// The place it matched.
    Place,
    /// The target of the rel32 at +`disp` in the instruction at +`at`, `len` bytes long.
    Rel32 {
        /// Where the instruction starts in the signature.
        at: usize,
        /// Where its rel32 is in it.
        disp: usize,
        /// Its length.
        len: usize,
    },
    /// The offset of a field: the `size` (1 or 4) byte displacement at +`disp` in the instruction at +`at`.
    Field {
        /// Where the instruction starts in the signature.
        at: usize,
        /// Where the displacement is in it.
        disp: usize,
        /// Its size, 1 or 4.
        size: usize,
    },
}

/// A signature: hex bytes, ?? for any.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Signature {
    /// For the log.
    pub name: &'static str,
    /// What it gives.
    pub site: Site,
    /// Its value in Steam build 27330325 (an RVA, or an offset), for the log.
    pub known: i64,
    /// The bytes.
    pub pattern: &'static str,
}

impl Sig {
    /// Its place in [`SIGNATURES`].
    #[must_use]
    #[allow(clippy::as_conversions)] // lossless: the enum is repr(usize)
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Its entry.
    #[must_use]
    pub fn signature(self) -> Option<&'static Signature> {
        SIGNATURES.get(self.index())
    }
}

/// The first signature of the gameplay options; those before are the mouse fix, FOV and menu.
pub const FIRST_OPTION: usize = Sig::SetupInputCall.index();
/// The longest signature allowed.
pub const MAX_LEN: usize = 400;
/// A field's offset is within this of 0.
pub const MAX_FIELD: i64 = 0x1000;
/// The climb state function's length in build 27330325 (.pdata): the climbing flag is written inside it.
pub const CLIMB_STATE_LEN: u32 = 0xb6;
/// In the capture filter signature's code: call rax; test eax, eax; je: 10 bytes, patched.
pub const CAPTURE_SITE: u32 = 0x1e;
/// The capture filter's stock bytes there.
pub const CAPTURE_STOCK: [u8; 6] = [0xff, 0xd0, 0x85, 0xc0, 0x0f, 0x84];
/// In the capture keep signature: past an or with the modifier of a key pressed.
pub const CAPTURE_KEEP_AT: u32 = 7;
/// In the -skipmovies signatures: the jump after CheckParm, test eax, eax.
pub const MOVIE_JUMP: u32 = 0x16;
/// The logos' check: je to their queue (stock), and the two nops that skip them.
pub const LOGOS_STOCK: [u8; 2] = [0x74, 0x12];
/// See [`LOGOS_STOCK`].
pub const LOGOS_SKIP: [u8; 2] = [0x90, 0x90];
/// The intro's check: jne past it (stock), and the jmp that always skips it.
pub const INTRO_STOCK: [u8; 2] = [0x75, 0x0c];
/// See [`INTRO_STOCK`]: the first byte becomes jmp.
pub const INTRO_SKIP: [u8; 1] = [0xeb];
/// The head speed of the bow's 'bowpull' mode: the turn is divided by 0x6000 / head_speed (4).
pub const BOW_PULL_SPEED: i32 = 6144;
/// The Bow script service's vtable in build 27330325.
pub const BOW_VTBL_KNOWN: u32 = 0xcc_1408;

/// The mouse fix's patch sites: KEX mouse poll, call *[SDL_GetRelativeMouseState]; binder mouse_axisx,
/// xmm0 = (float)((short)di - r14d / 2); mouse_axisy, the same from r15w, r12d; player turn, si +=
/// trunc(xmm3 / 180.0), bx -= trunc(xmm2 / 180.0); set_fov, xmm2 = 1.0, then zoom = xmm2 / tan(fov / 2).
pub const SITES: [(Sig, usize, &str); 5] =
    [(Sig::Poll, 6, "mouse poll"), (Sig::AxisX, 17, "look x"), (Sig::AxisY, 18, "look y"), (Sig::Turn, 28, "turn"),
     (Sig::Fov, 8, "set_fov")];

/// Gameplay options whose command handlers the mod wraps: table, name, handler.
pub const OPTION_CMDS: [(Sig, &str, Sig, Cmd); 10] = [
    (Sig::WeaponCmds, "block", Sig::CmdBlock, Cmd::Block),
    (Sig::WeaponCmds, "use_weapon", Sig::CmdUse, Cmd::Use),
    (Sig::MainCmds, "jump", Sig::CmdJump, Cmd::Jump),
    (Sig::MainCmds, "leanleft", Sig::CmdLeanleft, Cmd::LeanLeft),
    (Sig::MainCmds, "leanright", Sig::CmdLeanright, Cmd::LeanRight),
    (Sig::MainCmds, "leanforward", Sig::CmdLeanforward, Cmd::LeanForward),
    (Sig::MainCmds, "creepon", Sig::CmdCreepon, Cmd::Creep),
    (Sig::MainCmds, "forward", Sig::CmdForward, Cmd::Forward),
    (Sig::MainCmds, "joyforward", Sig::CmdJoyforward, Cmd::JoyForward),
    (Sig::MainCmds, "runon", Sig::CmdRunon, Cmd::RunOn),
];

/// A parsed signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    bytes: Vec<Option<u8>>,
    /// The first of two fixed bytes in a row: the scan's key.
    key: usize,
}

impl Pattern {
    /// Parses "48 8b ?? ..."; `None` if malformed, longer than [`MAX_LEN`], or with no two fixed bytes in a row.
    #[must_use]
    pub fn parse(text: &str) -> Option<Pattern> {
        let bytes = text
            .split_ascii_whitespace()
            .map(|t| if t == "??" { Some(None) } else { u8::from_str_radix(t, 16).ok().map(Some) })
            .collect::<Option<Vec<_>>>()?;
        let key = bytes.windows(2).position(|w| matches!(w, [Some(_), Some(_)]))?;
        (bytes.len() <= MAX_LEN).then_some(Pattern { bytes, key })
    }

    /// Its length.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Never: a pattern has two fixed bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Its bytes, any byte where a wildcard is.
    #[must_use]
    pub fn sample(&self, wildcard: u8) -> Vec<u8> {
        self.bytes.iter().map(|b| b.unwrap_or(wildcard)).collect()
    }

    fn matches(&self, text: &[u8]) -> bool {
        text.len() == self.bytes.len() && self.bytes.iter().zip(text).all(|(p, t)| p.is_none_or(|p| p == *t))
    }

    fn key_bytes(&self) -> Option<usize> {
        match self.bytes.get(self.key..self.key + 2)? {
            [Some(a), Some(b)] => Some(usize::from(*a) | usize::from(*b) << 8),
            _ => None,
        }
    }
}

/// Finds every pattern in `text` in one pass: per pattern, how many times it matches (overlapping ones
/// too) and where first. Each pattern is filed under its key bytes, so a position is tried only against
/// the few patterns with those bytes there.
#[must_use]
pub fn scan(text: &[u8], patterns: &[Pattern]) -> Vec<(u32, Option<usize>)> {
    let mut by_key: Vec<Vec<usize>> = vec![Vec::new(); 0x1_0000];
    for (i, p) in patterns.iter().enumerate() {
        if let Some(list) = p.key_bytes().and_then(|k| by_key.get_mut(k)) {
            list.push(i);
        }
    }
    let mut found = vec![(0, None); patterns.len()];
    for (pos, w) in text.windows(2).enumerate() {
        let k = w.iter().rev().fold(0, |k, b| k << 8 | usize::from(*b));
        for &i in by_key.get(k).into_iter().flatten() {
            let (Some(p), Some(f)) = (patterns.get(i), found.get_mut(i)) else { continue };
            let Some(start) = pos.checked_sub(p.key) else { continue };
            if text.get(start..start + p.len()).is_some_and(|t| p.matches(t)) {
                f.0 += 1;
                f.1 = f.1.or(Some(start));
            }
        }
    }
    found
}

/// What the scan and the operands gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    count: [u32; COUNT],
    at: [u32; COUNT],
    value: [i64; COUNT],
}

impl Found {
    /// Scans the image's .text for every signature; `None` if it has no .text or a signature is malformed.
    pub fn scan(img: &(impl Image + ?Sized), hdr: &Headers) -> Option<Found> {
        let text = hdr.text()?;
        let code = img.code(text.va, text.vsize)?;
        let patterns = SIGNATURES.iter().map(|s| Pattern::parse(s.pattern)).collect::<Option<Vec<_>>>()?;
        let mut f = Found { count: [0; COUNT], at: [0; COUNT], value: [0; COUNT] };
        for ((count, at), (n, first)) in f.count.iter_mut().zip(f.at.iter_mut()).zip(scan(code, &patterns)) {
            *count = n;
            *at = first.and_then(|p| u32::try_from(p).ok()).map_or(0, |p| p.saturating_add(text.va));
        }
        Some(f)
    }

    /// The RVA where `s` matched (0 if it did not).
    #[must_use]
    pub fn at(&self, s: Sig) -> u32 {
        self.at.get(s.index()).copied().unwrap_or(0)
    }

    /// What `s` gives: an RVA, or an offset.
    #[must_use]
    pub fn value(&self, s: Sig) -> i64 {
        self.value.get(s.index()).copied().unwrap_or(0)
    }

    /// [`Found::value`] as an RVA (0 if it is not one).
    #[must_use]
    pub fn rva(&self, s: Sig) -> u32 {
        u32::try_from(self.value(s)).unwrap_or(0)
    }

    /// Every value, in [`SIGNATURES`] order.
    #[must_use]
    pub fn values(&self) -> &[i64; COUNT] {
        &self.value
    }

    /// How many times `s` matched.
    #[must_use]
    pub fn count(&self, s: Sig) -> u32 {
        self.count.get(s.index()).copied().unwrap_or(0)
    }

    /// For tests: sets where `s` matched and what it gives.
    pub fn set(&mut self, s: Sig, at: u32, value: i64) {
        if let (Some(a), Some(v), Some(c)) =
            (self.at.get_mut(s.index()), self.value.get_mut(s.index()), self.count.get_mut(s.index()))
        {
            (*a, *v, *c) = (at, value, 1);
        }
    }

    /// For tests: every value as in build 27330325.
    #[must_use]
    pub fn known() -> Found {
        Found { count: [1; COUNT], at: [0; COUNT], value: SIGNATURES.map(|s| s.known) }
    }

    /// Decodes the values of signatures `range` (of [`SIGNATURES`]); returns how many failed, each logged.
    pub fn resolve(
        &mut self,
        img: &(impl Image + ?Sized),
        hdr: &Headers,
        range: std::ops::Range<usize>,
        log: &mut dyn FnMut(String),
    ) -> usize {
        let (mut bad, mut moved) = (0, 0);
        let (from, to) = (range.start, range.end);
        for (i, g) in SIGNATURES.iter().enumerate().take(to).skip(from) {
            let count = self.count.get(i).copied().unwrap_or(0);
            let at = self.at.get(i).copied().unwrap_or(0);
            let mut ok = count == 1;
            let mut value = 0;
            if !ok {
                log(format!("signature {}: {count} matches, expected 1", g.name));
            } else {
                match g.site {
                    Site::Place => value = i64::from(at),
                    Site::Field { at: insn, disp, size } => {
                        let rva = at.saturating_add(u32::try_from(insn + disp).unwrap_or(u32::MAX));
                        value = if size == 1 { i8_at(img, rva).map(i64::from) } else { i32_at(img, rva).map(i64::from) }
                            .unwrap_or(MAX_FIELD);
                        ok = value > -MAX_FIELD && value < MAX_FIELD;
                        if !ok {
                            log(format!("signature {}: offset {value} is not that of a field", g.name));
                        }
                    }
                    Site::Rel32 { at: insn, disp, len } => {
                        let insn = i64::from(at) + i64::try_from(insn).unwrap_or(0);
                        let rel = u32::try_from(insn).ok().and_then(|r| r.checked_add(u32::try_from(disp).ok()?));
                        value = insn + i64::try_from(len).unwrap_or(0) + rel.and_then(|r| i32_at(img, r)).map_or(0, i64::from);
                        let code = [Sig::SetupInputCall, Sig::CaptureFilter, Sig::ModeMake, Sig::ModeMakeInit]
                            .iter()
                            .any(|s| s.index() == i);
                        ok = if code { hdr.in_code(value) } else { hdr.in_data(value) };
                        if !ok {
                            log(format!("signature {}: RVA {:#x} is not in a {} section", g.name, hex32(value),
                                        if code { "code" } else { "data" }));
                        }
                    }
                }
            }
            if let Some(v) = self.value.get_mut(i) {
                *v = value;
            }
            if ok && value != g.known {
                log(format!("signature {}: RVA {:#x} (build 27330325: {:#x})", g.name, hex32(value), hex32(g.known)));
                moved += 1;
            }
            bad += usize::from(!ok);
        }
        log(format!("signatures {from}-{}: {} found once, {moved} moved since build 27330325",
                    to.saturating_sub(1), (to - from).saturating_sub(bad)));
        bad
    }

    /// The flags read by short signatures are where the functions that set them are: the climbing flag
    /// is written inside the climb state, and the input lock is the one forward's handler checks.
    #[must_use]
    pub fn flags_ok(&self) -> bool {
        let climb = self.at(Sig::ClimbState);
        self.at(Sig::Climbing) > climb
            && self.at(Sig::Climbing) < climb.saturating_add(CLIMB_STATE_LEN)
            && self.at(Sig::InputLock) == self.at(Sig::CmdForward)
    }

    /// The player mode's layout as the code that uses it has it: both calls make it with the same
    /// function, and the four byte fields the mod reads and writes are distinct and inside what is
    /// allocated, past the int at +0x24 (the mode number, checked by the movement commands' signatures).
    #[must_use]
    pub fn mode_ok(&self) -> bool {
        let size = self.value(Sig::ModeSize);
        let f = [Sig::ModeJump, Sig::ModeSlow, Sig::ModeFast, Sig::ModeLeaning].map(|s| self.value(s));
        self.value(Sig::ModeMake) == self.value(Sig::ModeMakeInit)
            && size <= 0x400
            && f.iter().enumerate().all(|(i, &v)| v >= 0x28 && v < size && !f.iter().take(i).any(|&w| w == v))
    }
}

/// An offset or RVA as the 32 bits C printed it with %lx.
fn hex32(v: i64) -> u32 {
    u32::try_from(v & 0xffff_ffff).unwrap_or(0)
}

/// Calls `f(rva, bytes)` over `len` bytes from `va` in chunks, each running `overlap` bytes into the next.
fn chunks(img: &(impl Image + ?Sized), va: u32, len: u32, overlap: u32, f: &mut dyn FnMut(u32, &[u8])) {
    const CHUNK: u32 = 1 << 20;
    let mut buf = Vec::new();
    let mut at = 0;
    while at < len {
        let n = (len - at).min(CHUNK.saturating_add(overlap));
        buf.resize(usize::try_from(n).unwrap_or(0), 0);
        if !img.read(va.saturating_add(at), &mut buf) {
            return;
        }
        f(va.saturating_add(at), &buf);
        at = at.saturating_add(CHUNK);
    }
}

/// The 8-aligned pointer slots in the data sections (each RVA the slot `a` pointers before it) where slot
/// `a` holds `want_a` and slot `b` holds `want_b` (when given): the one there is, and how many.
pub fn find_pointers(
    img: &(impl Image + ?Sized),
    hdr: &Headers,
    a: u32,
    want_a: u64,
    b: u32,
    want_b: Option<u64>,
) -> (Option<u32>, usize) {
    let (mut hit, mut n) = (None, 0);
    let reach = a.max(b);
    for s in hdr.data() {
        chunks(img, s.va, s.vsize / 8 * 8, reach.saturating_mul(8), &mut |va, bytes| {
            let ptrs: Vec<u64> =
                bytes.as_chunks::<8>().0.iter().map(|c| u64::from_le_bytes(*c)).collect();
            let first = (va - s.va) / 8;
            for (i, w) in ptrs.windows(usize::try_from(reach).unwrap_or(0) + 1).enumerate() {
                let p = first.saturating_add(u32::try_from(i).unwrap_or(u32::MAX));
                if u32::try_from(i).unwrap_or(u32::MAX) >= (1 << 20) / 8 {
                    break;
                }
                let slot = |k: u32| w.get(usize::try_from(k).unwrap_or(usize::MAX)).copied();
                if slot(a) == Some(want_a) && want_b.is_none_or(|wb| slot(b) == Some(wb)) {
                    hit = Some(s.va + 8 * p);
                    n += 1;
                }
            }
        });
    }
    (if n == 1 { hit } else { None }, n)
}

/// The bow's 'bowpull' mode record: name pointer at +0x28, head_speed at +0x34; 6144 there is what tells
/// a drawn bow by its turn divisor. Whether there is exactly one, with that speed.
pub fn bow_pull_ok(img: &(impl Image + ?Sized), hdr: &Headers, log: &mut dyn FnMut(String)) -> bool {
    let (mut name, mut names) = (0, 0);
    for s in hdr.data() {
        let n = s.vsize.saturating_sub(8);
        chunks(img, s.va.saturating_sub(1), n.saturating_add(1), 8, &mut |va, bytes| {
            for (i, w) in bytes.windows(9).enumerate().take(1 << 20) {
                if w.get(1..) == Some(b"bowpull\0") && w.first() == Some(&0) {
                    name = va + u32::try_from(i).unwrap_or(0) + 1;
                    names += 1;
                }
            }
        });
    }
    let rec = if names == 1 { find_pointers(img, hdr, 0, img.base() + u64::from(name), 0, None).0 } else { None };
    let speed = rec.and_then(|r| i32_at(img, r + 0xc));
    if speed == Some(BOW_PULL_SPEED) {
        return true;
    }
    log(format!("bow mode record 'bowpull': {names} names, {}, expected one with head_speed {BOW_PULL_SPEED}",
                if rec.is_some() { "head_speed differs" } else { "no single record" }));
    false
}

/// The handler slot (an RVA) of the command named `name` in the command table at `table`.
pub fn command_slot(img: &(impl Image + ?Sized), table: u32, name: &str) -> Option<u32> {
    for i in 0..256 {
        let entry = table.checked_add(0x98 * i)?;
        let mut n = [0u8; 32];
        if !img.read(entry, &mut n) || n.first() == Some(&0) {
            return None;
        }
        let len = n.iter().position(|&c| c == 0).unwrap_or(32);
        if n.get(..len) == Some(name.as_bytes()) || (len == 32 && name.as_bytes().get(..32) == n.get(..32)) {
            return entry.checked_add(0x68);
        }
    }
    None
}

/// The checks the mouse fix and menu need before anything is written: the poll's import slot holds
/// SDL_GetRelativeMouseState (`poll_target`; a file is not bound, so mftest passes `None`), the menu file
/// table holds Open and Close, set_fov loads 1.0 and the bow's mode record is as expected.
pub fn check_core(
    img: &(impl Image + ?Sized),
    hdr: &Headers,
    f: &Found,
    poll_target: Option<u64>,
    log: &mut dyn FnMut(String),
) -> Result<(), &'static str> {
    if let Some(target) = poll_target {
        let held = u64_at(img, f.rva(Sig::Poll)).unwrap_or(0);
        if held != target || target == 0 {
            log(format!("import slot at RVA {:#x} holds {held:#x}, SDL_GetRelativeMouseState is {target:#x}",
                        f.rva(Sig::Poll)));
            return Err("SDL_GetRelativeMouseState import not where expected (game updated?), nothing patched");
        }
    }
    let vtbl = f.rva(Sig::RmlVtbl);
    let (open, close) = (ptr_rva(img, vtbl + 8).unwrap_or(-1), ptr_rva(img, vtbl + 16).unwrap_or(-1));
    let fov = f64_at(img, f.rva(Sig::Fov)).unwrap_or(f64::NAN);
    if open != i64::from(f.at(Sig::RmlOpen)) || close != i64::from(f.at(Sig::RmlClose)) || fov != 1.0
        || !bow_pull_ok(img, hdr, log)
    {
        log(format!("menu file table: Open, Close at RVAs {open:#x} {close:#x}, expected {:#x} {:#x}; set_fov loads {}, \
                     expected 1", f.at(Sig::RmlOpen), f.at(Sig::RmlClose), crate::cfmt::g(fov)));
        return Err("game code differs (game updated?), nothing patched");
    }
    Ok(())
}

/// What the gameplay options patch, found and checked by [`check_options`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptionsPlan {
    /// The Bow script service's vtable: [7] IsEquipped, [10] AbortAttack.
    pub bow_vtbl: u32,
    /// The handler slot of each of [`OPTION_CMDS`].
    pub slots: [u32; 10],
}

/// Resolves the gameplay options' signatures and checks what they give against each other: the binder's
/// and the Bow service's vtables, the input set-up call, the flags, the mode layout and each command's
/// handler. `Err` says why the options stay off (each difference is logged).
pub fn check_options(
    img: &(impl Image + ?Sized),
    hdr: &Headers,
    f: &mut Found,
    log: &mut dyn FnMut(String),
) -> Result<OptionsPlan, &'static str> {
    if f.resolve(img, hdr, FIRST_OPTION..COUNT, log) != 0 {
        return Err("game code not found (game updated?), gameplay options off");
    }
    let binder = f.rva(Sig::BinderVtbl);
    let slot22 = ptr_rva(img, binder + 22 * 8).unwrap_or(-1);
    let slot31 = ptr_rva(img, binder + 31 * 8).unwrap_or(-1);
    let abs = |s: Sig| img.base() + u64::from(f.at(s));
    let (bow, bows) = find_pointers(img, hdr, 7, abs(Sig::BowEquipped), 10, Some(abs(Sig::BowAbort)));
    let mut differ = false;
    if slot22 != i64::from(f.at(Sig::BinderAdd)) || slot31 != i64::from(f.at(Sig::BinderFirst)) || bow.is_none()
        || f.value(Sig::SetupInputCall) != i64::from(f.at(Sig::MainCmds)) || !f.flags_ok() || !f.mode_ok()
    {
        log(format!("vtables: binder [22] RVA {slot22:#x}, expected {:#x}; binder [31] RVA {slot31:#x}, expected {:#x}; \
                     {bows} Bow vtables; input setup at RVA {:#x}, expected {:#x}; climb flag at +{:#x} in the climb \
                     state, input lock in forward: {}", f.at(Sig::BinderAdd), f.at(Sig::BinderFirst),
                    hex32(f.value(Sig::SetupInputCall)), f.at(Sig::MainCmds),
                    i64::from(f.at(Sig::Climbing)) - i64::from(f.at(Sig::ClimbState)),
                    i32::from(f.at(Sig::InputLock) == f.at(Sig::CmdForward))));
        log(format!("player mode: made at RVAs {:#x} and {:#x}, {} bytes, fields jump +{:#x}, slow +{:#x}, fast +{:#x}, \
                     leaning +{:#x}", hex32(f.value(Sig::ModeMake)), hex32(f.value(Sig::ModeMakeInit)),
                    f.value(Sig::ModeSize), hex32(f.value(Sig::ModeJump)), hex32(f.value(Sig::ModeSlow)),
                    hex32(f.value(Sig::ModeFast)), hex32(f.value(Sig::ModeLeaning))));
        differ = true;
    }
    let mut slots = [0; 10];
    for ((table, name, handler, _), slot) in OPTION_CMDS.iter().zip(slots.iter_mut()) {
        let found = command_slot(img, f.rva(*table), name);
        let target = found.and_then(|s| ptr_rva(img, s));
        if target != Some(i64::from(f.at(*handler))) {
            log(format!("command {name}: handler RVA {:#x}, expected {:#x}", target.unwrap_or(-1), f.at(*handler)));
            differ = true;
        }
        *slot = found.unwrap_or(0);
    }
    match bow {
        Some(bow_vtbl) if !differ => Ok(OptionsPlan { bow_vtbl, slots }),
        _ => Err("game code differs (game updated?), gameplay options off"),
    }
}

/// Skip Intro Logos and Skip Intro Movie: each (RVA, bytes, what a failure logs) the settings ask for, on
/// the game's own code that checks for -skipmovies. Each flag patches its own jump only, and one that fails
/// stops nothing else.
#[must_use]
pub fn movie_patches(f: &Found, logos: bool, intro: bool) -> Vec<(u32, &'static [u8], &'static str)> {
    let at = |s: Sig| f.at(s).saturating_add(MOVIE_JUMP);
    let mut p = Vec::new();
    if logos {
        p.push((at(Sig::SkipLogos), &LOGOS_SKIP[..], "startup logos not skipped"));
    }
    if intro {
        p.push((at(Sig::SkipIntro), &INTRO_SKIP[..], "intro movie not skipped"));
    }
    p
}

/// The 14-byte absolute jump (jmp *0(%rip); the target) a patch site goes through.
#[must_use]
pub fn thunk(target: u64) -> [u8; 14] {
    let mut t = [0xff, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    if let Some(dst) = t.get_mut(6..) {
        dst.copy_from_slice(&target.to_le_bytes());
    }
    t
}

/// The bytes that point a patch site (`len` bytes of whole instructions at `site`) at a thunk: op 0xe8
/// calls it (the site's caller returns there), 0xe9 jumps (the target returns for the site); the rest is
/// nops. `None` if the thunk is out of rel32 reach or `len` < 5.
#[must_use]
pub fn site_patch(site: u64, len: usize, op: u8, thunk: u64) -> Option<Vec<u8>> {
    let rel = i32::try_from(i128::from(thunk) - i128::from(site) - 5).ok()?;
    let mut p = vec![0x90; len];
    for (d, s) in p.get_mut(..5)?.iter_mut().zip(std::iter::once(op).chain(rel.to_le_bytes())) {
        *d = s;
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pe::{RawFile, Section, SCN_READ};

    #[test]
    fn pointers_up_to_the_end_of_a_section() {
        let section = Section { name: *b".rdata\0\0", va: 0, vsize: 32 * 8, raw_ptr: 0, raw_size: 0, characteristics: SCN_READ };
        let hdr = Headers {
            image_base: 0, size_of_image: 32 * 8, size_of_headers: 0, time_stamp: 0, imports: (0, 0), relocs: (0, 0),
            sections: vec![section],
        };
        for at in 0..=21u32 { // the table's slot 10 is the section's last at 21
            let mem: Vec<u8> =
                (0..32).flat_map(|i| u64::to_le_bytes(if i == at + 7 { 7 } else if i == at + 10 { 10 } else { 0 })).collect();
            assert_eq!(find_pointers(&RawFile(&mem), &hdr, 7, 7, 10, Some(10)), (Some(at * 8), 1), "slot {at}");
        }
    }

    #[test]
    fn every_signature_parses() {
        assert_eq!(SIGNATURES.len(), COUNT);
        assert_eq!(COUNT, 71);
        for s in &SIGNATURES {
            let p = Pattern::parse(s.pattern).unwrap_or_else(|| panic!("{}", s.name));
            assert!(p.len() >= 12);
        }
        assert_eq!(Sig::CreepHeld.index(), COUNT - 1);
        assert_eq!(Sig::SetupInputCall.signature().map(|s| s.name), Some("setup input call"));
    }

    #[test]
    fn scan_counts_like_c() {
        // One match is found, two count as two; a wildcard byte may differ.
        let p = Pattern::parse(SIGNATURES[Sig::Turn.index()].pattern).unwrap();
        let bytes = p.sample(0);
        let mut text = vec![0u8; 2 * MAX_LEN + 64];
        text[7..7 + p.len()].copy_from_slice(&bytes);
        let poll = Pattern::parse(SIGNATURES[0].pattern).unwrap();
        let r = scan(&text, &[p.clone(), poll.clone()]);
        assert_eq!(r, [(1, Some(7)), (0, None)]);
        let second = 7 + p.len() + 3;
        text[second..second + p.len()].copy_from_slice(&bytes);
        let r = scan(&text, &[p.clone(), poll]);
        assert_eq!(r[0], (2, Some(7)));
        // Overlapping matches count too.
        let q = Pattern::parse("aa aa aa").unwrap();
        assert_eq!(scan(&[0xaa; 5], &[q])[0], (3, Some(0)));
    }

    #[test]
    fn patches() {
        let p = site_patch(0x1000, 7, 0xe9, 0x2000).unwrap();
        assert_eq!(p, [0xe9, 0xfb, 0x0f, 0, 0, 0x90, 0x90]);
        assert!(site_patch(0, 5, 0xe8, 0x1_0000_0000).is_none());
        assert_eq!(thunk(0x1122_3344_5566_7788)[..6], [0xff, 0x25, 0, 0, 0, 0]);
        assert_eq!(thunk(0x1122_3344_5566_7788)[6..], 0x1122_3344_5566_7788u64.to_le_bytes()[..]);
    }

    #[test]
    fn known_layout_checks() {
        let f = Found::known();
        assert!(f.mode_ok());
        let mut f = Found::known();
        f.set(Sig::ModeSlow, 0, 0x4b); // the same as jump
        assert!(!f.mode_ok());
    }
}
