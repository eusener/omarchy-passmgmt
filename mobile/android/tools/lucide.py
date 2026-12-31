#!/usr/bin/env python3
"""Converte os SVGs do Lucide (ISC) de third_party/icons/lucide em vector drawables.

Uso: tools/lucide.py
Cada SVG gera res/drawable/ctx_<nome>.xml. São os desenhos dos itens por
contexto; os botões usam os Material Symbols de tools/symbols.py.
"""
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "third_party/icons/lucide"
OUT = ROOT / "app/src/main/res/drawable"
SIZES = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "T": 2, "A": 7, "Z": 0}
NUMBER = re.compile(r"[\s,]*([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)", re.I)
FLAG = re.compile(r"[\s,]*([01])")


def spaced(d: str) -> str:
    """O mesmo caminho com um espaço entre os números: o Android não lê os
    indicadores de arco colados ("a2 2 0 012 2")."""
    out, at, command = [], 0, ""
    while d[at:].strip(" ,\n"):
        if m := re.match(r"[\s,]*([A-Za-z])", d[at:]):
            command = m[1]
            at += m.end()
            out.append(command)
        elif not SIZES.get(command.upper()):
            sys.exit(f"caminho inesperado: {d}")
        for i in range(SIZES[command.upper()]):
            m = (FLAG if command in "aA" and i in (3, 4) else NUMBER).match(d, at)
            if not m:
                sys.exit(f"caminho inesperado: {d}")
            at = m.end()
            out.append(m[1])
    return " ".join(out)


def ellipse(cx: float, cy: float, rx: float, ry: float) -> str:
    return f"M {cx - rx:g} {cy:g} a {rx:g} {ry:g} 0 1 0 {2 * rx:g} 0 a {rx:g} {ry:g} 0 1 0 {-2 * rx:g} 0 Z"


def path(tag: str, a: dict) -> str:
    n = lambda key, default=0.0: float(a.get(key, default))
    if tag == "path":
        return spaced(a["d"])
    if tag == "circle":
        return ellipse(n("cx"), n("cy"), n("r"), n("r"))
    if tag == "ellipse":
        return ellipse(n("cx"), n("cy"), n("rx"), n("ry"))
    if tag == "line":
        return f"M {n('x1'):g} {n('y1'):g} L {n('x2'):g} {n('y2'):g}"
    if tag == "polyline":
        return "M " + a["points"].replace(",", " ")
    if tag == "rect":
        x, y, w, h = n("x"), n("y"), n("width"), n("height")
        r = n("rx", a.get("ry", 0))
        arc = lambda dx, dy: f"a {r:g} {r:g} 0 0 1 {dx:g} {dy:g} " if r else ""
        return (
            f"M {x + r:g} {y:g} h {w - 2 * r:g} {arc(r, r)}v {h - 2 * r:g} {arc(-r, r)}"
            f"h {2 * r - w:g} {arc(-r, -r)}v {2 * r - h:g} {arc(r, -r)}Z"
        )
    sys.exit(f"elemento inesperado: {tag}")


def convert(svg: Path) -> str:
    root = ET.parse(svg).getroot()
    if root.get("viewBox") != "0 0 24 24" or root.get("stroke-width") != "2":
        sys.exit(f"formato inesperado em {svg}")
    body = "\n".join(
        '    <path android:strokeColor="@android:color/white" android:strokeWidth="2" android:strokeLineCap="round"'
        f' android:strokeLineJoin="round" android:pathData="{path(e.tag.split("}")[1], e.attrib)}" />'
        for e in root
    )
    return f"""<?xml version="1.0" encoding="utf-8"?>
<!-- Lucide "{svg.stem}" (ISC), gerado por tools/lucide.py. -->
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="24dp"
    android:height="24dp"
    android:viewportWidth="24"
    android:viewportHeight="24">
{body}
</vector>
"""


if __name__ == "__main__":
    for old in OUT.glob("ctx_*.xml"):
        old.unlink()
    for svg in sorted(SRC.glob("*.svg")):
        (OUT / f"ctx_{svg.stem.replace('-', '_')}.xml").write_text(convert(svg))
