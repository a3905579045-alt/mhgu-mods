"""Hold each NRO worker until explicitly scheduled, using only in-memory GU saves."""

import struct
from pathlib import Path
from tempfile import TemporaryDirectory

from unicorn import arm_const as arm
from mouse_cases import Mouse
from pack_source import CONTENT, FIXTURES, compile_pack
from verify_newtype import FILE, MANAGER, PLUGIN, ROOT, SAVE, SDK_FILE, UID
from verify_title import CLASSIC, NEWTYPE, TONFA, Title, save_files


OPENING = 0x67EFC8


class Preload(Title):
    fail_creation = 0
    cancel = False
    invalid = False
    initialized = confirmations = 0

    def load(self, path, base, host=None):
        if path != PLUGIN:
            return super().load(path, base, host)
        # Use the small preview fixtures as the startup packs. Real weapon
        # plugins still subscribe to NTE1 in either order via when_ready.
        prefix = "app:/nativeNX/equipment-newtype/"
        for name, source in (
            ("base", FIXTURES / "base.yaml"),
            ("skills", FIXTURES / "weapons.yaml"),
            ("weapons", CONTENT / "weapons.yaml"),
            ("armor", FIXTURES / "tonfa.yaml"),
        ):
            self.romfs[prefix + name + ".ntc"] = compile_pack(source)
        if self.invalid:
            # The isolated pack is valid. The missing cross-pack skill is
            # diagnosed only by the final Registry::bind on the worker.
            with TemporaryDirectory() as directory:
                source = Path(directory) / "bad.yaml"
                source.write_text(
                    "manifest: {namespace: unresolved, version: 1}\n"
                    "definitions:\n"
                    "  decorations:\n"
                    "    broken: {level: 1, category: combat, stats: {skills: {missing: 1}}}\n"
                )
                self.romfs[prefix + "skills.ntc"] = compile_pack(source)
        self.events = []
        self.current = None
        self.attempts = 0
        exports = super().load(path, base, {
            **host,
            "nnosCreateThread": self.create_thread,
            "nnosStartThread": self.start_thread,
            "nnosWaitThread": self.wait_thread,
            "nnosDestroyThread": self.destroy_thread,
        })
        self.update = exports["forge_onUpdate"]
        return exports

    def create_thread(self, handle, entry, arg, stack):
        self.attempts += 1
        assert self.current is None and handle % 16 == 0
        sp = self.cpu.reg_read(arm.UC_ARM_REG_SP)
        size = self.get(sp)
        assert stack and size and stack % 4096 == size % 4096 == 0
        if self.attempts == self.fail_creation:
            return 1
        self.current = (handle, entry, arg)
        self.events.append("create")
        return 0

    def start_thread(self, handle, *_):
        assert self.current[0] == handle and self.events[-1] == "create"
        self.events.append("start")

    def wait_thread(self, handle, *_):
        assert self.current[0] == handle and self.events[-1] == "done", self.events
        self.events.append("wait")

    def destroy_thread(self, handle, *_):
        assert self.current[0] == handle and self.events[-1] == "wait"
        self.events.append("destroy")
        self.current = None

    def complete(self):
        assert self.events[-1] == "start"
        handle, entry, arg = self.current
        before = self.files.copy()
        game_thread = self.thread
        self.thread = handle
        try:
            self.run(entry, arg, count=80_000_000)
        finally:
            self.thread = game_thread
        assert self.files == before and not self.opened
        self.events.append("done")

    def save_update(self, manager, *args):
        mode, phase = self.get(manager + 56), self.get(manager + 60)
        if (mode == 0 and phase == 1) or (mode in (1, 4, 5) and phase == 10):
            self.initialized += 1
            self.put(manager + 60, phase + 1)
            return
        if mode in (1, 4, 5) and phase == 14 and self.cancel:
            self.put(manager + 60, 13)
            return
        if mode in (0, 1, 4, 5):
            self.confirmations += 1
        super().save_update(manager, *args)

    def poll(self):
        self.run(self.hooks[SAVE], MANAGER, count=60_000_000)


CYCLE = ["create", "start", "done", "wait", "destroy"]


def passthrough(g):
    assert OPENING not in g.hooks
    g.cpu.mem_write(MANAGER + 104, b"\1\0")
    for mode, phase in ((1, 10), (4, 10), (5, 10), (0, 1)):
        g.put(MANAGER + 56, mode)
        g.put(MANAGER + 60, phase)
        g.poll()
        assert g.get(MANAGER + 60) == phase + 1
    assert g.initialized == 4


def early(g):
    g.setup_title()
    g.inspect_slot(0, CLASSIC)
    before = g.files.copy()
    # A GU error must reach GU's error handling, even with a pending owner.
    g.put(MANAGER + 56, 4)
    g.put(MANAGER + 60, 10)
    g.cpu.mem_write(MANAGER + 104, b"\1\1")
    g.poll()
    assert g.get(MANAGER + 60) == 11 and not g.events
    g.initialized = 0
    g.put(MANAGER + 60, 10)
    g.cpu.mem_write(MANAGER + 105, b"\0")
    for mode in (1, 5, 4):
        g.put(MANAGER + 56, mode)
        g.poll()
        g.run(g.update, 0)
        assert g.get(MANAGER + 60) == 10 and not g.initialized
        assert g.cpu.mem_read(MANAGER + 110, 1) == b"\1"
    assert g.events == ["create", "start"] and g.files == before
    g.complete()
    g.run(g.update, 0, count=60_000_000)
    g.inspect_slot(1, CLASSIC)
    g.poll()
    assert g.events == CYCLE + ["create", "start"] and not g.initialized
    g.complete()
    g.poll()
    assert g.events == CYCLE * 2 and g.initialized == 1
    assert g.get(MANAGER + 60) == 11 and g.files == before
    g.inspect_slot(0, NEWTYPE)
    g.inspect_slot(1, TONFA)
    g.inspect_slot(2, CLASSIC)
    g.cancel = True
    g.select()
    assert g.get(MANAGER + 60) == 13 and g.confirmations == 0
    g.cancel = False
    g.select()
    assert g.get(MANAGER + 60) == 17 and g.confirmations == 1
    assert g.snapshot()[1] == 1 and g.files == before


def new_slot(g):
    g.cpu.mem_write(g.guild + 2256, struct.pack("<Q", UID))
    g.cpu.mem_write(MANAGER + 104, b"\1\0")
    g.put(MANAGER + 56, 0)
    g.put(MANAGER + 60, 1)
    g.put(MANAGER + 64, 0)
    for _ in range(2):
        g.poll()
        assert g.get(MANAGER + 60) == 1
        assert not g.initialized and SDK_FILE not in g.files
        g.complete()
        g.run(g.update, 0, count=60_000_000)
    g.poll()
    assert g.initialized == 1 and g.get(MANAGER + 60) == 2
    g.put(MANAGER + 60, 6)
    g.poll()
    assert g.confirmations == 1 and SDK_FILE in g.files
    assert FILE not in g.files and g.events == CYCLE * 2


def invalid_catalog(g):
    g.setup_title()
    g.put(MANAGER + 56, 4)
    g.put(MANAGER + 60, 10)
    g.cpu.mem_write(MANAGER + 104, b"\1\0")
    before = g.files.copy()
    for _ in range(2):
        g.poll()
        assert not g.initialized
        g.complete()
    g.poll()
    assert g.initialized == 1 and g.events == CYCLE * 2
    assert any("invalid jewel broken" in msg for _, msg in g.logs), g.logs[-3:]
    g.inspect_slot(0, CLASSIC)
    g.select()
    assert g.get(g.actor + 5060) == g.classic
    g.save()
    assert g.files[FILE] == before[FILE]
    assert not any(name.startswith(FILE + ".") for name in g.files)


def ready(g):
    g.setup_title()
    # The GU movie still owns the decoder until its final update. Keep its
    # original return value and only schedule work when the player exits it.
    done = 0
    g.stub(OPENING, lambda *_: done)
    for _ in range(3):
        assert not g.run(g.hooks[OPENING], g.owner)
        g.run(g.update, 0)
    assert not g.attempts
    done = 1
    assert g.run(g.hooks[OPENING], g.owner, count=60_000_000) == 1
    while g.current:
        g.complete()
        g.run(g.update, 0, count=60_000_000)
    assert g.attempts == 2
    g.inspect_slot(1, TONFA)
    g.inspect_slot(0, NEWTYPE)
    assert g.confirmations == 0 and g.events == CYCLE * (g.attempts - bool(g.fail_creation))


class Desktop(Preload):
    """Track the temporary blocks and simulate a partial reservation."""

    def load(self, path, base, host=None):
        if path != PLUGIN:
            return super().load(path, base, host)
        self.blocks = set()
        self.failed_reservation = False

        def reserve(size, *_):
            if self.attempts or size != 16 * 1024:
                return self.alloc(size)
            if len(self.blocks) == 2:
                self.failed_reservation = True
                return 0
            ptr = self.alloc(size)
            self.blocks.add(ptr)
            return ptr

        return super().load(path, base, {
            **host,
            "malloc": reserve,
            "free": lambda ptr, *_: self.blocks.discard(ptr),
        })


def verify(image):
    files = save_files(image)
    options = dict(fixtures=False, weapons=False)
    Preload(image, ["sdk"], files, before_select=passthrough, **options)
    print("SDK alone preserves all four native entry paths")
    g = Preload(image, ["tonfa", "sdk", "plugin"], files, before_select=early, **options)
    assert g.snapshot()[1] == 1 and g.attempts == 2
    print("Early selection, cancel, read-only previews, delayed LOAD and repeat LOAD passed")
    Preload(image, ["plugin", "sdk", "tonfa"], before_select=new_slot, **options)
    print("New character initialization waits without resubmitting a save")
    for fail in (0, 1, 2):
        class Run(Preload):
            fail_creation = fail

        g = Run(image, ["sdk", "plugin", "tonfa"], files, before_select=ready, **options)
        assert g.snapshot()[1] == 1 and g.confirmations == 1
    print("Both plugin orders, preview before LOAD and both thread creation failure paths passed")

    def desktop(g):
        assert g.failed_reservation and not g.blocks
        ready(g)

    g = Desktop(image, ["sdk", "plugin", "tonfa"], files, before_select=desktop, mouse=Mouse(), **options)
    assert g.snapshot()[1] == 1 and g.confirmations == 1
    print("Desktop scratch allocation failure frees all blocks before starting the worker")

    class Invalid(Preload):
        invalid = True

    Invalid(image, ["sdk", "plugin"], files, before_select=invalid_catalog, **options)
    print("Binding failure releases character selection and preserves the original save")


if __name__ == "__main__":
    verify((ROOT / "research/mhgu/main.elf").read_bytes())
