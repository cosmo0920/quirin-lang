#!/usr/bin/env python3
"""bodies.py TREE_A TREE_B FILE:FUNCTION ... -- W44-CALLEE-NO-CORPUS-BODY:
for each Fluent Bit function the card declares, extract its definition (the
declarator through the matching closing brace) from FILE in both trees and
print the line range in each, the SHA-256 of each text and whether they are
byte-identical. TREE_A is the prepared 046accf6 checkout (read only); TREE_B
holds the files fetched at 66910c10 from the public upstream repository
(no checkout of that revision exists on this host). Prints JSON."""
import hashlib
import json
import re
import sys


def extract(path: str, name: str):
    text = open(path, encoding="utf-8", errors="replace").read()
    pattern = re.compile(
        r"^(?:[\w\*][\w \t\*]*\n)?[\w \t\*]*\b" + re.escape(name) + r"\s*\([^;{]*\)\s*\{", re.M)
    match = pattern.search(text)
    if not match:
        return None
    i = text.index("{", match.end() - 1)
    depth = 0
    j = i
    while True:
        if text[j] == "{":
            depth += 1
        elif text[j] == "}":
            depth -= 1
            if depth == 0:
                break
        j += 1
    body = text[match.start():j + 1]
    first = text.count("\n", 0, match.start()) + 1
    last = text.count("\n", 0, j) + 1
    return {"lines": f"{first}-{last}", "sha256": hashlib.sha256(body.encode()).hexdigest(),
            "text": body}


def main() -> int:
    a, b = sys.argv[1], sys.argv[2]
    out = {}
    for spec in sys.argv[3:]:
        file, name = spec.split(":")
        ea, eb = extract(f"{a}/{file}", name), extract(f"{b}/{file}", name)
        out[name] = {
            "file": file,
            "046accf6": ea and {k: ea[k] for k in ("lines", "sha256")},
            "66910c10": eb and {k: eb[k] for k in ("lines", "sha256")},
            "identical": bool(ea and eb and ea["text"] == eb["text"]),
        }
    json.dump(out, sys.stdout, indent=1)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
