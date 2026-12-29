"""Readers for GU 1.4 equipment tables and their localized messages."""

from struct import unpack_from


def table(path, width):
    data = path.read_bytes()
    (count,) = unpack_from("<I", data, 4)
    if len(data) != 8 + count * width:
        raise ValueError(f"{path}: expected {count} rows of {width} bytes")
    return [data[pos : pos + width] for pos in range(8, len(data), width)]


def messages(path, count):
    data = path.read_bytes()
    (size,) = unpack_from("<I", data, 32)
    strings = data[-size:].decode("utf-8").split("\0")
    if len(strings) != count + 1 or strings[-1]:
        raise ValueError(f"{path}: expected {count} messages")
    return strings[:-1]


def materials(row, offset, stride):
    # Only the four fixed item slots. Production and processing use different strides.
    result = {}
    for index in range(4):
        item, qty = unpack_from("<HB", row, offset + index * stride)
        if item:
            result[item] = qty
    return result
