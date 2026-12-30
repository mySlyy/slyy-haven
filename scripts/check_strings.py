#!/usr/bin/env python3
"""Every text of the Slyy Haven app must have a German translation, and every
translation must still be in use.

usage: scripts/check_strings.py            (exit 1 and a list if not)
"""
import pathlib
import re
import sys

APP = pathlib.Path(__file__).resolve().parent.parent / "macos"

views = [p for p in sorted((APP / "Sources/SlyyHaven").glob("*.swift")) if p.name != "Snapshots.swift"]
source = "\n".join(p.read_text(encoding="utf-8") for p in views)
strings = (APP / "Resources/de.lproj/Localizable.strings").read_text(encoding="utf-8")
german = dict(re.findall(r'^"(.+?)" = "(.+)";$', strings, re.M))

# Literals that are not shown, by what stands before them.
hidden = re.compile(r'(?:import .*|//.*|(?:verbatim|symbol|systemImage|id|forInfoDictionaryKey|fileURLWithPath): '
                    r'|\?\? |Window\(|host: |== |as\? |hasSuffix\(|contains\(|withBundleIdentifier: )$')
used = set()
for line in source.splitlines():
    # A string literal; \(...) may contain one level of parentheses.
    for m in re.finditer(r'"((?:[^"\\]|\\\((?:[^()]|\([^()]*\))*\)|\\.)*)"', line):
        before = line[:m.start()]
        if m[1] and "//" not in before and "systemName:" not in before and not hidden.search(before):
            used.add(re.sub(r"\\\((?:[^()]|\([^()]*\))*\)", "%@", m[1]))

problems = [f"not translated: {k}" for k in sorted(used - german.keys())]
problems += [f"not used: {k}" for k in sorted(german.keys() - used)]
problems += [f"placeholders differ: {k}" for k, v in german.items() if k.count("%@") != v.count("%@")]
print("\n".join(problems) or f"{len(used)} texts, all translated")
sys.exit(bool(problems))
