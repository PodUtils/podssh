#!/usr/bin/env python3
"""A 64-bit Windows program must have no 32-bit base relocation: FILE... or --self-test

Windows loads a program at an address of its own choice, and adds the distance
to each place that the relocations name. In a 64-bit program such a place holds
64 bits (type 10, DIR64). A linker of mingw wrote type 3 (HIGHLOW) for the
32-bit offsets of thread-local variables, which are no addresses: the program
then crashed at each start on Windows (0xC0000005). Wine loads a program at its
preferred address, where the distance is 0, so it showed nothing.

Exit code 0: each file is right; 1: a wrong relocation, or no relocation at all
in a program that says it can be moved; 2: a file is no 64-bit PE.
"""
import struct
import sys

ABSOLUTE, HIGHLOW, DIR64 = 0, 3, 10
DYNAMIC_BASE, RELOCS_STRIPPED = 0x40, 0x1


class NotOne(Exception):
    """The file is no 64-bit PE, or is cut short."""


def relocations(data):
    """The base relocations by type, the first wrong ones as (rva, section), and whether the program can be moved."""
    if data[:2] != b"MZ":
        raise NotOne("no MZ header")
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe:pe + 4] != b"PE\0\0":
        raise NotOne("no PE header")
    count, optional = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
    flags, head = struct.unpack_from("<H", data, pe + 22)[0], pe + 24
    if struct.unpack_from("<H", data, head)[0] != 0x20B:
        raise NotOne("no 64-bit program")
    moves = bool(struct.unpack_from("<H", data, head + 70)[0] & DYNAMIC_BASE) and not flags & RELOCS_STRIPPED
    sections = []
    for i in range(count):
        at = head + optional + 40 * i
        size, start, stored, raw = struct.unpack_from("<IIII", data, at + 8)
        sections.append((data[at:at + 8].rstrip(b"\0").decode("latin-1"), start, max(size, stored), raw))

    def section(rva):
        found = [s for s in sections if s[1] <= rva < s[1] + s[2]]
        if not found:
            raise NotOne(f"the address {rva:#x} is in no section")
        return found[0]

    rva, total = struct.unpack_from("<II", data, head + 112 + 5 * 8)
    kinds, wrong = {}, []
    if not total:
        return kinds, wrong, moves
    at = section(rva)
    at = at[3] + rva - at[1]
    stop = at + total
    while at + 8 <= stop:
        page, size = struct.unpack_from("<II", data, at)
        if size < 8 or at + size > stop:
            raise NotOne(f"a block of relocations of {size} bytes")
        for where in range(at + 8, at + size - 1, 2):
            entry = struct.unpack_from("<H", data, where)[0]
            kind = entry >> 12
            kinds[kind] = kinds.get(kind, 0) + 1
            if kind not in (ABSOLUTE, DIR64):
                wrong.append((page + (entry & 0xFFF), section(page)[0], kind))
        at += size
    return kinds, wrong, moves


def planted(kind, moves=True):
    """A PE of one section with one relocation of `kind`, or with none."""
    head, optional, section = 0x40, 0xF0, 0x200
    data = bytearray(0x400)
    data[:2] = b"MZ"
    struct.pack_into("<I", data, 0x3C, head)
    data[head:head + 4] = b"PE\0\0"
    struct.pack_into("<HH", data, head + 4, 0x8664, 1)
    struct.pack_into("<H", data, head + 20, optional)
    struct.pack_into("<H", data, head + 24, 0x20B)
    struct.pack_into("<H", data, head + 24 + 70, DYNAMIC_BASE if moves else 0)
    struct.pack_into("<8sIIII", data, head + 24 + optional, b".text", 0x200, 0x1000, 0x200, section)
    if kind is not None:
        struct.pack_into("<II", data, head + 24 + 112 + 5 * 8, 0x1100, 12)
        struct.pack_into("<IIHH", data, section + 0x100, 0x1000, 12, kind << 12 | 8, ABSOLUTE)
    return bytes(data)


def self_test():
    """Each planted file is judged as it must be."""
    for kind, moves, right, wrong in [(DIR64, True, 1, 0), (HIGHLOW, True, 0, 1), (None, True, 0, 0), (None, False, 0, 0)]:
        kinds, found, can = relocations(planted(kind, moves))
        assert (kinds.get(DIR64, 0), len(found), can) == (right, wrong, moves), (kind, moves, kinds, found, can)
    for data in [b"", b"\x7fELF", planted(DIR64)[:0x50]]:
        try:
            relocations(data)
        except (NotOne, struct.error):
            continue
        raise AssertionError(f"{data[:8]} is taken for a program")
    print("check-pe-relocs: the self-test: 4 planted programs and 3 other files")
    return 0


def main(files):
    if files == ["--self-test"]:
        return self_test()
    if not files:
        print(__doc__)
        return 2
    code = 0
    for name in files:
        try:
            with open(name, "rb") as file:
                kinds, wrong, moves = relocations(file.read())
        except (NotOne, OSError, struct.error) as why:
            print(f"check-pe-relocs: {name}: {why}", file=sys.stderr)
            return 2
        right = kinds.get(DIR64, 0)
        if wrong:
            first = ", ".join(f"{rva:#x} in {where}, type {kind}" for rva, where, kind in wrong[:3])
            print(f"check-pe-relocs: {name}: {len(wrong)} wrong base relocations ({first}): it crashes at its start "
                  "on Windows", file=sys.stderr)
            code = 1
        elif moves and not right:
            print(f"check-pe-relocs: {name}: it says that it can be moved, and has no relocation", file=sys.stderr)
            code = 1
        else:
            print(f"check-pe-relocs: {name}: {right} base relocations of 64 bits, none wrong")
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
