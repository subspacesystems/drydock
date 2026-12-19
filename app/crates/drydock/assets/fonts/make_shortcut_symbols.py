# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

"""Generate ShortcutSymbols.ttf: original outlines for U+2318, U+21E7 and U+2325.

Python 3 standard library only.  The output is deterministic: fixed timestamps and
no dependence on the clock.
"""

from __future__ import annotations

import math
import struct
from pathlib import Path

UNITS_PER_EM = 1000
ASCENT = 800
DESCENT = -200
ADVANCE = 800
STROKE = 85
FIXED_TIME = 3850070400  # 2026-01-01T00:00:00Z in seconds since 1904-01-01


def rect_cw(x0, y0, x1, y1):
    return [(x0, y0, True), (x0, y1, True), (x1, y1, True), (x1, y0, True)]


def rect_ccw(x0, y0, x1, y1):
    return [(x0, y0, True), (x1, y0, True), (x1, y1, True), (x0, y1, True)]


def circle(cx, cy, radius, clockwise, segments=8):
    step = 2.0 * math.pi / segments
    direction = -1.0 if clockwise else 1.0
    control_radius = radius / math.cos(step / 2.0)
    points = []
    for i in range(segments):
        a_on = direction * i * step
        points.append(
            (
                int(round(cx + radius * math.cos(a_on))),
                int(round(cy + radius * math.sin(a_on))),
                True,
            )
        )
        a_off = a_on + direction * step / 2.0
        points.append(
            (
                int(round(cx + control_radius * math.cos(a_off))),
                int(round(cy + control_radius * math.sin(a_off))),
                False,
            )
        )
    return points


def signed_area(contour):
    total = 0
    n = len(contour)
    for i in range(n):
        x0, y0, _ = contour[i]
        x1, y1, _ = contour[(i + 1) % n]
        total += x0 * y1 - x1 * y0
    return total


def command_glyph():
    # Four corner rings around a square frame.  The square frame corners sit inside the
    # ring walls (not in the holes), so the nonzero fill rule joins them cleanly.
    cx, cy = 400, 370
    ring_r = 115
    hole_r = 30
    span = 470
    left = cx - span // 2
    right = cx + span // 2
    bottom = cy - span // 2
    top = cy + span // 2

    outer_square = rect_cw(left + hole_r, bottom + hole_r, right - hole_r, top - hole_r)
    inner_square = rect_ccw(
        left + hole_r + STROKE,
        bottom + hole_r + STROKE,
        right - hole_r - STROKE,
        top - hole_r - STROKE,
    )
    contours = [outer_square, inner_square]
    for rx, ry in (
        (left, bottom),
        (right, bottom),
        (right, top),
        (left, top),
    ):
        contours.append(circle(rx, ry, ring_r, clockwise=True))
        contours.append(circle(rx, ry, hole_r, clockwise=False))
    return contours


def shift_glyph():
    outer = [
        (400, 700, True),
        (720, 389, True),
        (510, 389, True),
        (510, 20, True),
        (290, 20, True),
        (290, 389, True),
        (80, 389, True),
    ]
    inner = [
        (400, 588, True),
        (280, 472, True),
        (368, 472, True),
        (368, 103, True),
        (432, 103, True),
        (432, 472, True),
        (520, 472, True),
    ]
    return [outer, inner]


def option_glyph():
    top_left = rect_cw(50, 605, 330, 690)
    top_right = rect_cw(470, 605, 750, 690)
    bottom_right = rect_cw(470, 50, 750, 135)
    diagonal = [
        (240, 690, True),
        (330, 690, True),
        (580, 50, True),
        (490, 50, True),
    ]
    return [top_left, top_right, bottom_right, diagonal]


def option_dup_glyph():
    return [
        [(x - ADVANCE, y, on) for x, y, on in contour]
        for contour in option_glyph()
    ]


def notdef_glyph():
    return [rect_cw(100, 100, 700, 620), rect_ccw(180, 180, 620, 540)]


def check_windings(name, contours):
    for i, contour in enumerate(contours):
        area = signed_area(contour)
        if i == 0 or (name == "notdef" and i == 2):
            assert area < 0, f"{name} contour {i} should be clockwise"
        else:
            assert area != 0, f"{name} contour {i} is degenerate"
    # Every glyph has a clockwise outer contour; holes (and the square's inner ring)
    # must be counter-clockwise.
    outer = signed_area(contours[0])
    assert outer < 0, f"{name} outer contour is not clockwise"
    if name == "shift":
        assert signed_area(contours[1]) > 0, "shift hole is not counter-clockwise"
    if name == "command":
        assert signed_area(contours[1]) > 0, "command square hole is not counter-clockwise"
        for i in range(3, len(contours), 2):
            assert signed_area(contours[i]) > 0, f"command ring hole {i} is not counter-clockwise"


def glyph_bounds(contours):
    xs = [p[0] for contour in contours for p in contour]
    ys = [p[1] for contour in contours for p in contour]
    return min(xs), min(ys), max(xs), max(ys)


def encode_glyph(contours):
    points = [point for contour in contours for point in contour]
    x_min, y_min, x_max, y_max = glyph_bounds(contours)
    out = bytearray()
    out += struct.pack(">hhhhh", len(contours), x_min, y_min, x_max, y_max)
    end_points = []
    total = 0
    for contour in contours:
        total += len(contour)
        end_points.append(total - 1)
    for end in end_points:
        out += struct.pack(">H", end)
    out += struct.pack(">H", 0)  # instructionLength

    flags = bytearray()
    x_bytes = bytearray()
    y_bytes = bytearray()
    prev_x = 0
    prev_y = 0
    for x, y, on_curve in points:
        dx = x - prev_x
        dy = y - prev_y
        prev_x, prev_y = x, y

        flag = 0x01 if on_curve else 0x00
        if dx == 0:
            flag |= 0x10
        elif -255 <= dx <= 255:
            flag |= 0x02
            if dx > 0:
                flag |= 0x10
                x_bytes.append(dx)
            else:
                x_bytes.append(-dx)
        else:
            x_bytes += struct.pack(">h", dx)

        if dy == 0:
            flag |= 0x20
        elif -255 <= dy <= 255:
            flag |= 0x04
            if dy > 0:
                flag |= 0x20
                y_bytes.append(dy)
            else:
                y_bytes.append(-dy)
        else:
            y_bytes += struct.pack(">h", dy)
        flags.append(flag)

    out += flags
    out += x_bytes
    out += y_bytes
    while len(out) % 4:
        out.append(0)
    return bytes(out), (x_min, y_min, x_max, y_max)


def build_cmap(mapping):
    # mapping: glyph id -> list of code points (we use one code point each).
    pairs = sorted((code, gid) for gid, codes in mapping.items() for code in codes)
    segments = [(code, code, gid) for code, gid in pairs]
    segments.append((0xFFFF, 0xFFFF, 0))
    seg_count = len(segments)
    seg_count_x2 = seg_count * 2
    entry_selector = int(math.floor(math.log2(seg_count)))
    search_range = 2 * (1 << entry_selector)
    range_shift = seg_count_x2 - search_range

    end_codes = b"".join(struct.pack(">H", end) for _, end, _ in segments)
    start_codes = b"".join(struct.pack(">H", start) for start, _, _ in segments)
    deltas = b"".join(
        struct.pack(">H", (gid - start) & 0xFFFF) for start, _, gid in segments
    )
    range_offsets = b"".join(struct.pack(">H", 0) for _ in segments)
    length = 16 + 8 * seg_count
    subtable = struct.pack(
        ">HHHHHHH",
        4,
        length,
        0,
        seg_count_x2,
        search_range,
        entry_selector,
        range_shift,
    )
    subtable += end_codes + struct.pack(">H", 0) + start_codes + deltas + range_offsets
    return struct.pack(">HHHHI", 0, 1, 3, 1, 12) + subtable


def build_gsub(source_gid, second_gid):
    def u16(*values):
        return struct.pack(">" + "H" * len(values), *values)

    script_list = u16(1) + b"DFLT" + u16(8)
    script = u16(4, 0) + u16(0, 0xFFFF, 1, 0)

    feature_list = u16(1) + b"ccmp" + u16(8)
    feature = u16(0, 1, 0)

    coverage = u16(1, 1, source_gid)
    sequence = u16(2, source_gid, second_gid)
    subtable = u16(1, 8, 1, 8 + len(coverage)) + coverage + sequence
    lookup = u16(2, 0, 1, 8) + subtable
    lookup_list = u16(1, 4) + lookup

    script_offset = 10
    feature_offset = script_offset + len(script_list) + len(script)
    lookup_offset = feature_offset + len(feature_list) + len(feature)
    header = struct.pack(">I", 0x00010000) + u16(
        script_offset, feature_offset, lookup_offset
    )
    return header + script_list + script + feature_list + feature + lookup_list


def build_name():
    records = [
        (1, "ShortcutSymbols"),
        (2, "Regular"),
        (3, "ShortcutSymbols original Subspace Systems"),
        (4, "ShortcutSymbols"),
        (6, "ShortcutSymbols-Regular"),
    ]
    strings = bytearray()
    entries = []
    for name_id, text in records:
        data = text.encode("utf-16-be")
        entries.append((3, 1, 0x0409, name_id, len(data), len(strings)))
        strings += data
    header = struct.pack(">HHH", 0, len(records), 6 + 12 * len(records))
    records_bytes = b"".join(
        struct.pack(">HHHHHH", platform, encoding, language, name_id, length, offset)
        for platform, encoding, language, name_id, length, offset in entries
    )
    return header + records_bytes + bytes(strings)


def table_checksum(data):
    padded = data + b"\x00" * ((4 - len(data) % 4) % 4)
    total = 0
    for i in range(0, len(padded), 4):
        total = (total + struct.unpack(">I", padded[i : i + 4])[0]) & 0xFFFFFFFF
    return total


def build_font():
    glyph_specs = [
        ("notdef", notdef_glyph()),
        ("command", command_glyph()),
        ("shift", shift_glyph()),
        ("option", option_glyph()),
        ("option_dup", option_dup_glyph()),
    ]
    advances = {
        "notdef": ADVANCE,
        "command": ADVANCE,
        "shift": ADVANCE,
        "option": ADVANCE,
        "option_dup": ADVANCE,
    }
    for name, contours in glyph_specs:
        check_windings(name, contours)

    glyf = bytearray()
    loca_offsets = []
    boxes = {}
    max_points = 0
    max_contours = 0
    for name, contours in glyph_specs:
        loca_offsets.append(len(glyf))
        encoded, box = encode_glyph(contours)
        glyf += encoded
        boxes[name] = box
        max_points = max(max_points, sum(len(c) for c in contours))
        max_contours = max(max_contours, len(contours))
    loca_offsets.append(len(glyf))
    loca = b"".join(struct.pack(">I", offset) for offset in loca_offsets)

    global_x_min = min(box[0] for box in boxes.values())
    global_y_min = min(box[1] for box in boxes.values())
    global_x_max = max(box[2] for box in boxes.values())
    global_y_max = max(box[3] for box in boxes.values())

    # Glyph 0 is .notdef, 1 is U+2318, 2 is U+21E7, 3 is U+2325.
    cmap = build_cmap(
        {
            1: [0x2318],
            2: [0x21E7],
            3: [0x2325],
        }
    )

    lsbs = []
    right_sides = []
    extents = []
    for name, _ in glyph_specs:
        x_min, _, x_max, _ = boxes[name]
        lsbs.append(x_min)
        right_sides.append(advances[name] - x_max)
        extents.append(x_max)

    hmtx = b"".join(
        struct.pack(">Hh", advances[name], lsb)
        for (name, _), lsb in zip(glyph_specs, lsbs)
    )
    hhea = (
        struct.pack(">I", 0x00010000)
        + struct.pack(">hhh", ASCENT, DESCENT, 0)
        + struct.pack(">H", ADVANCE)
        + struct.pack(">hhh", min(lsbs), min(right_sides), max(extents))
        + struct.pack(">hhh", 1, 0, 0)
        + struct.pack(">hhhh", 0, 0, 0, 0)
        + struct.pack(">hH", 0, len(glyph_specs))
    )

    maxp = struct.pack(">I", 0x00010000) + struct.pack(">H", len(glyph_specs))
    maxp += struct.pack(
        ">HHHHHHHHHHHHH",
        max_points,
        max_contours,
        0,
        0,
        2,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
        0,
    )

    os2 = (
        struct.pack(">HhHHH", 4, ADVANCE, 400, 5, 0)
        + struct.pack(">hhhhhhhhhhh", 650, 600, 0, 75, 650, 600, 0, 350, 50, 250, 0)
        + bytes(10)
        + struct.pack(">IIII", 0, 0, 0, 0)
        + b"DRYD"
        + struct.pack(">HHH", 0x0040, 0x21E7, 0x2325)
        + struct.pack(">hhh", ASCENT, DESCENT, 0)
        + struct.pack(">HH", ASCENT, -DESCENT)
        + struct.pack(">II", 0, 0)
        + struct.pack(">hh", 500, 700)
        + struct.pack(">HHH", 0, 32, 0)
    )
    assert len(os2) == 96

    head = bytearray()
    head += struct.pack(">I", 0x00010000)
    head += struct.pack(">I", 0x00010000)
    head += struct.pack(">I", 0)  # checkSumAdjustment, patched later
    head += struct.pack(">I", 0x5F0F3CF5)
    head += struct.pack(">HH", 0x0003, UNITS_PER_EM)
    head += struct.pack(">qq", FIXED_TIME, FIXED_TIME)
    head += struct.pack(
        ">hhhh", global_x_min, global_y_min, global_x_max, global_y_max
    )
    head += struct.pack(">HHhhh", 0, 8, 2, 1, 0)
    assert len(head) == 54

    post = (
        struct.pack(">I", 0x00030000)
        + struct.pack(">I", 0)
        + struct.pack(">hh", -100, 50)
        + struct.pack(">I", 0)
        + struct.pack(">IIII", 0, 0, 0, 0)
    )
    assert len(post) == 32

    name = build_name()

    tables = {
        "OS/2": os2,
        "cmap": cmap,
        "glyf": bytes(glyf),
        "head": bytes(head),
        "hhea": hhea,
        "hmtx": hmtx,
        "loca": loca,
        "maxp": maxp,
        "name": name,
        "post": post,
        "GSUB": build_gsub(3, 4),
    }
    tags = sorted(tables)
    num_tables = len(tags)
    entry_selector = int(math.floor(math.log2(num_tables)))
    search_range = (1 << entry_selector) * 16
    range_shift = num_tables * 16 - search_range
    header = struct.pack(
        ">IHHHH",
        0x00010000,
        num_tables,
        search_range,
        entry_selector,
        range_shift,
    )

    offset = len(header) + 16 * num_tables
    records = []
    body = bytearray()
    head_offset = None
    for tag in tags:
        data = tables[tag]
        if tag == "head":
            head_offset = offset
        checksum = table_checksum(data)
        records.append(struct.pack(">4sIII", tag.encode("ascii"), checksum, offset, len(data)))
        body += data
        pad = (4 - len(data) % 4) % 4
        body += b"\x00" * pad
        offset += len(data) + pad

    font = bytearray(header + b"".join(records) + body)
    assert len(font) % 4 == 0
    total = table_checksum(bytes(font))
    adjustment = (0xB1B0AFBA - total) & 0xFFFFFFFF
    assert head_offset is not None
    struct.pack_into(">I", font, head_offset + 8, adjustment)
    assert table_checksum(bytes(font)) == 0xB1B0AFBA
    return bytes(font)


def main():
    output = Path(__file__).resolve().parent / "ShortcutSymbols.ttf"
    output.write_bytes(build_font())


if __name__ == "__main__":
    main()
