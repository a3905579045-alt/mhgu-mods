"""Play the shipped Tarnished pack in Newtype with in-memory GU characters."""

import struct
import sys
from pathlib import Path

from unicorn import UC_HOOK_CODE, arm_const as arm

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "plugins/equipment-newtype/tests"))
from verify_newtype import FILE, PLAYER, Replay, enter_quest, unpack
from inspect_room_profile import Endpoint, departure, roster
from pack_source import read_pack
from panel_cases import A, B, DOWN, L, LEFT, RIGHT, X, Y, choose, focus, install_localized_tables, step
from verify_hunter_party import replace
from verify_style import CHANGE_ACTION, api_for
import hit_lifecycle


MODULES = ["sdk", "plugin", "tarnished"]


def tuning(infusion, ash=1):
    return {
        f"er_{key}": [{
            "stat": {"feature": "tarnished:weapon", "path": [key]},
            "operations": [{"op": "Override", "value": value}],
        }]
        for key, value in [("ash", ash), ("infusion", infusion)] if value
    }


def params(g, actor):
    api = api_for(g, b"mhgu::WeaponCustomizationV2", b"WCM2")
    buf = g.alloc(8)
    assert g.run(g.get(api + 4), actor, buf)
    return tuple(g.cpu.mem_read(buf, 8))


def workshop(image):
    g = Endpoint(image, MODULES, fixtures=False, weapons=False).g
    install_localized_tables(g)
    g.equip_file("bherna_great_sword")
    recipes = read_pack(Path(__file__).resolve().parents[1] / "newtype.yaml")["definitions"]["recipes"]
    route = [r["cost"] for key, r in recipes.items() if "_40002_" in key]
    assert len(recipes) == 24 and len(route) == 8
    records = g.get(g.get(g.get(0x18583A8) + 28) + 108)
    balance = sum(c["money"] for c in route)
    g.put(PLAYER + 36, balance)
    step(g, 0, L, L)
    for i, (cost, attack) in enumerate(zip(route, [100, 130, 165, 205, 255, 300, 345, 390]), 1):
        for index, (item, quantity) in enumerate(cost["materials"].items()):
            g.cpu.mem_write(records + 56 * item + 14, b"\x63")
            g.put(g.chest + 26 + index * 4, item | quantity << 16)
        if i <= 2:
            tree = choose(g, "生产武器", "褪色者")
            assert {"碎星大剑", "遗迹大剑", "尸山血海"} <= set(tree)
            rows = step(g, DOWN, DOWN)
        if i > 1:
            rows = step(g, RIGHT)
            assert any("派生" in s and "#02" in s for s in rows), rows
        assert str(attack) in rows and any(f"出血 {attack // 10}" in s for s in rows), rows
        step(g, A, A)
        balance -= cost["money"]
        assert g.get(PLAYER + 36) == balance and all(
            not g.run(0x54FE8C, item) for item in cost["materials"]
        )
        if i == 1:
            step(g, LEFT, A, B, B)
            assert g.snapshot()[-3] == attack
            rows = choose(g, "装备客制", "褪色者", "#02")
            assert {"战灰", "无", "质变", "标准"} <= set(rows), rows
            assert not {"狮子斩", "厚重", "优质", "费用"}.intersection(rows), rows
            traits = step(g, Y)
            assert {"出血 开", "战灰 无", "质变 标准"} <= set(traits), traits
            assert not any("tarnished:" in text for text in traits)
            assert step(g, B) == rows
            ash = choose(g, "战灰")
            assert {"装备客制 · 战灰", "狮子斩"} <= set(ash) and "厚重" not in ash, ash
            assert step(g, A, B) == ash and params(g, g.actor)[:4] == (0, 0, 0, 1)
            assert "撤销" in step(g, A, A)
            assert "狮子斩" in step(g, B)
            infusions = choose(g, "质变")
            assert {"装备客制 · 质变", "厚重", "优质"} <= set(infusions), infusions
            assert "狮子斩" not in infusions
            assert {"毒", "爆破"} <= set(step(g, RIGHT))
            step(g, LEFT, A, A)
            assert {"狮子斩", "厚重"} <= set(step(g, B))
            # Return to the selected group and active infusion, not the first group.
            assert {"装备客制 · 质变", "撤销"} <= set(step(g, A))
            step(g, B, B, B, B)
        assert g.snapshot()[-3] == (115 if i == 1 else attack)
        assert params(g, g.actor) == (1, 0, 1, 1, 3, 5, 0, 0)
    g.save()
    data = unpack(g.files[FILE])
    assert data["version"] == 2 and data["next_id"] == 3 and data["style"] == 100
    assert data["instances"][1] == dict(id=2, equipment="er_40002_8", modifiers=tuning(1))
    g.select()
    assert g.snapshot()[-3] == 390 and params(g, g.actor)[:4] == (1, 0, 1, 1)
    print("Direct forge, seven derivations, exact costs, Lion's Claw, Heavy and v2 reload passed")

    # Unlock a common art and a Great Sword art. Only the common one belongs here.
    g.put(PLAYER + 3364, (1 << 1) | (1 << 11))
    assert "褪色者" in step(g, 0, RIGHT)
    lines = choose(g, "风格与狩技")
    assert {"选择风格", "褪色者", "狩技 3"} <= set(lines) and "公会" not in lines, lines
    assert "招式与派生随装备改变。" in "".join(lines), lines
    assert "当前" in step(g, A)
    lines = step(g, A, DOWN, A)
    assert "#1" in lines and "#11" not in lines, lines
    assert "设为 SP" in choose(g, "#1")
    assert "取消 SP" in step(g, X)
    g.save()
    data = unpack(g.files[FILE])
    assert (data["style"], data["arts"], data["sp"]) == (100, [1, 0, 0], 1)
    g.select()
    eq = g.get(g.actor + 5060)
    assert g.run(0xE79C8, eq + 4, 0) == 1 and g.run(0xE7A6C, eq + 4, 0)
    assert params(g, g.actor)[:4] == (1, 0, 1, 1)
    print("Tarnished style, common Hunter Arts, SP and v2 reload passed")


def mixed_party(image):
    tx = Endpoint(image, MODULES, fixtures=False, weapons=False)
    rx = Endpoint(image, MODULES[::-1], fixtures=False, weapons=False)
    g, peer = tx.g, rx.g
    frame, _ = roster(rx)
    actor = peer.alloc(50000)
    peer.put(peer.manager + 32, actor)
    g.cpu.mem_write(g.classic + 1300, "霜月".encode().ljust(32, b"\0"))
    for row, inf, attack, skill in [
        (40000, 4, 330, "唤星"), (40001, 5, 305, "崩坏波"),
        (40002, 2, 300, "尸横遍野"), (40002, 1, 390, "尸横遍野"),
    ]:
        g.equip_file(f"er_{row}_8", modifiers=tuning(inf))
        assert "褪色者" in step(g, 0, X)
        local = step(g, RIGHT)
        step(g, B)
        rx.receive(tx.send(), transport=True)
        peer.put(actor + 5060, rx.room())
        assert peer.run(0xDB7E0, rx.room() + 24) == attack
        assert params(peer, actor) == (1, 0, inf, int(row == 40002), row - 39999, 5 if row == 40002 else 2, 0, 0)
        overview = frame()
        assert overview[0] == "队友装备    霜月" and str(attack) in overview, overview
        assert "褪色者" in overview and "狩技 3" in overview, overview
        for detail in (local, frame(LEFT)):
            assert {skill, "狮子斩", "质变"} <= set(detail), detail
            assert ("出血基础值" in detail) == (row == 40002), detail
            if row == 40002:
                assert detail[detail.index("出血基础值") + 1] == str(attack // 10)
        assert peer.snapshot()[1] == 0
    departure(rx)
    quest = peer.manager + 1500 + 1376
    peer.put(actor + 5060, quest)
    assert peer.run(0xDB7E0, quest + 24) == 390
    assert params(peer, actor)[:4] == (1, 0, 1, 1)
    print("Three dedicated skills, Classic viewer, peer details and quest handoff passed")

    # Attack Boost 3 raises total attack from 315 to 324. Its +9 is not bleed.
    g.equip_file("er_40002_8", modifiers=tuning(3),
                 sockets={str(i): "attack_boost" for i in range(1, 4)})
    labels = step(g, 0, X)
    assert "324" in labels and any("出血 31" in t for t in labels), labels
    step(g, B, L, L)
    choose(g, "装备客制", "褪色者", "#01", "质变")
    focus(g, "厚重")
    step(g, A, B)
    assert g.snapshot()[-3] == 324
    step(g, A, A)
    assert g.snapshot()[-3] == 390
    g.save()
    data = unpack(g.files[FILE])
    assert data["decorations"] == {"attack_boost": 3}
    assert data["instances"][0] == dict(id=1, equipment="er_40002_8", modifiers=tuning(1))
    step(g, A, A)
    assert params(g, g.actor)[:4] == (1, 0, 0, 1)
    step(g, B, B, B, B, L, L, L, L, A)
    rows = choose(g, "装备客制")
    assert {"战灰", "狮子斩", "质变", "标准"} <= set(rows), rows
    assert "撤销" in choose(g, "战灰")
    step(g, A, A)
    assert params(g, g.actor)[:4] == (0, 0, 0, 1)
    print("Single-piece bleed, socket loss, cancellation, refund and independent removal passed")


class Hunt(Replay):
    grid_hooks = Replay.grid_hooks | {0x1722C0, 0x2A2720, 0x11E3690}
    inline_hooks = Replay.inline_hooks | grid_hooks

    def load(self, path, *args):
        if path.name == "tarnished.nro":
            register = self.get(api_for(self, b"mhgu::WeaponRegistryV9", b"WPN9"))

            def capture(cpu, *_):
                self.style = cpu.reg_read(arm.UC_ARM_REG_R1)

            self.cpu.hook_add(UC_HOOK_CODE, capture, begin=register, end=register)
            self.hits = {}
            hit_lifecycle.capture(self, lambda style, hooks: self.hits.update(hooks))
        return super().load(path, *args)


def controls(g):
    actor, pad, commands = g.actor, g.alloc(8), g.alloc(40)
    read = g.get(g.get(g.style + 20) + 40)
    update = g.style_update(g.style)
    # Supply the quest class and an idle, drawn hunter. Observe GU action
    # requests without starting the animation or loading motion assets.
    vt = 0x174D838
    g.put(actor, vt)
    g.put(g.run(g.get(vt + 20)) + 16, 0x1886BB8)
    g.put(actor + 240, g.alloc(128))
    for offset, value in [(5068, 1), (5078, 100), (5104, 1), (10068, 3), (10500, 0x3F800000)]:
        g.put(actor + offset, value)
    for addr in (0x27E608, 0x2A8B34, 0x65F8EC, 0x27D5C4):
        replace(g, addr, lambda *_: 0)

    def change(_, group, slot, flags):
        g.cpu.mem_write(actor + 9478, struct.pack("<H2xH", group, slot))
        return 1

    replace(g, g.trampolines.get(CHANGE_ACTION, CHANGE_ACTION), change)
    for row, ash_slot in [(40000, 18), (40001, 15), (40002, 17), (40002, None)]:
        g.equip_file(f"er_{row}_8", modifiers=tuning(1, int(ash_slot is not None)))
        for key, slot in [(0x40, 8), (0x800, ash_slot)]:  # R, ZR
            change(actor, 1, 0, 0)
            g.cpu.mem_write(actor + 10057, b"\1")
            g.cpu.mem_write(pad, struct.pack("<4H", key, 0, key, 0))
            g.run(read, actor, pad)
            if slot is None:
                assert g.half(pad + 4) == key
                continue
            assert not g.half(pad + 4)
            g.run(update, actor, commands)
            assert (g.half(actor + 9478), g.half(actor + 9482)) == (16, 0x8000 + slot)
    print("Three R entries, distinct Lion's Claw slots and unbound ZR passthrough passed")


class Independent(Hunt):
    def mount_equipment(self, native):
        # No Classic rows, moveset traits, levels or meshes.
        pass


def gauges(g):
    # Execute GU's own named-weapon check in both gain paths. A Classic
    # callback leaking here would multiply the Magic gain a second time.
    actor = g.actor
    hit, monster, box, vt = (g.alloc(n) for n in (256, 6000, 16, 512))
    original_vt = g.get(actor)
    g.put(actor, g.alloc(2048))
    g.put(g.get(actor) + 360, g.alloc(4))
    g.stub(g.get(g.get(actor) + 360), lambda *_: 0)
    g.put(g.get(actor) + 980, g.get(g.get(actor) + 360))
    g.put(hit + 156, 100)
    g.put(monster, vt)
    g.put(vt + 372, g.alloc(4))

    def factor(value):
        g.cpu.reg_write(arm.UC_ARM_REG_S0, struct.unpack("<I", struct.pack("<f", value))[0])
        return 0

    g.stub(g.get(vt + 372), lambda *_: factor(1.0))
    g.stub(0x27BCD0, lambda *_: 0)
    arts = []
    replace(g, g.trampolines.get(0x2A2720, 0x2A2720), lambda _, n, *args: arts.append(n) or 0)
    g.put(actor + 3274 * 4, g.alloc(64))
    g.put(actor + 3279 * 4, 100000)
    entry = g.alloc(64)
    g.put(entry + 8, 0x3F800000)
    g.stub(0x273AC4, lambda *_: entry)
    g.stub(0x2864E0, lambda *_: 0)
    g.stub(0x282870, lambda _, key, *args: factor(1.2 if key == 218 else 1.0))

    for inf, gain in [(1, 100), (4, 120), (2, 100)]:
        eq = g.equip_file("er_40000_8", modifiers=tuning(inf))
        assert g.run(0xDBB98, eq + 24) == int(inf == 4)
        g.run(0x1722C0, 0, hit, monster, box, actor)
        g.put(actor + 2528 * 4, 0)
        g.run(0x11E3690, actor, 100, 0)
        assert arts[-1] == gain and g.get(actor + 2528 * 4) == gain * 10, (inf, arts, g.get(actor + 2528 * 4))
    g.put(actor, original_vt)
    print("Magic scales native Hunter Art and alchemy gains exactly once")


def combat(image):
    g = Independent(image, MODULES, fixtures=False, weapons=False)
    gauges(g)
    # One living large monster with the hunter in an off-camera area. Capture
    # the pre-defense DirectHit. The Classic replay covers HP commit and FX.
    mon, status, slots, scene, contact = [g.alloc(n) for n in (48000, 26000, 128, 4, 64)]
    g.put(scene, g.actor)
    g.put(0x1851FE0, slots)
    g.put(slots + 28, mon)
    g.put(mon + 5160, status)
    for addr in (mon + 29728, mon + 30290, mon + 46585, mon + 46576, status + 23744, status + 416):
        g.cpu.mem_write(addr, b"\1")
    g.put(status + 438, 7)
    g.put(status + 880, 8000)
    g.put(status + 884, 8000)
    g.put(0x2126764, g.alloc(112))
    g.put(g.get(0x2126764) + 104, 0x3F800000)
    replace(g, 0x7E11C, lambda *_: 0)
    # Status Attack +2, Critical Status, Felyne Specialist and a positive crit
    # must not change the weapon-only Newtype charge.
    replace(g, 0x2864C4, lambda _, skill, *args: int(skill in (78, 148)))
    replace(g, 0x2864D4, lambda _, food, *args: int(food == 6))
    g.cpu.mem_write(contact, struct.pack(
        "<HHBxBBH24sHB3xfHBB3f", 1, 7, 1, 0, 2, 100, bytes(24), 32, 0, 1.25, 5, 1, 1, 10., 80., 120.
    ))
    bursts = []
    g.stub(g.get(hit_lifecycle.service(g) + 20),
           lambda _, __, hit, *args: bursts.append(g.half(hit + 12)) or 0)
    for weapon, infusion, expected in [
        (40000, 1, None), (40001, 1, None),
        (40002, 0, 9), (40002, 2, 10), (40002, 3, 10), (40002, 1, 8),
    ]:
        eq = g.equip_file(f"er_{weapon}_8", modifiers=tuning(infusion))
        if expected == 8:
            eq = enter_quest(g)
        g.run(0xE174C, eq + 4, 0, 500)
        g.cpu.mem_write(g.scene + 73, b"\2")
        g.cpu.mem_write(g.scene + 77, b"\2")
        g.run(g.hits["begin_hunt"])
        bursts.clear()
        for n in range(1, 13):
            g.run(g.hits["on_part"], g.actor, contact)
            g.run(g.hits["finish_pass"], scene, 1)
            if bursts:
                break
        if expected is None:
            assert not bursts, weapon
        else:
            assert (n, bursts) == (expected, [475]), (infusion, n, bursts)
    print("Rivers only, post-infusion 34/30/31/39 buildup, 500 total attack and 475 burst passed")


if __name__ == "__main__":
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    workshop(image)
    mixed_party(image)
    combat(image)
    controls(Independent(image, MODULES, fixtures=False, weapons=False))
    gauges(Hunt(image, MODULES, fixtures=False, weapons=False))
