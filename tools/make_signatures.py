#!/usr/bin/env python3
# SPDX-License-Identifier: MPL-2.0
"""Makes the byte signatures mousefix.c finds the game's code and data with, from a known exe.

Usage: tools/make_signatures.py Thief1Remastered.exe > signatures.inc

Each entry below names an address in the exe this was made for (Steam build 27108750): where a
signature starts and, for data, the instruction whose RIP-relative operand (or call target) gives the
address. A signature is that code with every rel32 displacement wildcarded, grown an instruction at a
time until it matches once in .text. The C side requires exactly one match per signature, decodes the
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
    ("POLL", 0x184546, 0x184546, 6),            # call [SDL_GetRelativeMouseState]: site, IAT slot
    ("AXIS_X", 0x95CB9D, None, 17),
    ("AXIS_Y", 0x95CCA1, None, 18),
    ("TURN_DIVISOR", 0x195D40, 0x195D4C, 18),   # mov eax, 0x6000 ... idiv [head_speed]
    ("TURN", 0x195D66, None, 28),
    ("FOV", 0x57002F, 0x57002F, 8),             # movsd xmm2, [1.0]
    ("ZOOM", 0x570051, 0x570051, 8),            # movss [zoom], xmm0
    ("RML_VTBL", 0x5AE3FC, 0x5AE3FC, 7),        # lea rax, [kexShock2RmlFileInterface vtable]
    ("RML_OPEN", 0x1EE1A0, None, 16),
    ("RML_CLOSE", 0x333B0, None, 16),
    # gameplay options
    ("SETUP_INPUT_CALL", 0x49B639, 0x49B639, 5),
    ("MAIN_CMDS", 0x4981D0, 0x4981FB, 0x32),    # setup_input: lea rdx, [main command table]
    ("WEAPON_CMDS", 0x447637, 0x447637, 7),
    ("BOW_ZOOM_FN", 0x4541D0, None, 16),
    ("CMD_BLOCK", 0x446A10, None, 16),
    ("CMD_USE", 0x446A80, None, 16),
    ("CMD_JUMP", 0x497870, None, 16),
    ("CMD_LEANLEFT", 0x497440, None, 16),
    ("CMD_LEANRIGHT", 0x4975C0, None, 16),
    ("CMD_LEANFORWARD", 0x497740, None, 16),
    ("CMD_CREEPON", 0x497C40, None, 16),
    ("SWORD_SPEED_A", 0x456F85, None, 10),      # head_speed = 0x3000 at a block start
    ("SWORD_SPEED_B", 0x45757C, None, 10),      # and at its end
    ("BOW_EQUIPPED", 0x44F0A0, None, 16),
    ("BOW_ABORT", 0x44F0F0, None, 16),
    ("BOW_SERVICE", 0x2E07A8, 0x2E07A8, 7),
    ("BINDER", 0x15FC26, 0x15FC26, 7),
    ("BINDER_VTBL", 0x49ABFE, 0x49ABFE, 7),
    ("BINDER_ADD", 0x9A2D20, None, 16),
    ("CONFIG_SET", 0x9488E0, None, 16),
    ("ON_GROUND", 0x5170A0, None, 16),
]
# data the gameplay options read: a referencing instruction is picked, inside the bow zoom update if
# it has one
DATA = [
    ("PLAYER", 0xF71EB78), ("PLAYER_MODE", 0xF71EB80), ("BOW_ATTACK", 0xF649F8), ("SWORD_OUT", 0xF64C8C),
    ("BLOCK_QUEUED", 0xF64C98), ("BLOCKING", 0xF64CA8), ("BOW_ZOOM_ON", 0xF649C4), ("BOW_ZOOM", 0xF649C0),
    ("ARM_TIME", 0xF71EBA8), ("CAMERA", 0xF71EB70), ("NOW_MS", 0x19DAF50), ("ZOOM_OUT_START", 0xF7224C4),
    ("ZOOM_OUT_FROM", 0xF7224C8),
]
PREFER = (0x4541D0, 0x4542EC)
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
    m = re.search(r"# 0x([0-9a-f]+)", text)
    if m and "rip" in text:
        disp = struct.pack("<i", int(m.group(1), 16) - BASE - (rva + len(b)))
        at = b.find(disp, 1)
        assert at > 0, text
        pat[at:at + 4] = [None] * 4
    elif b[0] in (0xE8, 0xE9) and len(b) == 5 or b[0] == 0x0F and 0x80 <= b[1] <= 0x8F and len(b) == 6:
        pat[-4:] = [None] * 4
    return pat


def count(text, pat):
    rx = re.compile(b"".join(b"." if c is None else re.escape(bytes([c])) for c in pat), re.S)
    return sum(1 for _ in rx.finditer(text))


def operand(exe, rva):
    """(offset of the rel32 in the instruction at rva, its length, the RVA it gives)."""
    insn = disasm(exe, rva, 16)[0]
    pat = masked(insn)
    assert None in pat, insn
    at = pat.index(None)
    return at, len(pat), rva + len(pat) + struct.unpack_from("<i", insn[1], at)[0]


def signature(exe, text, start, cover):
    pat = []
    for insn in disasm(exe, start, MAX_LEN):
        pat += masked(insn)
        if len(pat) >= max(cover, 12) and count(text, pat) == 1:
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
    print("/* SPDX-License-Identifier: MPL-2.0 */")
    print("/* Generated by tools/make_signatures.py from the exe with PE time stamp %#x; do not edit. */" % stamp)
    print("enum {\n    " + ",\n    ".join("SIG_" + o[0] for o in out) + ",\n    SIG_COUNT\n};")
    print("static const Signature signatures[SIG_COUNT] = {")
    for name, pat, at, (disp, length, rva) in out:
        sig = " ".join("??" if c is None else "%02x" % c for c in pat)
        print('    {"%s", %d, %d, %d, %#x,\n     "%s"},' % (name.lower().replace("_", " "), at, disp, length, rva, sig))
    print("};")


main()
