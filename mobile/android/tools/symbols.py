#!/usr/bin/env python3
"""Baixa ícones Material Symbols Rounded (Apache 2.0) e grava como vector drawables.

Uso: tools/symbols.py lock password shield settings ...
Cada nome gera res/drawable/ic_<nome>.xml e, com --fill, também ic_<nome>_fill.xml.
"""
import re
import sys
import urllib.request
from pathlib import Path

BASE = "https://raw.githubusercontent.com/google/material-design-icons/master/symbols/web"
OUT = Path(__file__).resolve().parent.parent / "app/src/main/res/drawable"


def fetch(name: str, fill: bool) -> str:
    suffix = "_fill1" if fill else ""
    url = f"{BASE}/{name}/materialsymbolsrounded/{name}{suffix}_24px.svg"
    with urllib.request.urlopen(url) as r:
        svg = r.read().decode()
    paths = re.findall(r'<path d="([^"]+)"', svg)
    if not paths or 'viewBox="0 -960 960 960"' not in svg:
        sys.exit(f"formato inesperado em {url}")
    return "\n".join(
        f'        <path android:fillColor="@android:color/white" android:pathData="{d}" />' for d in paths
    )


def write(name: str, fill: bool) -> None:
    body = fetch(name, fill)
    file = OUT / f"ic_{name}{'_fill' if fill else ''}.xml"
    file.write_text(
        f"""<?xml version="1.0" encoding="utf-8"?>
<!-- Material Symbols Rounded "{name}" (Apache 2.0), gerado por tools/symbols.py. -->
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="24dp"
    android:height="24dp"
    android:viewportWidth="960"
    android:viewportHeight="960"
    android:autoMirrored="false">
    <group android:translateY="960">
{body}
    </group>
</vector>
"""
    )
    print(file.relative_to(OUT.parent.parent.parent.parent.parent))


def main() -> None:
    args = sys.argv[1:]
    fill = "--fill" in args
    OUT.mkdir(parents=True, exist_ok=True)
    for name in (a for a in args if not a.startswith("--")):
        write(name, False)
        if fill:
            write(name, True)


if __name__ == "__main__":
    main()
