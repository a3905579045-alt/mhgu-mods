"""GU 1.4 reliable queue, datagram builder and reassembly. No live network."""

from unicorn import UC_HOOK_CODE
from unicorn.arm_const import UC_ARM_REG_R2, UC_ARM_REG_R3


def deliver(g, router, sender, message, flags):
    # Give the native queue eight preallocated 1 KiB pages. Use a short
    # datagram budget so a normal loadout must cross datagrams.
    tx, rx = g.alloc(4000), g.alloc(4000)
    for proto in (tx, rx):
        g.run(0xCD2EE0, proto, 0, 0)
    queue = tx + 16
    pages = g.alloc(32)
    g.put(queue + 8, pages)
    g.put(queue + 12, 8)
    for i in range(8):
        g.put(pages + 4 * i, g.alloc(1024))

    # Connection zero delivers this member's real room slot to BB98EC.
    network, peers = g.alloc(3000), g.alloc(17500)
    g.put(rx + 2644, g.alloc(1024))
    g.put(rx + 8, network)
    g.put(network + 8, peers)
    g.put(peers + 13596, sender)
    g.put(network + 1496 + 24, router)
    table = g.alloc(12)
    g.put(router, table)
    g.put(table + 8, 0xBB98EC)
    received = []

    def check(cpu, *_):
        ptr, size = (cpu.reg_read(r) for r in (UC_ARM_REG_R2, UC_ARM_REG_R3))
        received.append(bytes(cpu.mem_read(ptr, size)))

    seen = g.cpu.hook_add(UC_HOOK_CODE, check, begin=0xBB98EC, end=0xBB98EC)
    try:
        data = g.alloc(len(message))
        g.cpu.mem_write(data, message)
        assert flags == 0x90
        assert g.run(0xCD37CC, tx, data, len(message), 0, flags, 0, 0) == 1
        limit = 900
        packet, buf = g.alloc(144), g.alloc(limit)
        g.put(packet + 36, limit)
        g.run(0x8385E8, packet + 80, g.alloc(limit), limit, 2)
        for _ in range(8):
            g.run(0x8385E8, packet + 52, buf, limit, 2)
            if not g.run(0xCD3B10, tx, 0, packet, limit, 0):
                break
            n = g.get(packet + 60)
            assert 6 < n <= limit
            # Only the link is simulated. GU reads the generated datagram,
            # grows the initial 1 KiB buffer and calls the normal dispatcher.
            incoming = g.alloc(80)
            g.run(0x8385E8, incoming + 40, buf, n, 1)
            g.run(0xCD4548, rx, 0, incoming, count=30000000)
            assert g.get(incoming + 48) == n
        assert received == [message], [len(b) for b in received]
    finally:
        g.cpu.hook_del(seen)
