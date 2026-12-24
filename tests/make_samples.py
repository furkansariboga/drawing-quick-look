#!/usr/bin/env python3
"""Writes the DXF files that the tests read: make_samples.py <directory>

All of them are made here from scratch, so they are free to use.
"""
import math
import os
import struct
import sys


def ascii_file(tags, encoding="utf-8"):
    return "".join(f"{code:3}\r\n{value}\r\n" for code, value in tags).encode(encoding)


def binary_file(tags, wide=True, encoding="utf-8"):
    out = [b"AutoCAD Binary DXF\r\n\x1a\0"]
    for code, value in tags:
        out.append(struct.pack("<h", code) if wide else bytes([code]) if code < 255 else b"\xff" + struct.pack("<h", code))
        if 10 <= code <= 59 or 110 <= code <= 149 or 210 <= code <= 239:
            out.append(struct.pack("<d", float(value)))
        elif 60 <= code <= 79 or 170 <= code <= 179 or 270 <= code <= 289:
            out.append(struct.pack("<h", int(value)))
        elif 90 <= code <= 99 or 420 <= code <= 429:
            out.append(struct.pack("<i", int(value)))
        elif 290 <= code <= 299:
            out.append(bytes([int(value)]))
        else:
            out.append(str(value).encode(encoding) + b"\0")
    return b"".join(out)


def point(p, code=10):
    p = tuple(p) + (0,) * (3 - len(p))
    return [(code, p[0]), (code + 10, p[1]), (code + 20, p[2])]


def entity(kind, *tags, layer="0", **extra):
    common = [(0, kind), (8, layer)]
    for name, code in (("color", 62), ("rgb", 420), ("linetype", 6), ("scale", 48)):
        if name in extra:
            common.append((code, extra[name]))
    return common + [t for part in tags for t in (part if isinstance(part, list) else [part])]


def line(a, b, **k):
    return entity("LINE", point(a), point(b, 11), **k)


def circle(c, r, **k):
    return entity("CIRCLE", point(c), (40, r), **k)


def arc(c, r, a, b, **k):
    return entity("ARC", point(c), (40, r), (50, a), (51, b), **k)


def polyline(points, closed=True, **k):
    """Points with an optional bulge."""
    tags = [(90, len(points)), (70, int(closed))]
    for p in points:
        tags += [(10, p[0]), (20, p[1])] + ([(42, p[2])] if len(p) > 2 else [])
    return entity("LWPOLYLINE", tags, **k)


def rectangle(x, y, w, h, r=0.0, **k):
    if not r:
        return polyline([(x, y), (x + w, y), (x + w, y + h), (x, y + h)], **k)
    b = math.tan(math.pi / 8)
    return polyline([(x + r, y), (x + w - r, y, b), (x + w, y + r), (x + w, y + h - r, b), (x + w - r, y + h),
                     (x + r, y + h, b), (x, y + h - r), (x, y + r, b)], **k)


def text(at, height, content, *more, **k):
    return entity("TEXT", point(at), (40, height), (1, content), *more, **k)


def insert(name, at, *more, **k):
    return entity("INSERT", (2, name), point(at), *more, **k)


def block(name, entities, base=(0, 0)):
    return [(0, "BLOCK"), (8, "0"), (2, name), (70, 0)] + point(base) + entities + [(0, "ENDBLK"), (8, "0")]


def hatch(loops, *more, solid=True, pattern=(), **k):
    tags = [(10, 0), (20, 0), (30, 0), (2, "SOLID" if solid else "ANSI31"), (70, int(solid)), (71, 0), (91, len(loops))]
    for loop in loops:
        tags += loop + [(97, 0)]
    tags += [(75, 0), (76, 1)]
    if not solid:
        tags += [(52, 0), (41, 1), (77, 0), (78, len(pattern))]
        for angle, base, offset, dashes in pattern:
            tags += [(53, angle), (43, base[0]), (44, base[1]), (45, offset[0]), (46, offset[1]), (79, len(dashes))]
            tags += [(49, d) for d in dashes]
    return entity("HATCH", tags, [(98, 0)], *more, **k)


def polygon_loop(points):
    return [(92, 3), (72, 1), (73, 1), (93, len(points))] + [t for p in points for t in ((10, p[0]), (20, p[1]), (42, p[2] if len(p) > 2 else 0))]


def circle_loop(c, r):
    return [(92, 1), (93, 1), (72, 2), (10, c[0]), (20, c[1]), (40, r), (50, 0), (51, 360), (73, 1)]


LINETYPES = {"CENTER": [31.75, -6.35, 6.35, -6.35], "HIDDEN": [6.35, -3.175], "DASHDOT": [12.7, -6.35, 0, -6.35]}


def drawing(entities, blocks=(), layers=(), units=4, version="AC1027", page="ANSI_1254", linetype_scale=0.2):
    tags = [(999, "Made by tests/make_samples.py of Drawing Quick Look"), (0, "SECTION"), (2, "HEADER"), (9, "$ACADVER"), (1, version),
            (9, "$DWGCODEPAGE"), (3, page), (9, "$INSUNITS"), (70, units), (9, "$LTSCALE"), (40, linetype_scale),
            (9, "$DIMASZ"), (40, 3), (9, "$DIMTXT"), (40, 3), (0, "ENDSEC"), (0, "SECTION"), (2, "TABLES"),
            (0, "TABLE"), (2, "LTYPE"), (70, len(LINETYPES))]
    for name, dashes in LINETYPES.items():
        tags += [(0, "LTYPE"), (2, name), (70, 0), (3, ""), (72, 65), (73, len(dashes)), (40, sum(map(abs, dashes)))] + [(49, d) for d in dashes]
    tags += [(0, "ENDTAB"), (0, "TABLE"), (2, "LAYER"), (70, len(layers) + 1)]
    for name, color, linetype, flags in [("0", 7, "CONTINUOUS", 0)] + list(layers):
        tags += [(0, "LAYER"), (2, name), (70, flags), (62, color), (6, linetype)]
    tags += [(0, "ENDTAB"), (0, "TABLE"), (2, "STYLE"), (70, 2)]
    for name, font in (("STANDARD", "arial.ttf"), ("ENGRAVE", "romans.shx")):
        tags += [(0, "STYLE"), (2, name), (70, 0), (40, 0), (41, 1), (50, 0), (3, font)]
    tags += [(0, "ENDTAB"), (0, "ENDSEC"), (0, "SECTION"), (2, "BLOCKS")]
    for b in blocks:
        tags += b
    return tags + [(0, "ENDSEC"), (0, "SECTION"), (2, "ENTITIES")] + entities + [(0, "ENDSEC"), (0, "EOF")]


LAYERS = [("CUT", 1, "CONTINUOUS", 0), ("ENGRAVE", 5, "CONTINUOUS", 0), ("AXES", 3, "CENTER", 0), ("DIM", 8, "CONTINUOUS", 0),
          ("HATCH", 4, "CONTINUOUS", 0), ("OFF", -2, "CONTINUOUS", 0), ("FROZEN", 6, "CONTINUOUS", 1)]


def dimension(number, a, b, y, label):
    """Horizontal, with its picture in a block, as CAD programs write it."""
    name = f"*D{number}"
    s = 1 if y > a[1] else -1
    picture = (line((a[0], a[1] + 2 * s), (a[0], y + 2 * s)) + line((b[0], b[1] + 2 * s), (b[0], y + 2 * s)) + line((a[0], y), (b[0], y))
               + entity("SOLID", point((a[0], y)), point((a[0] + 3, y + 0.5), 11), point((a[0] + 3, y - 0.5), 12), point((a[0] + 3, y - 0.5), 13))
               + entity("SOLID", point((b[0], y)), point((b[0] - 3, y + 0.5), 11), point((b[0] - 3, y - 0.5), 12), point((b[0] - 3, y - 0.5), 13))
               + entity("MTEXT", point(((a[0] + b[0]) / 2, y + 1)), (40, 3.5), (41, 0), (71, 8), (1, label)))
    return block(name, picture), entity("DIMENSION", (2, name), point((b[0], y)), point(a, 13), point(b, 14), (70, 32), layer="DIM")


def plate():
    """A plate for a laser cutter: 160 x 100 mm."""
    e = rectangle(0, 0, 160, 100, 12, layer="CUT")
    screw = circle((0, 0), 3.2) + circle((0, 0), 6, linetype="HIDDEN", color=8) + line((-8, 0), (8, 0), layer="AXES") + line((0, -8), (0, 8), layer="AXES")
    for x in (14, 146):
        for y in (14, 86):
            e += insert("SCREW", (x, y), layer="CUT")
    center = (58, 50)
    e += circle(center, 26, layer="CUT") + circle(center, 33, layer="AXES")
    for i in range(6):
        a = math.radians(60 * i + 30)
        e += circle((center[0] + 33 * math.cos(a), center[1] + 33 * math.sin(a)), 2.6, layer="CUT")
    e += line((18, 50), (98, 50), layer="AXES") + line((58, 10), (58, 90), layer="AXES")
    # Slots, as lines with round ends.
    for i in range(4):
        y = 32 + i * 12
        e += polyline([(112, y - 2.5), (138, y - 2.5, 1), (138, y + 2.5), (112, y + 2.5, 1)], layer="CUT")
    ring = [circle_loop(center, 23), circle_loop(center, 15)]
    e += circle(center, 23, layer="HATCH") + circle(center, 15, layer="HATCH")
    e += hatch(ring, solid=False, pattern=[(45, (0, 0), (-1.8, 1.8), [])], layer="HATCH")
    e += hatch([polygon_loop([(center[0] + 9 * math.cos(math.radians(a)), center[1] + 9 * math.sin(math.radians(a))) for a in range(90, 450, 60)]),
                circle_loop(center, 4)], layer="HATCH", rgb=0xF08A24)
    e += text((116, 84), 6, "Şablon №3", (11, 116), (21, 84), (72, 1), (73, 2), (7, "ENGRAVE"), layer="ENGRAVE")
    e += entity("SPLINE", (70, 8), (71, 3), (72, 11), (73, 7), (74, 0), [(40, k) for k in (0, 0, 0, 0, 1, 2, 3, 4, 4, 4, 4)],
                [t for i in range(7) for t in point((104 + i * 4.5, 20 + (6 if i % 2 else -4)))], layer="ENGRAVE")
    e += circle((80, 50), 60, layer="OFF") + circle((80, 50), 500, layer="FROZEN")
    b1, d1 = dimension(1, (0, 0), (160, 0), -14, "160")
    b2, d2 = dimension(2, (14, 86), (146, 86), 110, "132 {\\H0.7x;±0.1}")
    e += d1 + d2
    e += entity("LEADER", (71, 1), (72, 0), (76, 3), point((58 + 26 * 0.7071, 50 - 26 * 0.7071)), point((92, 7)), point((97, 7)), layer="DIM")
    e += entity("MTEXT", point((98, 7)), (40, 3), (41, 0), (71, 4), (1, "%%c52 H7"), layer="DIM")
    return drawing(e, [block("SCREW", screw), b1, b2], LAYERS)


def body():
    """A bracket in 3D: faces, a mesh of polygons, and lines."""
    e = []

    def face(*p, hidden=0, **k):
        p = list(p) + [p[-1]] * (4 - len(p))
        return entity("3DFACE", point(p[0]), point(p[1], 11), point(p[2], 12), point(p[3], 13), (70, hidden), **k)

    # An L profile, 60 wide.
    profile = [(0, 0), (80, 0), (80, 10), (10, 10), (10, 60), (0, 60)]
    for i, (x, z) in enumerate(profile):
        x2, z2 = profile[(i + 1) % 6]
        e += face((x, 0, z), (x2, 0, z2), (x2, 60, z2), (x, 60, z), layer="PART")
    for y in (0, 60):
        e += face((0, y, 0), (80, y, 0), (80, y, 10), (0, y, 10), hidden=4, layer="PART")
        e += face((0, y, 10), (10, y, 10), (10, y, 60), (0, y, 60), hidden=1, layer="PART")
    # A tube, as an M x N mesh.
    n = 32
    rings = [(14, 10), (14, 26), (9, 26), (9, 10)]
    vertices = []
    for r, z in rings:
        for i in range(n):
            a = 2 * math.pi * i / n
            vertices += entity("VERTEX", point((48 + r * math.cos(a), 30 + r * math.sin(a), z)), (70, 64), layer="TUBE")
    e += entity("POLYLINE", (66, 1), point((0, 0)), (70, 16 + 32 + 1), (71, len(rings)), (72, n), layer="TUBE") + vertices + [(0, "SEQEND"), (8, "TUBE")]
    # A rib, as a polyface.
    p = [(10, 27, 10), (30, 27, 10), (10, 27, 40), (10, 33, 10), (30, 33, 10), (10, 33, 40)]
    faces = [(1, 2, 3), (4, 6, 5), (2, 5, 6, 3), (1, 4, 5, 2), (1, 3, 6, 4)]
    e += entity("POLYLINE", (66, 1), point((0, 0)), (70, 64), (71, 6), (72, 5), layer="PART")
    for q in p:
        e += entity("VERTEX", point(q), (70, 192), layer="PART")
    for f in faces:
        e += entity("VERTEX", point((0, 0)), (70, 128), [(71 + i, v) for i, v in enumerate(f)], layer="PART")
    e += [(0, "SEQEND"), (8, "PART")]
    e += circle((48, 30, 26), 20, layer="AXES") + line((48, 30, -10), (48, 30, 45), layer="AXES")
    # In the plane of the wall: X comes out of it.
    e += entity("CIRCLE", point((30, 45, 10)), (40, 5), [(210, 1), (220, 0), (230, 0)], layer="AXES")
    return drawing(e, layers=[("PART", 5, "CONTINUOUS", 0), ("TUBE", 30, "CONTINUOUS", 0), ("AXES", 1, "CENTER", 0)])


def everything():
    """One of each, in a grid of 40 x 40 cells."""
    e, blocks = [], []
    cells = iter([(x * 40, -y * 40) for y in range(8) for x in range(6)])
    label = lambda x, y, s: text((x + 1, y + 1), 2.5, s, color=8)

    x, y = next(cells)
    e += label(x, y, "LINE, linetypes")
    for i, t in enumerate(("CONTINUOUS", "CENTER", "HIDDEN", "DASHDOT")):
        e += line((x + 5, y + 10 + i * 6), (x + 35, y + 10 + i * 6), linetype=t, color=i + 1)
    x, y = next(cells)
    e += label(x, y, "CIRCLE, ARC") + circle((x + 20, y + 20), 14) + arc((x + 20, y + 20), 10, 300, 120, color=1) + arc((x + 20, y + 20), 7, 30, 330, color=5)
    x, y = next(cells)
    e += label(x, y, "ELLIPSE") + entity("ELLIPSE", point((x + 20, y + 20)), point((14, 5), 11), (40, 0.4), (41, 0), (42, 6.283185307179586))
    e += entity("ELLIPSE", point((x + 20, y + 20)), point((10, 10), 11), (40, 0.3), (41, 0), (42, 3.1415926), color=6)
    x, y = next(cells)
    e += label(x, y, "LWPOLYLINE, widths")
    e += entity("LWPOLYLINE", (90, 4), (70, 0), (43, 2), (10, x + 5), (20, y + 10), (10, x + 15), (20, y + 30), (42, -0.7), (10, x + 30), (20, y + 30), (10, x + 34), (20, y + 10), color=140)
    e += entity("LWPOLYLINE", (90, 2), (70, 0), (10, x + 12), (20, y + 10), (40, 0), (41, 4), (10, x + 26), (20, y + 10), color=1)
    x, y = next(cells)
    e += label(x, y, "POLYLINE")
    corners = [(x + 6, y + 8, 0), (x + 34, y + 8, 1), (x + 34, y + 24, 0), (x + 6, y + 32, 0)]
    e += entity("POLYLINE", (66, 1), point((0, 0)), (70, 1), color=3)
    for c in corners:
        e += entity("VERTEX", point(c[:2]), (42, c[2] * 0.6))
    e += [(0, "SEQEND"), (8, "0")]
    x, y = next(cells)
    e += label(x, y, "SPLINE, fit points")
    e += entity("SPLINE", (70, 8), (71, 3), (74, 5), [t for i, h in enumerate((8, 30, 12, 32, 10)) for t in point((x + 5 + i * 7, y + h), 11)], color=2)
    w = math.sqrt(0.5)
    ring = [(1, 0, 1), (1, 1, w), (0, 1, 1), (-1, 1, w), (-1, 0, 1), (-1, -1, w), (0, -1, 1), (1, -1, w), (1, 0, 1)]
    e += entity("SPLINE", (70, 13), (71, 2), [(40, k) for k in (0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 4)], [(41, c[2]) for c in ring],
                [t for c in ring for t in point((x + 20 + c[0] * 6, y + 20 + c[1] * 6))], color=4)
    x, y = next(cells)
    e += label(x, y, "POINT, SOLID, TRACE")
    for i in range(5):
        e += entity("POINT", point((x + 8 + i * 6, y + 10)), color=i + 1)
    e += entity("SOLID", point((x + 6, y + 16)), point((x + 18, y + 16), 11), point((x + 6, y + 30), 12), point((x + 18, y + 30), 13), color=40)
    e += entity("TRACE", point((x + 22, y + 16)), point((x + 34, y + 16), 11), point((x + 28, y + 30), 12), point((x + 28, y + 30), 13), color=200)
    x, y = next(cells)
    e += label(x, y, "TEXT alignment")
    for i, (h, v, s) in enumerate(((0, 0, "Left"), (1, 0, "Center"), (2, 0, "Right"), (4, 0, "Middle"))):
        at = (x + 20, y + 10 + i * 6)
        e += text(at, 3, s, point(at, 11), (72, h), (73, v), color=i + 1) + entity("POINT", point(at), color=1)
    e += text((x + 4, y + 35), 2, "Fit to width", point((x + 36, y + 35), 11), (72, 5))
    x, y = next(cells)
    e += label(x, y, "TEXT: ığüşöç İĞÜŞÖÇ")
    e += text((x + 4, y + 10), 3, "45%%d %%c10 %%p0.1", color=5) + text((x + 4, y + 17), 3, "%%uunder%%u \\U+0130z", color=1)
    e += text((x + 36, y + 24), 3, "Mirrored", (71, 2), color=6) + text((x + 4, y + 30), 3, "Oblique", (51, 20), (41, 1.5), color=30)
    e += text((x + 30, y + 26), 3, "Turned", (50, 60), color=3)
    x, y = next(cells)
    e += label(x, y, "MTEXT")
    e += entity("MTEXT", point((x + 3, y + 37)), (40, 2.5), (41, 34), (71, 1), (3, "{\\fTimes New Roman|b1|i0;Bold} and \\C1;red\\C256; words that are "),
                (1, "wrapped at the end of a line.\\PTolerance \\S+0.1^-0.2; or \\S1/2;\\P{\\H1.6x;Large} \\Lunder\\l"))
    x, y = next(cells)
    e += label(x, y, "INSERT, nested, array")
    blocks.append(block("DOT", circle((0, 0), 1) + line((-1.5, 0), (1.5, 0), color=0)))
    blocks.append(block("PAIR", insert("DOT", (-2, 0), color=0) + insert("DOT", (2, 0), (41, 1.5), (42, 0.7), color=1)))
    e += insert("PAIR", (x + 8, y + 10), (50, 30), (70, 3), (71, 3), (44, 10), (45, 8), color=5)
    e += insert("PAIR", (x + 34, y + 34), (41, -1), color=3)
    x, y = next(cells)
    e += label(x, y, "ATTRIB")
    blocks.append(block("TAG", rectangle(0, 0, 30, 10) + entity("ATTDEF", point((2, 3)), (40, 4), (1, "default"), (2, "NAME"), (3, "Name?"), (70, 0))))
    e += insert("TAG", (x + 5, y + 14), (66, 1)) + entity("ATTRIB", point((x + 7, y + 17)), (40, 4), (1, "Parça 7"), (2, "NAME"), (70, 0), color=1) + [(0, "SEQEND"), (8, "0")]
    x, y = next(cells)
    e += label(x, y, "HATCH, islands")
    square = lambda a, b: polygon_loop([(x + a, y + a), (x + b, y + a), (x + b, y + b), (x + a, y + b)])
    e += hatch([square(6, 34), square(10, 30), square(14, 26)], color=52)
    x, y = next(cells)
    e += label(x, y, "HATCH, pattern")
    edges = [(92, 1), (93, 3), (72, 1), (10, x + 6), (20, y + 8), (11, x + 34), (21, y + 8),
             (72, 2), (10, x + 20), (20, y + 8), (40, 14), (50, 0), (51, 90), (73, 1), (72, 1), (10, x + 20), (20, y + 22), (11, x + 6), (21, y + 8)]
    e += hatch([edges], solid=False, pattern=[(0, (0, 0), (0, 2), [2, -1]), (90, (0, 0), (-2, 0), [])], color=3)
    e += hatch([[(92, 1), (93, 1), (72, 3), (10, x + 20), (20, y + 31), (11, 10), (21, 0), (40, 0.4), (50, 0), (51, 360), (73, 1)]],
               solid=False, pattern=[(45, (0, 0), (-1, 1), [0, -1])], color=1)
    x, y = next(cells)
    e += label(x, y, "DIMENSION, no picture")
    e += entity("DIMENSION", point((x + 32, y + 28)), point((x + 8, y + 10), 13), point((x + 32, y + 14), 14), (70, 0), (50, 0), color=4)
    x, y = next(cells)
    e += label(x, y, "LEADER, MULTILEADER")
    e += entity("LEADER", (71, 1), (72, 1), point((x + 5, y + 10)), point((x + 15, y + 20)), point((x + 30, y + 12)), color=1)
    e += entity("MULTILEADER", (300, "CONTEXT_DATA{"), (40, 1), point((x + 22, y + 32)), (41, 2.5), (290, 1), (304, "Not\\Pİki"), point((x + 25, y + 34), 12),
                point((1, 0), 13), (43, 0), (171, 1), (302, "LEADER{"), (290, 1), point((x + 20, y + 32)), point((1, 0), 11), (40, 4), (304, "LEADER_LINE{"),
                point((x + 8, y + 24)), (91, 0), (305, "}"), (303, "}"), (301, "}"), (42, 3), color=5)
    x, y = next(cells)
    e += label(x, y, "MLINE")
    e += entity("MLINE", (2, "STANDARD"), (40, 1), (70, 0), (71, 1), (72, 2), (73, 2), point((x + 5, y + 10)),
                *[part for cx, cy, m in ((5, 10, (0, 1)), (30, 10, (-1, 1)), (30, 34, (-1, 0))) for part in
                  (point((x + cx, y + cy), 11), point((1, 0), 12), point(m, 13), [(74, 2), (41, 0), (41, 0), (75, 0), (74, 2), (41, 3), (41, 0), (75, 0)])], color=2)
    x, y = next(cells)
    e += label(x, y, "OCS, mirrored")
    down = [(210, 0), (220, 0), (230, -1)]
    e += arc((-(x + 20), y + 20), 12, 0, 90, color=1) + down
    e += text((-(x + 34), y + 10), 3, "Mirror", down, color=5)
    x, y = next(cells)
    e += label(x, y, "RAY") + entity("RAY", point((x + 20, y + 20)), point((0.6, 0.8), 11), color=253)
    x, y = next(cells)
    e += label(x, y, "ACI colors")
    for i in range(240):
        e += line((x + 4 + i % 24 * 1.35, y + 8 + i // 24 * 2.6), (x + 4 + i % 24 * 1.35, y + 10 + i // 24 * 2.6), color=10 + i % 24 * 10 + i // 24)
    e += entity("3DSOLID", (70, 1)) + entity("IMAGE", point((0, 0))) + entity("3DSOLID", (70, 1))
    return drawing(e, blocks, LAYERS)


def main():
    folder = sys.argv[1]
    os.makedirs(folder, exist_ok=True)

    def write(name, data):
        with open(os.path.join(folder, name), "wb") as f:
            f.write(data)

    write("plate.dxf", ascii_file(plate()))
    write("plate-binary.dxf", binary_file(plate()))
    write("body.dxf", ascii_file(body()))
    write("everything.dxf", ascii_file(everything()))
    old = drawing(line((0, 0), (90, 0)) + line((90, 0), (90, 30)) + line((90, 30), (0, 30)) + line((0, 30), (0, 0))
                  + text((6, 11), 8, "Ağır iş şefi", color=1), version="AC1009", units=0)
    write("old.dxf", ascii_file(old, "cp1254"))
    write("old-binary.dxf", binary_file(old, wide=False, encoding="cp1254"))
    write("solid-only.dxf", ascii_file(drawing(entity("3DSOLID", (70, 1)))))
    write("cut-off.dxf", ascii_file(plate())[:5000])
    grid = []
    for i in range(300):
        for j in range(200):
            grid += circle((i * 3, j * 3), 1.2, color=1 + (i + j) % 6) + line((i * 3, j * 3), (i * 3 + 2, j * 3 + 1))
    write("large.dxf", ascii_file(drawing(grid)))


main()
