"""Private models with no Classic catalogue, and both directions of legacy skins."""
from pack_source import test_equipment
from preview_scene import Scene
from verify_newtype import FILE, ROOT, enter_quest, find_service, unpack
from verify_title import Title
from panel_cases import start_ui


def piece(kind, row, name, **paths):
    return dict(
        slot="weapon", group=f"private_{kind}", name=name,
        model=dict(kind=kind, row=row, registered=kind == 17),
        resources=dict(archive=r"arc\demo", model="demo\\" + name, **paths),
        stats=dict(attack=197),
        features={"melee:sharpness": dict(curve=12, level=4)},
    )


register = test_equipment("test-visuals", {
    "custom": piece(7, 1, "blade"),
    "alternate": piece(7, 1, "other"),
    "sns": piece(8, 1, "knife", offhand_model=r"demo\shield"),
    "same_id": piece(17, 4353, "same"),
    "rod": piece(17, 62000, "rod", offhand_model=r"demo\rod_off"),
    "helm": dict(slot="head", group="head", name="helm", model=dict(kind=1, row=1),
                 resources=dict(archive=r"arc\demo", model=r"demo\helm", chain=r"demo\cloth",
                                female_model=r"demo\helm_f", female_chain=r"demo\cloth_f"),
                 stats=dict(defense=44)),
})


class Independent(Title):
    def mount_equipment(self, native):
        # The weapon NRO still registers its type, style and offhand motions.
        pass


def install_parts(g):
    native, meshes, chains = [], [], []
    g.stub(g.trampolines[0x288D10], lambda actor, slot, part, *_: native.append(slot) or 77)
    for address, output in [(0x3071F8, meshes), (0x307238, chains), (0x307278, [])]:
        g.stub(address, lambda part, res, *_, out=output: out.append(g.resources.get(res)))

    def check(actor, slot, mesh=None, chain=None, pending=False):
        native.clear()
        meshes.clear()
        chains.clear()
        part = g.alloc(5200)
        g.put(actor + 9092 + slot * 4, part)
        g.put(part + 4988, 1)
        g.put(actor + 9344, 0)
        result = g.run(0x288D10, actor, slot, part)
        assert result == (0 if pending else 77), (slot, result, native)
        assert native == ([] if pending else [slot])
        assert meshes == ([] if not mesh else [mesh]), (slot, meshes, mesh, g.logs[-4:])
        assert chains == ([chain] if mesh and slot <= 4 else []), chains

    return check


def dedicated(g, actor, expected):
    g.bound.clear()
    main, off = g.alloc(5200), g.alloc(5200)
    for slot, part in enumerate((main, off)):
        g.put(actor + 9120 + slot * 4, part)
        g.put(part + 48, actor)
        g.put(part + 1188, 2)
        g.put(part + 4980, 7 + slot)
    g.put(actor + 9344, 0)
    g.run(0x307F18, main, g.alloc(40))
    assert g.bound[:2] == [(main, expected), (off, expected + "_off")], g.bound


def verify_bindings(g):
    from verify_equipment_effects import cstr, eef1_fns, make_template_struct, pack_target_words
    from verify_equipment_traits import etr1_fns, make_trait_template_struct

    target = pack_target_words(1, 0, 4353)
    def attach(api, make, name):
        tpl = make(g, name, [], instantiate=lambda *_: 42)
        tid = g.alloc(4)
        assert g.run(api["register_template"], tpl, tid) == 0
        assert g.run(api["attach_json"], *target, cstr(g, name), cstr(g, "{}"), 2, 0) == 0
        assert g.run(api["resolve_for_target"], *target, g.get(tid)) == 42
        return lambda: g.run(api["resolve_for_actor"], g.actor, g.get(tid))

    effect = attach(eef1_fns(g), make_template_struct, "probe:visual")
    trait = attach(etr1_fns(g), make_trait_template_struct, "probe:combat")
    # Classic identity still exists. No private body should dispatch its combat traits.
    for body, look, expected in [("tonfa_4353", None, 42), ("tonfa_4353", "same_id", 0),
                                 ("same_id", None, 0), ("same_id", "tonfa_4353", 42),
                                 ("rod", "tonfa_4353", 42)]:
        eq = g.equip_file(body, look=look)
        assert (effect(), trait()) == (expected, 0), (body, look, effect(), trait())
        g.run(0xE175C, g.scratch + 4, eq + 4)
        g.put(g.actor + 5060, g.scratch)
        assert (effect(), trait()) == (expected, 0), (body, look, "copy", effect(), trait())
        g.put(g.actor + 5060, eq)
    print("Only Classic appearances supply effects, same-ID traits stay isolated on copies")


def verify(image):
    g = Independent(image, ["tonfa", "plugin", "sdk"], before_select=register)
    registry = find_service(g, b"mhgu::WeaponRegistryV9", b"WPN9")
    assert not g.run(g.get(registry + 32), 4353, 0)
    assert not g.run(g.get(registry + 32), 62000, 0)
    original = bytes(g.cpu.mem_read(g.classic + 24, 308))
    eq = g.equip_file("rod")
    assert g.run(0xDB7E0, eq + 24) == 197
    styles = find_service(g, b"mhgu::StyleRegistryV4", b"SRG4")
    assert g.run(g.get(styles + 4), 0x10011) == 17
    g.save()
    assert unpack(g.files[FILE])["instances"][0] == dict(id=1, equipment="rod")
    g.select()
    g.fixture()
    dedicated(g, g.actor, r"demo\rod")
    assert bytes(g.cpu.mem_read(g.classic + 24, 308)) == original
    assert not g.run(g.get(registry + 32), 62000, 0)
    start_ui(g)
    g.tick()
    g.tick()
    preview = g.get(g.manager + 44)
    assert preview and preview != g.actor
    dedicated(g, preview, r"demo\rod")
    print("No Classic manifest: dedicated controller, both hands, private stats, save/load and mannequin")

    g = Scene(image, ["sdk", "plugin", "tonfa"], before_select=register)
    g.equip_file("tonfa_4353", look="rod")
    g.fixture()
    dedicated(g, g.actor, r"demo\rod")
    g.equip_file("rod", look="tonfa_4353")
    dedicated(g, g.actor, r"weapon\frontier\tonfa\wi010")
    verify_bindings(g)
    print("Classic body with private skin and private body with Classic skin")

    g = Independent(image, ["sdk", "plugin"], before_select=register)
    eq = g.equip_file("custom", look="alternate", armor={"head": 2},
                      extra=[dict(id=2, equipment="helm", armor_level=1)])
    assert g.run(0xDB7E0, eq + 24) == 197
    assert g.half(eq + 30) == 1 and g.half(eq + 74) == 1
    g.save()
    g.setup_title()
    check = install_parts(g)
    g.resource_state = 0
    check(g.actor, 7, pending=True)
    assert list(g.resources.values()) == [r"arc\demo"]
    g.put(next(iter(g.resources)) + 80, 1)
    g.resource_state = 1
    check(g.actor, 7, r"demo\other")
    vt, gender = g.alloc(1024), g.alloc(4)
    g.put(g.actor, vt)
    g.put(vt + 356, gender)
    sex = 0
    g.stub(gender, lambda *_: sex)
    check(g.actor, 4, r"demo\helm", r"demo\cloth")
    sex = 1
    check(g.actor, 4, r"demo\helm_f", r"demo\cloth_f")
    g.inspect_slot(0, (7, 1, 1, 0, 0, 0, 0))
    dummy = g.alloc(12000)
    g.put(dummy + 5060, g.scratch)
    g.put(dummy + 5064, 2)
    check(dummy, 7, r"demo\other")
    g.run(0x274488, g.manager, g.classic)
    check(dummy, 7)
    g.equip_file("custom", look="starter_blade")
    check(g.actor, 7)
    g.equip_file("starter_blade", look="custom")
    check(g.actor, 7, r"demo\blade")
    g.resource_state = 0x10
    g.equip_file("sns")
    check(g.actor, 8)
    g.resource_state = 1
    check(g.actor, 7, r"demo\knife")
    g.equip_file("custom")
    enter_quest(g)
    check(g.actor, 7, r"demo\blade")
    print("Native carrier, same-row skins, both armor meshes/chains, pending/missing, title and cleanup")


def network(image):
    from unittest.mock import patch
    import inspect_room_profile as rooms

    class Peer(rooms.ProfileReplay, Scene):
        grid_hooks = rooms.ProfileReplay.grid_hooks | Scene.grid_hooks
        inline_hooks = rooms.ProfileReplay.inline_hooks | Scene.inline_hooks
        mount_equipment = Independent.mount_equipment

    # The receiver assigns a different handle to every model.
    shift = test_equipment("other-content", {"aaa": piece(7, 1, "early")})
    with patch.object(rooms, "ProfileReplay", Peer):
        tx = rooms.Endpoint(image, ["plugin", "sdk", "tonfa"], before_select=register)
        rx = rooms.Endpoint(image, ["tonfa", "sdk", "plugin"], before_select=lambda g: (shift(g), register(g)))
    classic = tx.send(details=False)
    tx.g.equip_file("rod")
    rod = tx.send()
    tx.g.equip_file("starter_blade", look="alternate")
    blade = tx.send()
    g = rx.g
    g.fixture()
    check = install_parts(g)
    actor = g.alloc(12000)
    g.put(actor + 5064, 1)
    g.put(actor + 5060, rx.room())
    rx.receive(rod)
    g.put(rx.room() + 1292, actor)
    dedicated(g, actor, r"demo\rod")
    rx.receive(blade)
    check(actor, 7, r"demo\other")
    rooms.roster(rx)
    rooms.departure(rx)
    rx.receive(classic)
    check(actor, 7)
    g.put(actor + 5060, g.manager + 1500 + 1376)
    check(actor, 7, r"demo\other")
    print("Peer uses local paths, Classic clears the room while departure keeps its own models")


if __name__ == "__main__":
    image = (ROOT / "research/mhgu/main.elf").read_bytes()
    network(image)
    verify(image)
