#!/usr/bin/env python3
"""Writes AppIcon.svg, and AppIcon-small.svg for the images of 16 and 32 pixels.

scripts/make-icon.sh runs this and makes the other icon files from them.
"""
import math
from pathlib import Path

YELLOW = "#ffd23c"


def polygon(points):
    return "M" + "L".join(f"{x:.2f},{y:.2f}" for x, y in points) + "Z"


def tile():
    """A superellipse with exponent 5."""
    def axis(value):
        return 512 + 412 * math.copysign(abs(value) ** 0.4, value)
    angles = [2 * math.pi * i / 200 for i in range(200)]
    return polygon([(axis(math.cos(t)), axis(math.sin(t))) for t in angles])


def plate(left, top, right, bottom, step, shoulder, radius):
    """A flat part with one shoulder, as in a drawing: clockwise, with round corners."""
    corners = [(left, top), (step, top), (step, shoulder), (right, shoulder), (right, bottom), (left, bottom)]
    path = ""
    for i, corner in enumerate(corners):
        before, after = corners[i - 1], corners[(i + 1) % len(corners)]
        ends = []
        for other in (before, after):
            length = math.dist(corner, other)
            ends.append(tuple(c + (o - c) * radius / length for c, o in zip(corner, other)))
        inner = i == 2
        path += (f"{'L' if path else 'M'}{ends[0][0]:.2f},{ends[0][1]:.2f}"
                 f"A{radius},{radius} 0 0 {0 if inner else 1} {ends[1][0]:.2f},{ends[1][1]:.2f}")
    return path + "Z"


def circle(x, y, r):
    return f"M{x - r},{y}A{r},{r} 0 1 0 {x + r},{y}A{r},{r} 0 1 0 {x - r},{y}Z"


def icon(outline, holes, marks, dimension, stroke, arrow, extension):
    """`dimension`: the ends of the yellow line, and its height."""
    left, right, y = dimension
    length, half = arrow
    line = f'fill="none" stroke="{YELLOW}" stroke-width="{stroke}" stroke-linecap="round"'
    parts = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">',
        "<defs>",
        f'<path id="tile" d="{tile()}"/>',
        f'<path id="plate" fill-rule="evenodd" d="{outline}{"".join(circle(*h) for h in holes)}"/>',
        '<clipPath id="in-tile"><use href="#tile"/></clipPath>',
        '<linearGradient id="blue" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3f9bff"/><stop offset="1" stop-color="#0a46d8"/></linearGradient>',
        '<linearGradient id="paper" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#cfe1ff"/></linearGradient>',
        '<linearGradient id="shine" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".55"/><stop offset=".5" stop-color="#fff" stop-opacity="0"/></linearGradient>',
        '<filter id="blur-12" x="-20%" y="-20%" width="140%" height="140%" color-interpolation-filters="sRGB"><feGaussianBlur stdDeviation="12"/></filter>',
        "</defs>",
        '<use href="#tile" y="12" fill="#000" fill-opacity=".28" filter="url(#blur-12)"/>',
        '<use href="#tile" fill="url(#blue)"/>',
        '<g clip-path="url(#in-tile)">',
    ]
    if marks:
        parts.append('<use href="#plate" y="14" fill="#04237e" fill-opacity=".45" filter="url(#blur-12)"/>')
    parts.append('<use href="#plate" fill="url(#paper)"/>')
    for x, center, reach in marks:  # the center lines of a hole
        parts.append(f'<path d="M{x - reach},{center}H{x + reach}M{x},{center - reach}V{center + reach}" '
                     f'fill="none" stroke="{YELLOW}" stroke-width="16" stroke-linecap="round"/>')
    if extension:
        parts.append(f'<path d="M{left},{y - extension}V{y + 34}M{right},{y - extension}V{y + 34}" '
                     f'fill="none" stroke="{YELLOW}" stroke-width="16" stroke-linecap="round" opacity=".75"/>')
    parts.append(f'<path d="M{left + length},{y}H{right - length}" {line}/>')
    for x, side in ((left, 1), (right, -1)):
        tip = x + side * 14
        parts.append(f'<path d="{polygon([(tip, y), (tip + side * length, y - half), (tip + side * length, y + half)])}" '
                     f'fill="{YELLOW}" stroke="{YELLOW}" stroke-width="18" stroke-linejoin="round"/>')
    parts += ["</g>", '<use href="#tile" fill="none" stroke="url(#shine)" stroke-width="4"/>', "</svg>"]
    return "\n".join(parts) + "\n"


folder = Path(__file__).parent
(folder / "AppIcon.svg").write_text(icon(
    outline=plate(252, 262, 772, 632, 540, 420, 30), holes=[(396, 422, 84), (668, 526, 42)], marks=[(396, 422, 50)],
    dimension=(252, 772, 748), stroke=32, arrow=(84, 46), extension=66))
(folder / "AppIcon-small.svg").write_text(icon(
    outline=plate(212, 214, 812, 612, 560, 400, 34), holes=[(390, 412, 100)], marks=[],
    dimension=(196, 828, 740), stroke=68, arrow=(150, 92), extension=0))
