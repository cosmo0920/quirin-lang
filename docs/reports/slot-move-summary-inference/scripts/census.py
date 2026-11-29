#!/usr/bin/env python3
"""census.py TREE FILE... -- SLOT-MOVE-SUMMARY-INFERENCE: a lexical reading of
rule 12x's amended pass-through test over the named C files of TREE. Per file
(summaries are per unit), the slot movers start as the three declared ones
(slot 0 of cfl_sds_cat_safe, cfl_sds_printf, sds_cat_safe); a function
definition whose formal is mentioned at least once
(with --base: no helper joins, the base reading) and only as whole actuals
at a slot-moving position joins them at that formal; iterated to a fixpoint.
Prints each passed-through function with its formal, and each function with a
formal handed to a mover but also mentioned otherwise (with the first other
mention). Lexical only: no preprocessing, no W4 validation, no recursion test."""
import re
import sys
import pathlib

TOK = re.compile(r'"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|/\*.*?\*/|//[^\n]*|->|[A-Za-z_]\w*|\d\w*|\S', re.S)
DECLARED = {"cfl_sds_cat_safe": {0: True}, "cfl_sds_printf": {0: True}, "sds_cat_safe": {0: True}}


def tokens(text):
    text = re.sub(r'^\s*#.*?(?<!\\)$', ' ', text, flags=re.M | re.S)
    return [t for t in TOK.findall(text) if not t.startswith(('/*', '//'))]


def definitions(toks):
    """(name, formals, body tokens) of each top-level definition."""
    depth, i, out = 0, 0, []
    while i < len(toks):
        t = toks[i]
        if t == '{':
            depth += 1
        elif t == '}':
            depth -= 1
        elif depth == 0 and t == '(' and i > 0 and re.match(r'[A-Za-z_]\w*$', toks[i - 1]):
            name, j, d = toks[i - 1], i, 0
            while j < len(toks):
                d += toks[j] == '('
                d -= toks[j] == ')'
                if d == 0:
                    break
                j += 1
            if j + 1 < len(toks) and toks[j + 1] == '{' and name not in ('if', 'while', 'for', 'switch'):
                params, cur, d = [], [], 0
                for p in toks[i + 1:j]:
                    if p == ',' and d == 0:
                        params.append(cur); cur = []
                        continue
                    d += p in '(['
                    d -= p in ')]'
                    cur.append(p)
                params.append(cur)
                formals = [next((x for x in reversed(p) if re.match(r'[A-Za-z_]\w*$', x)), None) for p in params]
                k, d = j + 1, 0
                while k < len(toks):
                    d += toks[k] == '{'
                    d -= toks[k] == '}'
                    if d == 0:
                        break
                    k += 1
                out.append((name, formals, toks[j + 2:k]))
                i = k
        i += 1
    return out


def whole_actual(body, at):
    if at == 0 or at + 1 >= len(body) or body[at - 1] not in ('(', ',') or body[at + 1] not in (',', ')'):
        return None
    index, d, j = 0, 0, at - 1
    while j >= 0:
        t = body[j]
        if t in (')', ']'):
            d += 1
        elif t in ('(', '['):
            if d == 0:
                break
            d -= 1
        elif t == ',' and d == 0:
            index += 1
        j -= 1
    if j <= 0 or body[j] != '(' or not re.match(r'[A-Za-z_]\w*$', body[j - 1]):
        return None
    return body[j - 1], index


def unit(path, infer=True):
    defs = definitions(tokens(path.read_text(errors='replace')))
    movers = {k: dict(v) for k, v in DECLARED.items()}
    changed = infer
    while changed:
        changed = False
        for name, formals, body in defs:
            for slot, formal in enumerate(formals):
                if not formal or formal == 'void' or slot in movers.get(name, {}):
                    continue
                kinds = []
                for at, t in enumerate(body):
                    if t != formal or (at and body[at - 1] in ('.', '->')):
                        continue
                    w = whole_actual(body, at)
                    kinds.append(w is not None and w[1] in movers.get(w[0], {}))
                if kinds and all(kinds):
                    movers.setdefault(name, {})[slot] = True
                    changed = True
    rows = []
    for name, formals, body in defs:
        for slot, formal in enumerate(formals):
            if not formal:
                continue
            forwards, other = 0, None
            for at, t in enumerate(body):
                if t != formal or (at and body[at - 1] in ('.', '->')):
                    continue
                w = whole_actual(body, at)
                if w is not None and w[1] in movers.get(w[0], {}):
                    forwards += 1
                elif other is None:
                    other = ' '.join(body[max(0, at - 3):at + 4])
            if forwards:
                rows.append((name, formal, forwards, other))
    return rows


def main():
    args = sys.argv[1:]
    infer = True
    if args and args[0] == '--base':
        infer, args = False, args[1:]
    tree = pathlib.Path(args[0])
    for rel in args[1:]:
        for name, formal, forwards, other in unit(tree / rel, infer):
            verdict = 'passed-through' if other is None else 'mixed: ' + other
            print(f'{rel}\t{name}\t{formal}\t{forwards}\t{verdict}')


if __name__ == '__main__':
    main()
