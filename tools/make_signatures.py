#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Makes the byte signatures the mod (crates/mousefix-core) finds the game's code and data with, from a known exe.

Usage: tools/make_signatures.py Thief1Remastered.exe > crates/mousefix-core/src/signatures.rs

Each entry below names an address in the exe this was made for (Steam build 27330325): where a
signature starts and, for data, the instruction whose RIP-relative operand (or call target) gives the
address, or whose displacement gives the offset of a field. A signature is that code with every rel32
displacement (and those field offsets) wildcarded, grown an instruction at a
time until it has MIN_FIXED fixed bytes and matches once in .text, counted overlapping as the scanner
(crates/mousefix-core/src/sig.rs) counts. The mod requires exactly one match per signature, decodes the
operand, and checks the result lands in the right kind of section. After a game update, find the new
addresses (the old signatures that still match help), edit SPEC and run this again.
"""
import re
import struct
import subprocess
import sys

BASE = 0x140000000
# name, start RVA, RVA of the instruction to decode (None: the start is the value), bytes it must cover
SPEC = [
    # core: mouse, FOV, menu
    ("POLL", 0x184876, 0x184876, 6),            # call [SDL_GetRelativeMouseState]: site, IAT slot
    ("AXIS_X", 0x95DFFD, None, 17),
    ("AXIS_Y", 0x95E101, None, 18),
    ("TURN_DIVISOR", 0x196070, 0x19607C, 18),   # mov eax, 0x6000 ... idiv [head_speed]
    ("TURN", 0x196096, None, 28),
    ("FOV", 0x57144F, 0x57144F, 8),             # movsd xmm2, [1.0]
    ("ZOOM", 0x571471, 0x571471, 8),            # movss [zoom], xmm0
    ("RML_VTBL", 0x5AF82C, 0x5AF82C, 7),        # lea rax, [kexShock2RmlFileInterface vtable]
    ("RML_OPEN", 0x1EE4D0, None, 16),
    ("RML_CLOSE", 0x33530, None, 16),
    # gameplay options
    ("SETUP_INPUT_CALL", 0x49CA69, 0x49CA69, 5),
    ("MAIN_CMDS", 0x499600, 0x49962B, 0x32),    # setup_input: lea rdx, [main command table]
    ("WEAPON_CMDS", 0x4488F7, 0x4488F7, 7),
    ("BOW_ZOOM_FN", 0x455490, None, 16),
    ("CMD_BLOCK", 0x447CD0, None, 16),
    ("CMD_USE", 0x447D40, None, 16),
    ("CMD_JUMP", 0x498CA0, None, 16),
    ("CMD_LEANLEFT", 0x498870, None, 16),
    ("CMD_LEANRIGHT", 0x4989F0, None, 16),
    ("CMD_LEANFORWARD", 0x498B70, None, 16),
    ("CMD_CREEPON", 0x499070, None, 16),
    ("BOW_EQUIPPED", 0x450360, None, 16),
    ("BOW_ABORT", 0x4503B0, None, 16),
    ("BOW_SERVICE", 0x2E1A68, 0x2E1A68, 7),
    ("BINDER", 0x15FF56, 0x15FF56, 7),
    ("BINDER_VTBL", 0x49C02E, 0x49C02E, 7),
    ("BINDER_ADD", 0x9A4180, None, 16),
    ("CONFIG_SET", 0x949D40, None, 16),
    ("ON_GROUND", 0x5184C0, None, 16),
    ("CMD_FORWARD", 0x497810, None, 16),
    ("CLIMB_STATE", 0x497750, None, 16),        # refreshes the climbing flag (crouch and jump call it first)
    ("CLIMB_BREAK", 0x4DF330, None, 16),        # (obj, push, 0): ends a climb; crouch_unmount passes push 0
    ("CLIMB_GRAB", 0x4DFBA0, None, 16),         # (obj): grabs a rope or ladder touched; 0 if none
    ("CMD_JOYFORWARD", 0x497A60, None, 16),
    ("CMD_RUNON", 0x499150, None, 16),
    # forward again, through its checks: cmp [mode+0x24], 7 (input off), then cmp [input lock], 0
    ("INPUT_LOCK", 0x497810, 0x497848, 0x45),
    ("BINDER_FIRST", 0x9A4860, None, 16),       # the first key a command is bound to
    # the binder's key capture: the filter call at +0x1e and je to its end, and its exit that waits on
    ("CAPTURE_FILTER", 0x95B4D6, 0x95B4F8, 0x28),
    ("CAPTURE_KEEP", 0x95B794, None, 16),
    ("BIND_ROW", 0x280E73, 0x280E79, 13),       # a binding row begins to wait for a key: mov [row], rbx
    ("BIND_STARTED", 0x280F71, 0x280F76, 13),   # and movsd [start time], xmm0
    ("BIND_REDRAW", 0x280620, None, 16),
    # fields (see FIELDS): the key's name in the capture's frame, the modifiers held in the binder context
    ("CAPTURE_NAME", 0x95B4D6, 0x95B4F0, 0x28),
    ("CAPTURE_MODS", 0x95B794, 0x95B794, 16),
    # and a binding row's label, command and filter, where the row draws itself
    ("ROW_LABEL", 0x280765, 0x280765, 16),
    ("ROW_COMMAND", 0x280813, 0x280813, 0x1A),
    ("ROW_FILTER", 0x280813, 0x280826, 0x1A),
    # CheckParm("-skipmovies"), test eax, eax, and the jump at +0x16: startup logos, intro movie
    ("SKIP_LOGOS", 0x15F579, None, 0x18),
    ("SKIP_INTRO", 0x4380C5, None, 0x18),
    # the two calls that make the player's mode (a load, a mission start), and the size it is allocated
    ("MODE_MAKE", 0x1A0A98, 0x1A0A98, 5),
    ("MODE_MAKE_INIT", 0x1A0F2A, 0x1A0F2A, 5),
    ("MODE_SIZE", 0x1A1F10, 0x1A1F35, 0x2A),    # make_mode: mov edx, <size>; call operator new
    # fields of the mode (see FIELDS), each right after the load of the mode pointer
    ("MODE_JUMP", 0x498CF1, 0x498CF8, 0),       # jump: mov byte [rax+<jump held>], 1
    ("MODE_SLOW", 0x497AC0, 0x497AF5, 0),       # joyforward: mov [rcx+<half or double speed>], al
    ("MODE_FAST", 0x497AC0, 0x497AFA, 0),       # mov byte [rcx+<double speed>], 0
    ("MODE_LEANING", 0x4988F2, 0x4988F9, 0),    # leanleft: cmp byte [rbx+<leaning>], 0
]
# data the gameplay options read: a referencing instruction is picked, inside the bow zoom update if
# it has one
DATA = [
    ("PLAYER", 0xF721CF8), ("PLAYER_MODE", 0xF721D00), ("BOW_ATTACK", 0xF679E0), ("SWORD_OUT", 0xF67C7C),
    ("BLOCK_QUEUED", 0xF67C88), ("BLOCKING", 0xF67C98), ("BOW_ZOOM_ON", 0xF679B0), ("BOW_ZOOM", 0xF679AC),
    ("ARM_TIME", 0xF721D1C), ("CAMERA", 0xF721CF0), ("NOW_MS", 0x19DE0C0), ("ZOOM_OUT_START", 0xF725630),
    ("ZOOM_OUT_FROM", 0xF725634), ("CLIMBING", 0x19C8048), ("CREEP_HELD", 0xF725A94),
]
# instructions whose displacement (or immediate) is the offset or size of a field: {RVA: bytes in it, at
# the instruction's end, or (bytes, where they start)}. It is wildcarded like a rel32, and a SPEC entry
# that decodes one of these gives the value, not an RVA
FIELDS = {0x95B4F0: 1, 0x95B794: 4, 0x280765: 4, 0x280813: 4, 0x28081F: 4, 0x280826: 4,
          0x1A1F35: (4, 1), 0x498CF8: (1, 2), 0x497AF5: 1, 0x497AFA: (1, 2), 0x4988F9: (1, 2)}
MIN_FIXED = 12  # bytes a signature has besides its wildcards: fewer could match other code after an update
PREFER = (0x455490, 0x4555AC)
MAX_LEN = 400  # the lean commands differ only far in


def sections(exe):
    data = open(exe, "rb").read()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    count = struct.unpack_from("<H", data, pe + 6)[0]
    opt = struct.unpack_from("<H", data, pe + 20)[0]
    out = []
    for i in range(count):
        s = pe + 24 + opt + 40 * i
        name = data[s:s + 8].rstrip(b"\0").decode("latin-1")
        vsize, va, rsize, raw = struct.unpack_from("<IIII", data, s + 8)
        out.append((name, va, vsize, raw, rsize))
    return data, out


def disasm(exe, rva, length):
    """[(rva, bytes, text)] for the instructions from rva on."""
    text = subprocess.run(["objdump", "-d", "-M", "intel", "--insn-width=16", "-j", ".text",
                           "--start-address=%#x" % (BASE + rva), "--stop-address=%#x" % (BASE + rva + length + 16),
                           exe], capture_output=True, text=True, check=True).stdout
    out = []
    for line in text.splitlines():
        m = re.match(r"\s*([0-9a-f]+):\t((?:[0-9a-f]{2} )+)\s*\t?(.*)", line)
        if m:
            out.append((int(m.group(1), 16) - BASE, bytes.fromhex(m.group(2).replace(" ", "")), m.group(3)))
    return out


def masked(insn):
    """Bytes of one instruction, None where a rel32 displacement or call/jump target is."""
    rva, b, text = insn
    pat = list(b)
    if rva in FIELDS:
        size, at = field(rva, len(b))
        pat[at:at + size] = [None] * size
        return pat
    m = re.search(r"# 0x([0-9a-f]+)", text)
    if m and "rip" in text:
        disp = struct.pack("<i", int(m.group(1), 16) - BASE - (rva + len(b)))
        at = b.find(disp, 1)
        assert at > 0, text
        pat[at:at + 4] = [None] * 4
    elif b[0] in (0xE8, 0xE9) and len(b) == 5 or b[0] == 0x0F and 0x80 <= b[1] <= 0x8F and len(b) == 6:
        pat[-4:] = [None] * 4
    return pat


def field(rva, length):
    """(bytes, where they start) of the field value in the instruction at rva, length bytes long."""
    f = FIELDS[rva]
    return f if isinstance(f, tuple) else (f, length - f)


def count(text, pat):
    """Matches of pat in text, overlapping ones too (a lookahead), as the mod's scanner counts them."""
    rx = re.compile(b"(?=" + b"".join(b"." if c is None else re.escape(bytes([c])) for c in pat) + b")", re.S)
    return sum(1 for _ in rx.finditer(text))


def operand(exe, rva):
    """(offset of the rel32 in the instruction at rva, its length, the RVA it gives); for a field, the
    displacement's place, its length and the offset it holds."""
    insn = disasm(exe, rva, 16)[0]
    pat = masked(insn)
    assert None in pat, insn
    at = pat.index(None)
    if rva in FIELDS:
        size = field(rva, len(pat))[0]
        return at, size, struct.unpack_from({1: "<b", 4: "<i"}[size], insn[1], at)[0]
    return at, len(pat), rva + len(pat) + struct.unpack_from("<i", insn[1], at)[0]


def signature(exe, text, start, cover):
    pat = []
    for insn in disasm(exe, start, MAX_LEN):
        pat += masked(insn)
        if len(pat) >= max(cover, 12) and len(pat) - pat.count(None) >= MIN_FIXED and count(text, pat) == 1:
            return pat
        if len(pat) >= MAX_LEN:
            break
    return None


def refs_to(exe, target):
    dump = subprocess.run(["objdump", "-d", "-M", "intel", "--no-show-raw-insn", "-j", ".text", exe],
                          capture_output=True, text=True, check=True).stdout
    needle = "# %#x" % (BASE + target)
    return [int(l.split(":")[0], 16) - BASE for l in dump.splitlines() if l.endswith(needle)]


def main():
    exe = sys.argv[1]
    data, secs = sections(exe)
    tsec = next(s for s in secs if s[0] == ".text")
    text = data[tsec[3]:tsec[3] + tsec[4]]
    out = []
    for name, start, ref, cover in SPEC:
        pat = signature(exe, text, start, cover if ref is None else max(cover, ref - start + 7))
        assert pat, name
        out.append((name, pat, -1 if ref is None else ref - start, (0, 0, start) if ref is None else operand(exe, ref)))
    for name, target in DATA:
        refs = sorted(refs_to(exe, target), key=lambda r: not PREFER[0] <= r < PREFER[1])
        for r in refs:
            pat = signature(exe, text, r, 7)
            if pat:
                out.append((name, pat, 0, operand(exe, r)))
                break
        else:
            sys.exit("no unique signature for " + name)
    stamp = struct.unpack_from("<I", data, struct.unpack_from("<I", data, 0x3C)[0] + 8)[0]
    print("// SPDX-License-Identifier: MPL-2.0")
    print("//! The byte signatures of the game's code and data (see sig.rs).")
    print("// Generated by tools/make_signatures.py from the exe with PE time stamp %#x; do not edit." % stamp)
    print("use crate::sig::{Signature, Site};")
    print()
    print("/// The game's code and data the module finds, in the order of `SIGNATURES`.")
    print("#[derive(Clone, Copy, PartialEq, Eq, Debug)]")
    print("#[repr(usize)]")
    print("pub enum Sig {")
    for o in out:
        print("    /// %s" % o[0].lower().replace("_", " "))
        print("    %s," % "".join(w.capitalize() for w in o[0].split("_")))
    print("}")
    print()
    print("/// How many signatures there are.")
    print("pub const COUNT: usize = %d;" % len(out))
    print()
    print("/// Each signature: its name for the log, what it gives, its value in Steam build 27330325, its bytes.")
    print("pub const SIGNATURES: [Signature; COUNT] = [")
    for name, pat, at, (disp, length, rva) in out:
        if at < 0:
            site = "Site::Place"
        elif length > 4:
            site = "Site::Rel32 { at: %d, disp: %d, len: %d }" % (at, disp, length)
        else:
            site = "Site::Field { at: %d, disp: %d, size: %d }" % (at, disp, length)
        sig = " ".join("??" if c is None else "%02x" % c for c in pat)
        print("    Signature {")
        print('        name: "%s",' % name.lower().replace("_", " "))
        print("        site: %s," % site)
        print("        known: %#x," % rva)
        print('        pattern: "%s",' % sig)
        print("    },")
    print("];")

main()
