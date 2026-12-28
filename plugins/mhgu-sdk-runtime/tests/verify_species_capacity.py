"""GU 1.4 ARM32 replay of sparse species layouts, batch registration and Hunter's Notes."""

import argparse
import struct

from unicorn.arm_const import UC_ARM_REG_R2, UC_ARM_REG_R4

from gu_replay import MANAGER, PLAYER, QUEST, SDK_NRO, StrictGame
from verify_monster_rewards import ELF, SPECIES_HOOKS
from verify_species_variants import alloc_cstr, alloc_keys, find_service, pack_reg, path_hash

DIRECTORY, RETAIL = 0x1839618, 0x1732A68
INIT, BUILD, DRAW, ROW, DETAIL, PAGES = 0x5AEC2C, 0x5B0B48, 0x5B083C, 0x5B0CF4, 0x5B20B0, 0x5B2BE0
NOTE_HOOKS = {INIT, BUILD, DRAW, ROW, DETAIL}
SLOTS = [i for i in range(51) if i not in (35, 36)]
CUSTOM = 244
STOCK_NOTES = 123


def method(g, table, offset, fn):
    address = g.alloc(4)
    g.put(table + offset, address)
    g.stub(address, fn)


def boot(all_notes=False):
    g = StrictGame(ELF)
    if all_notes:
        # The replay's bump allocator never reuses freed blocks. Give it
        # room for the vtables and descriptors of every available ID.
        g.cpu.mem_map(0x3000000, 0x1000000)
        g.next = 0x3000000
    g.grid_hooks |= NOTE_HOOKS | {0x55BC4C, 0x55BAC0, 0x152960, 0x551E1C}
    g.inline_hooks |= SPECIES_HOOKS | g.grid_hooks
    g.cpu.hook_del(g.traps.pop(0x264240))
    g.put(DIRECTORY, RETAIL)
    g.put(0x18533F8, g.alloc(16))
    g.put(0x18533F8 + 24, 0x3000)
    scene = g.alloc(256)
    g.put(0x188CA48, scene)
    g.cpu.mem_write(scene + 165, b"\x01")
    heap, vt = g.alloc(32), g.alloc(64)
    g.put(heap, vt)
    g.stub(0x7AA47C, lambda *_: heap)
    method(g, vt, 32, lambda _, size, *_args: g.alloc(max(size, 65536)))

    def constructor(actor, *_):
        g.put(actor, 0x1734D44)
        g.put(actor + 5160, g.alloc(24576))
        return actor

    g.stub(0xC9CF0, constructor)
    g.stub(0xC067EC, lambda *_: 0)
    g.stub(0x887660, lambda *_: 0)
    exports = g.load(SDK_NRO, 0x6000000)
    g.run(exports["forge_onLoad"], MANAGER)
    g.run(exports["forge_onInit"], MANAGER)
    assert not (NOTE_HOOKS | SPECIES_HOOKS).intersection(g.hooks)
    assert g.run(0x50B64, 57) == 44
    api = find_service(g, b"mhgu::MonsterRegistryV2", b"MGR2")
    assert api == find_service(g, b"mhgu::MonsterRegistryV1", b"MGR1")
    return g, api, vt


def layout(n):
    return 136 + n if n <= 117 else ((n - 117) << 8) | 0xFE


def asset(n, slot):
    return f"enemy\\capacity{n:03d}\\asset{slot:02d}"


def species(g, n):
    return pack_reg(
        g, species_id=0xC00 + n, base_kind=0, name_kind=1,
        names=[0, alloc_cstr(g, f"Monster {n}")], icon_kind=1, icon_tile=n % 196,
        hunter_rank_points=1000 + n, alerts_mode=1,
        keys=alloc_keys(g, [(s, asset(n, s)) for s in SLOTS]),
    )


def clone(g, mid):
    return pack_reg(g, species_id=mid, base_kind=0, resource_kind=1, resource_template=57,
                    icon_kind=1, icon_tile=71, keys=alloc_keys(g, []))


def note(g, api, mid, n, after_hunt=False):
    raw = g.alloc(80)
    # Family 12 and 10 use name-group rows 253 and 254 respectively.
    g.cpu.mem_write(raw, struct.pack("<H4B2x", mid, after_hunt, 10 if n % 2 else 12, 1, 0))
    g.put(raw + 12, alloc_cstr(g, f"Ecology {n}"))
    g.put(raw + 48, alloc_cstr(g, f"Tips {n}"))
    assert g.run(g.get(g.get(api + 4)), raw) == 0


def reject_pair(g, api, first, second, status):
    batch, failed = g.alloc(136), g.alloc(4)
    for i, raw in enumerate((first, second)):
        g.cpu.mem_write(batch + i * 68, bytes(g.cpu.mem_read(raw, 68)))
    assert g.run(g.get(api + 8), batch, 2, failed) == status and g.get(failed) == 1
    for raw in (first, second):
        mid = g.half(raw)
        assert not g.run(g.get(g.get(api) + 8), mid) and g.run(0x50B64, mid) == 0xFFFFFFFF


def register_rows(g, api):
    register, registered = g.get(g.get(api)), g.get(g.get(api) + 8)
    word, mask = g.alloc(4), g.alloc(4)

    def bit(row):
        result = g.run(0x551E1C, row, word, mask)
        return result, g.get(word), g.get(mask)

    raw_fe = (1 << 30, 7, 1 << 30)
    assert bit(254) == raw_fe
    native = bytes(g.cpu.mem_read(RETAIL, 137 * 4))
    # A conflict on the last actor must not install the first actor's hooks or DTI.
    first, second = species(g, 1), species(g, 2)
    for raw in (first, second):
        g.cpu.mem_write(raw + 11, b"\x02")
        g.put(raw + 16, 198)
        g.put(raw + 20, alloc_cstr(g, "icons\\same"))
    reject_pair(g, api, first, second, 1)
    reject_pair(g, api, first, first, 1)
    bad_template = pack_reg(g, species_id=0xC02, base_kind=1, base_template=0xC03,
                            resource_kind=1, resource_template=57, keys=alloc_keys(g, []))
    reject_pair(g, api, first, bad_template, 2)
    assert not (SPECIES_HOOKS | NOTE_HOOKS).intersection(g.hooks)
    assert g.run(register, clone(g, 0xB01)) == 0
    assert g.get(DIRECTORY) == RETAIL and bit(254) == raw_fe
    assert not NOTE_HOOKS.intersection(g.hooks)
    for n in range(1, CUSTOM + 1):
        if n == CUSTOM:
            # The first of these two would fit. Reject both before any DTI, hooks or row writes.
            reject_pair(g, api, species(g, n), species(g, n + 1), 2)
            assert not g.get(g.get(DIRECTORY) + 4 * layout(n))

        mid, row = 0xC00 + n, layout(n)
        raw = species(g, n)
        assert g.run(register, raw) == 0 and g.run(0x50B64, mid) == row
        assert g.run(registered, mid) and g.run(0x264240, 0, row) == 1000 + n
        assert g.string(g.run(0x55BC4C, 0, 3, row)) == f"Monster {n}"
        assert g.string(g.run(0x55BAC0, 0, 0, 3, row)) == f"Monster {n}"
        assert bit(row) == (0, 0, 0)
        assert bit(254) == (raw_fe if n <= 117 else (0, 0, 0))
        table = g.get(DIRECTORY)
        if n == 1:
            direct = table
            assert g.allocs[direct] == 1024
        if n <= 117:
            assert table == direct
        if n == 118:
            large = table
            assert large != direct and g.allocs[large] == 128 * 1024
            assert g.cpu.mem_read(large, 1024) == g.cpu.mem_read(direct, 1024)
        if n >= 118:
            assert table == large
        if n in (117, 118, 119, 244):
            assert g.run(register, raw) == 0
            actor = g.run(0x4EBCC, mid, 0, 0, 0, 0, 0)
            assert g.get(actor + 46576) == mid
            assert g.cpu.mem_read(actor + 46582, 1)[0] == row & 255
            g.cpu.reg_write(UC_ARM_REG_R4, actor)
            g.run(0xACB1C, 0, 0, 0, 0, until=0xACB28)
            assert g.cpu.reg_read(UC_ARM_REG_R2) == 0
            assert g.run(0x3A3930, QUEST, mid) == 0
            before = g.get(QUEST + 5752)
            records = bytes(g.cpu.mem_read(QUEST + 272, 137 * 8))
            g.cpu.mem_write(QUEST + 236, struct.pack("<IHH", 9, mid, 1))
            assert g.run(0x3A75C8, QUEST, mid, n % 2, 123, 0) == 1
            assert g.run(0x3A3930, QUEST, mid) == 1
            assert g.get(QUEST + 5752) - before == 1000 + n
            assert g.cpu.mem_read(QUEST + 272, 137 * 8) == records
        note(g, api, mid, n)

    assert g.run(register, species(g, 245)) == 2 and not g.run(registered, 0xCF5)
    assert bit(255) == (1 << 31, 7, 1 << 31) and bit(44) == (4096, 1, 4096)
    assert g.cpu.mem_read(large, len(native)) == g.cpu.mem_read(RETAIL, len(native)) == native
    assert g.run(0x50B64, 57) == 44
    directory = struct.unpack("<32768I", g.cpu.mem_read(large, 128 * 1024))
    assert {i for i in range(137, len(directory)) if directory[i]} == {layout(i) for i in range(1, 245)}
    # Native reuse must work even at the layout cap. Make the final index exceed u8.
    for i in range(1, 14):
        mid = 0xD00 + i
        assert g.run(register, clone(g, mid)) == 0 and g.run(0x50B64, mid) == 44
        note(g, api, mid, CUSTOM + i, after_hunt=(i >= 12))
    assert NOTE_HOOKS <= g.hooks.keys()
    assert not any("ROW01" in message for _, message in g.logs)
    return directory


def resources(g, directory):
    cache, vt = g.alloc(4), g.alloc(64)
    g.put(0x2126A64, cache)
    g.put(cache, vt)
    seen = []
    method(g, vt, 56, lambda _c, _l, h, t: (seen.append((h, t)), 0xCAFEBABE)[1])
    keys = set()
    for n in range(1, CUSTOM + 1):
        entry = directory[layout(n)]
        code = layout(n) if n <= 117 else n - 118
        for slot in SLOTS:
            key = g.get(entry + 4 * slot)
            assert key == 0x40000000 | (code << 8) | slot and key not in keys
            keys.add(key)
            assert g.run(0x152960, 0, key) == 0xCAFEBABE
            assert seen[-1][0] == path_hash(asset(n, slot)), (n, slot)
            if slot == 0:
                assert seen[-1][1] == 0x58A15856
        if n in (117, 118, 119, 244):
            loader = g.alloc(256)
            g.put(loader + 4, 0xC00 + n)
            start = len(seen)
            assert g.run(0x4A858, loader) == 1
            assert seen[start] == (path_hash(asset(n, 0)), 0x58A15856)
    assert len(keys) == 11956
    for key in (0x40007F00, 0x40008800, 0x4000FE00, 0x4000FF00, 0x40000024, 0x40000033, 0x40010000):
        assert g.run(0x152960, 0, key) == 0
    native = g.get(directory[44])
    assert g.run(0x152960, 0, native) == 0xCAFEBABE
    assert seen[-1] == (g.get(0x15A0CE0 + 8 * native), g.get(0x15A0CE4 + 8 * native))
    assert not any("ROW01" in message for _, message in g.logs)
    print(f"species: 244 rows, {len(keys)} resource keys, native fallback and batch rejection passed")


def fill_notes(g, api):
    native = set(struct.unpack("<274I", g.cpu.mem_read(0x1597EA4, 137 * 8))[::2])
    available = {mid for mid in range(0x1000) if mid & 255} - native
    ids = list(range(0xC01, 0xCF5)) + list(range(0xD01, 0xD0E))
    assert len(available) == 3986 and set(ids) <= available
    register = g.get(g.get(api))
    directory = g.get(DIRECTORY)
    for mid in sorted(available - set(ids)):
        assert g.run(register, clone(g, mid)) == 0, hex(mid)
        ids.append(mid)
        note(g, api, mid, len(ids))
    assert g.get(DIRECTORY) == directory
    return ids


def notes(g, heap_vt, api, all_notes=False):
    # GU's original cursor and monster-list vtables. Keep native page selection,
    # page movement, row lookup, hint unlocks, and detail drawing in the replay.
    panel, detail = g.alloc(100), g.alloc(100)
    cursor, page = g.alloc(36), g.alloc(36)
    g.put(panel, 0x1770010)
    g.put(detail + 88, panel)
    g.put(detail + 76, page)
    g.run(0x54ED74, cursor)
    g.run(0x54ED74, page)
    g.run(0x54EDEC, page, 1, 0, 0)
    g.run(0x54EE34, page, 3, 10)
    live = set()
    fail_wide = False

    def allocate(_, size, *_args):
        if fail_wide and size > STOCK_NOTES:
            return 0
        p = g.alloc(size)
        live.add(p)
        return p

    method(g, heap_vt, 28, allocate)
    method(g, heap_vt, 52, lambda _, p, *_args: live.remove(p))
    g.stub(0x13EFDAC, lambda p, n, *_: g.cpu.mem_write(p, bytes(n)))
    g.stub(0x13EFD88, lambda p, *_: len(g.string(p).encode()))
    for fn in (0x56E528, 0x56E538, 0x56E530, 0x550354, 0x56E6FC, 0x56EF50, 0x56E7B8):
        g.stub(fn, lambda *_: 0)
    labels, groups = {}, {}
    g.stub(0x54533C, lambda _, group, show, _a: groups.update({group: bool(show)}))
    g.stub(0x56E808, lambda p, group, label, s: labels.update({(p, group, label): g.string(s)}))
    native_text = {}

    def message(_, group, key, _a):
        if (group, key) not in native_text:
            text = "" if (group, key) == (17, 7) else f"retail {group}/{key}"
            native_text[group, key] = alloc_cstr(g, text)
        return native_text[group, key]

    g.stub(g.trampolines[0x55BC4C], message)
    stock = struct.unpack("<123I", g.cpu.mem_read(0x1631EF4, 123 * 4))

    def rebuild(total):
        g.run(INIT, panel, cursor)
        assert live == {g.get(panel + 88)}
        assert g.get(panel + 92) == g.half(cursor + 20) == total
        assert g.cpu.mem_read(panel + 80, 1)[0] == min(255, total)
        assert g.half(cursor + 18) == (total + 7) // 8
        assert g.run(0x557D78, cursor) == 0

    # No stock entries. Exercise the exact byte boundary and a stale selection.
    g.cpu.mem_write(PLAYER + 13744, bytes(32))
    rebuild(255)
    g.run(0x557D90, cursor, 255)
    assert g.half(g.run(ROW, panel) + 4) == 0xD0B
    assert g.run(DRAW, panel) == 0
    g.run(0x526D94, PLAYER + 1836, 0xD0C, 1)
    rebuild(256)
    g.run(0x557D90, cursor, 255)
    assert g.half(g.run(ROW, panel) + 4) == 0xD0C
    g.run(DRAW, panel)
    assert labels[panel, g.get(0x162545C + 28), 1] == "retail 3/44"
    # The final clone is AfterHunt. Changes appear only on the next panel rebuild.
    g.cpu.mem_write(PLAYER + 13744, bytes([255]) * 32)
    rebuild(379)
    assert bytes(g.cpu.mem_read(g.get(panel + 88), STOCK_NOTES)) == bytes(stock)
    assert g.run(ROW, panel) == 0x162D9F0 + 16 * stock[0]
    g.run(0x526E00, PLAYER + 1836, 0xD0D, 1)
    assert g.half(cursor + 20) == 379
    rebuild(380)
    # The same initializer is also used by other GU lists. Their vector word
    # has a different meaning and must not override the native byte count.
    other, vt, other_cursor = g.alloc(100), g.alloc(108), g.alloc(36)
    g.put(other, vt)
    g.put(other + 80, 7)
    g.put(other + 92, 700)
    method(g, vt, 104, lambda *_: 0)
    g.run(INIT, other, other_cursor)
    assert g.half(other_cursor + 20) == 7

    # A page with both kinds of entries clears only the retail unread bit.
    g.run(0x557D90, cursor, 122)
    g.run(DRAW, panel)
    unread = int.from_bytes(g.cpu.mem_read(PLAYER + 13760, 16), "little")
    assert unread == (1 << 128) - 1 - (1 << stock[122])
    assert labels[panel, 12, 1] == "Monster 1"

    # Cross 255 with the original page buttons, then wrap from the partial last page.
    g.run(0x557D90, cursor, 255)
    g.cpu.mem_write(cursor + 32, b"\0")  # silence UI sounds in this fixture
    assert g.run(0x54EE98, cursor, 32) == 32
    assert g.run(0x557D78, cursor) == 263
    assert g.run(0x54EE98, cursor, 128) == 128
    assert g.run(0x557D78, cursor) == 255
    g.run(0x557D90, cursor, 375)
    assert g.run(0x54EE98, cursor, 32) == 32
    assert g.run(0x557D78, cursor) == 379
    assert g.run(0x54EE98, cursor, 32) == 32
    assert g.run(0x557D78, cursor) == 3

    for n in range(1, 258):
        position = STOCK_NOTES + n - 1
        g.run(0x557D90, cursor, position)
        assert g.run(0x557D78, cursor) == position
        row = g.run(ROW, panel)
        mid = 0xC00 + n if n <= CUSTOM else 0xD00 + n - CUSTOM
        assert g.half(row + 4) == mid
        assert g.get(row) == (layout(n) if n <= CUSTOM else 44)
        if n not in (1, 117, 118, 119, 132, 133, 134, 244, 245, 256, 257):
            continue
        g.run(DRAW, panel)
        slot = g.get(0x162545C + 4 * (position % 8))
        expected = f"Monster {n}" if n <= CUSTOM else "retail 3/44"
        assert labels[panel, slot, 1] == expected
        assert g.run(PAGES, detail) == 3
        for i in range(3):
            g.run(0x557D90, page, i)
            g.run(DETAIL, detail)
            assert labels[detail, 1, 2] == expected, (n, i, labels[detail, 1, 2])
            if i == 0:
                assert labels[detail, 4, 12] == f"retail 3/{254 if n % 2 else 253}"
            else:
                assert labels[detail, 2, 1] == f"{'Ecology' if i == 1 else 'Tips'} {n}"
    assert [groups[g.get(0x162545C + i * 4)] for i in range(8)] == [True] * 4 + [False] * 4
    assert int.from_bytes(g.cpu.mem_read(PLAYER + 13760, 16), "little") == unread
    # A failed UI allocation must leave the native list intact and still owned by GU.
    fail_wide = True
    rebuild(STOCK_NOTES)
    assert g.run(ROW, panel) == 0x162D9F0 + 16 * stock[0]
    fail_wide = False
    rebuild(380)
    if all_notes:
        ids = fill_notes(g, api)
        assert g.half(cursor + 20) == 380
        total = STOCK_NOTES + len(ids)
        rebuild(total)
        g.cpu.mem_write(cursor + 32, b"\0")
        for pos in range(0, total, 8):
            assert g.run(0x557D78, cursor) == pos
            if pos >= 2040:
                g.run(DRAW, panel)
                assert [groups[g.get(0x162545C + i * 4)] for i in range(8)] == [
                    pos + i < total for i in range(8)
                ]
            assert g.run(0x54EE98, cursor, 32) == 32
        assert g.run(0x557D78, cursor) == 0
        for i, mid in enumerate(ids):
            g.run(0x557D90, cursor, STOCK_NOTES + i)
            row = g.run(ROW, panel)
            assert g.half(row + 4) == mid
            assert g.string(g.run(0x55BC4C, 0, 17, g.half(row + 8))) == f"Ecology {i+1}"
        g.run(0x557D90, page, 2)
        g.run(DETAIL, detail)
        assert labels[detail, 2, 1] == f"Tips {len(ids)}"
        print(f"full notes: {total} entries, {(total+7)//8} pages, every available large ID passed")
    g.stub(0x56DA30, lambda *_: 0)
    g.run(0x5B0774, panel)
    assert not live
    print("notes: 123 native + 257 custom, native cursor over 255, labels, pages, rebuild and cleanup passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--all-notes", action="store_true", help="also register every free GU large ID")
    args = parser.parse_args()
    game, registry, heap_vt = boot(args.all_notes)
    rows = register_rows(game, registry)
    resources(game, rows)
    notes(game, heap_vt, registry, args.all_notes)
