#!/usr/bin/env python3
"""Adds translations to the catalogs keeping their order (sorted by key).
Usage: i18n_add.py <code> <json with {english: translation}>"""
import json
import os
import sys

root = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
path = os.path.join(root, "src", "i18n", sys.argv[1] + ".json")
catalog = json.load(open(path, encoding="utf-8"))
catalog.update(json.loads(sys.argv[2]))
with open(path, "w", encoding="utf-8") as f:
    f.write(json.dumps(dict(sorted(catalog.items())), ensure_ascii=False, indent=2) + "\n")
