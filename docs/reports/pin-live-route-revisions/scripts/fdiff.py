#!/usr/bin/env python3
"""fdiff.py <rev> <function> <file>...: diff a function's sites (prototypes and
definition) between the reviewed 1a9b0d532 tree and the tree at <rev>, with
line numbers at <rev>. Read only."""
import difflib, re, sys

L = "/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs"
TREES = {
    "1a9b0d53": "/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source",
    "66910c10": L + "/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source",
    "046accf6": L + "/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source",
    "6d12f29c": L + "/private/w47-tail/attempt-1/prep/fluent-bit-clang-source",
}


def sites(tree, path, fn):
    try:
        lines = open(f"{tree}/{path}", encoding="utf-8", errors="replace").read().split("\n")
    except FileNotFoundError:
        return [("<missing file>", 0, [])]
    out = []
    pat = re.compile(r"(^|[\s\*])" + re.escape(fn) + r"\s*\(")
    i = 0
    while i < len(lines):
        ln = lines[i]
        if pat.search(ln) and not ln.startswith((" ", "\t")) and not ln.lstrip().startswith(("//", "*", "#")) \
                and not re.match(r"^\s*(return|if|while)\b", ln):
            # start: walk back over return-type line(s)
            s = i
            while s > 0 and lines[s - 1].strip() and not lines[s - 1].rstrip().endswith((";", "}", "*/")) \
                    and not lines[s - 1].startswith("#") and not lines[s - 1].strip().startswith(("//", "*")):
                s -= 1
            # find ; or { ending declaration
            j = i
            depth_p = 0
            while j < len(lines):
                t = lines[j]
                depth_p += t.count("(") - t.count(")")
                if depth_p <= 0 and (";" in t or "{" in t):
                    break
                if depth_p <= 0 and j + 1 < len(lines) and lines[j + 1].strip().startswith("{"):
                    j += 1
                    break
                j += 1
            if j < len(lines) and "{" in lines[j]:
                depth = 0
                k = j
                while k < len(lines):
                    depth += lines[k].count("{") - lines[k].count("}")
                    if depth <= 0 and k >= j and "}" in lines[k]:
                        break
                    k += 1
                out.append(("definition", s + 1, lines[s:k + 1]))
                i = k + 1
                continue
            else:
                out.append(("declaration", s + 1, lines[s:j + 1]))
                i = j + 1
                continue
        i += 1
    return out


def main():
    rev, fn, files = sys.argv[1], sys.argv[2], sys.argv[3:]
    for path in files:
        a = sites(TREES[__import__("os").environ.get("BASE","1a9b0d53")], path, fn)
        b = sites(TREES[rev], path, fn)
        print(f"=== {fn} {path}: 1a9b0d53 sites {[(k, l) for k, l, _ in a]}; {rev} sites {[(k, l) for k, l, _ in b]}")
        ta = [f"{x}" for k, l, t in a for x in [f"--- {k}@{l}"] + t]
        tb = [f"{x}" for k, l, t in b for x in [f"--- {k}@{l}"] + t]
        d = list(difflib.unified_diff(ta, tb, "1a9b0d53", rev, lineterm="", n=int(__import__("os").environ.get("N","4"))))
        print("\n".join(d) if d else "(no textual difference in extracted sites)")


main()
