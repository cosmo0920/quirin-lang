#!/usr/bin/env python3
"""defs.py TREE NAMES_JSON -- W44-CALLEE-NO-CORPUS-BODY: where (if anywhere)
the prepared Fluent Bit tree TREE defines each callee named in NAMES_JSON (a
JSON list). A lexical scan of every .c/.h file (not .git): a definition is a
`NAME (...)` at the start of a declarator, whose parameter list is followed
by `{`. Each definition is classed:

* `header` -- in a .h file (a static inline or macro-free header body: the
  body is in the CALLING unit, so the callee is not a no-body callee);
* `included` -- in a .c file that another .c file `#include`s (Monkey's
  event backends): the body is in the including unit, as for `header`;
* `source` -- in a .c file (a body exists, but in a unit no route analyses);
and a callee with none is `none` (libc, system libraries, builtins, or a
parameter called through a pointer). Every callee also gets a `system`
entry when the host's C library headers (/usr/include, not its
subdirectories other than sys/ and bits/) declare it with `extern`: a libc
name, owned only by quirin-provider-libc, whatever the tree's emulations
(Windows glob, WAMR sockets) define. Prints JSON {name: [[class, path], ...]}.
A lexical scan can miss a macro-generated definition; such a callee reads as
`none` and is checked by hand before it is declared."""
import json
import os
import re
import sys


def main() -> int:
    tree = sys.argv[1]
    names = set(json.load(open(sys.argv[2])))
    alternation = "|".join(sorted(map(re.escape, names), key=len, reverse=True))
    pattern = re.compile(
        r"(?:^|[\s\*])(" + alternation + r")\s*\(([^;{}()]|\([^;{}()]*\))*\)\s*(?:__attribute__\s*\(\(.*?\)\)\s*)?\{",
        re.S,
    )
    found = {name: [] for name in sorted(names)}
    included = set()
    include = re.compile(r'^\s*#\s*include\s+"([^"]+\.c)"', re.M)
    for root, dirs, files in os.walk(tree):
        dirs[:] = sorted(d for d in dirs if d != ".git")
        for file in sorted(files):
            if not file.endswith((".c", ".h")):
                continue
            path = os.path.join(root, file)
            try:
                text = open(path, encoding="utf-8", errors="replace").read()
            except OSError:
                continue
            if file.endswith(".c"):
                included.update(os.path.relpath(os.path.normpath(os.path.join(root, i)), tree) for i in include.findall(text))
            for match in pattern.finditer(text):
                start = text.rfind("\n", 0, match.start(1)) + 1
                prefix = text[start:match.start(1)]
                # A call inside an expression (`if (f(x)) {`) is not a definition:
                # the declarator line must not hold control keywords or `=`/`(`.
                if re.search(r"\b(if|while|for|switch|return)\b|[=(,!&|]", prefix):
                    continue
                cls = "header" if file.endswith(".h") else "source"
                entry = [cls, os.path.relpath(path, tree)]
                if entry not in found[match.group(1)]:
                    found[match.group(1)].append(entry)
    system = re.compile(r"\bextern\b[^;{}]*?\b(" + alternation + r")\s*\(", re.S)
    for sub in ("", "sys", "bits", "x86_64-linux-gnu", "x86_64-linux-gnu/sys", "x86_64-linux-gnu/bits"):
        base = os.path.join("/usr/include", sub)
        if not os.path.isdir(base):
            continue
        for file in sorted(os.listdir(base)):
            path = os.path.join(base, file)
            if not file.endswith(".h") or not os.path.isfile(path):
                continue
            text = open(path, encoding="utf-8", errors="replace").read()
            for match in system.finditer(text):
                entry = ["system", path]
                if not any(e[0] == "system" for e in found[match.group(1)]):
                    found[match.group(1)].append(entry)
    for entries in found.values():
        for entry in entries:
            if entry[0] == "source" and entry[1] in included:
                entry[0] = "included"
    json.dump(found, sys.stdout, indent=1, sort_keys=True)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
