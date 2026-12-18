#!/usr/bin/env python3
"""Every qsTr() string of the QML has a pt-BR translation, and every counted
string (%n) has its English plural forms. Run by bin/test."""
import glob
import json
import os
import re
import sys

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
catalogs = {code: json.load(open(os.path.join(root, "src", "i18n", code + ".json"), encoding="utf-8"))
            for code in ("en", "pt-BR")}
pattern = re.compile(r'qsTr\(\s*"((?:[^"\\]|\\.)*)"')
strings = {}
for path in glob.glob(os.path.join(root, "src", "**", "*.qml"), recursive=True):
    with open(path, encoding="utf-8") as f:
        for m in pattern.finditer(f.read()):
            text = json.loads('"' + m.group(1) + '"')
            strings.setdefault(text, set()).add(os.path.relpath(path, root))

# The C++ side (tr() in src/*.cpp), with adjacent literals joined as the
# compiler joins them.
cpp_pattern = re.compile(r'\btr\(\s*((?:"(?:[^"\\]|\\.)*"\s*)+)[,)]')
literal = re.compile(r'"((?:[^"\\]|\\.)*)"')
for path in glob.glob(os.path.join(root, "src", "*.cpp")):
    with open(path, encoding="utf-8") as f:
        for m in cpp_pattern.finditer(f.read()):
            text = "".join(json.loads('"' + part + '"') for part in literal.findall(m.group(1)))
            strings.setdefault(text, set()).add(os.path.relpath(path, root))

problems = []
for text, files in sorted(strings.items()):
    where = ", ".join(sorted(files))
    if text not in catalogs["pt-BR"]:
        problems.append(f"sem pt-BR: {text!r} ({where})")
    if "%n" in text and text not in catalogs["en"]:
        problems.append(f"sem plural em inglês: {text!r} ({where})")
    form = catalogs["pt-BR"].get(text)
    if isinstance(form, dict) and not {"one", "other"} <= set(form):
        problems.append(f"plural incompleto em pt-BR: {text!r}")

for p in problems:
    print(p)
print(f"{len(strings)} textos, {len(problems)} problema(s)")
sys.exit(1 if problems else 0)
