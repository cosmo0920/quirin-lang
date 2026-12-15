#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""UNINIT-ARG-CENSUS: classify the function-linker route's source-review rows.

Reads the console logs of one or more `quirin-audit current --function-linker`
runs (the `source review Unknown <Kind> <unit>::<function> (<site>: <message>)`
lines), dumps the Clang JSON AST of each affected function with the unit's own
compile command, and classifies:

* every `UninitializedCallArgument` row by the shape of the variable's last
  write before the use (A: `&x` to a callee whose return guards the use; B: `&x`
  to a callee whose return does not guard the use; C: plain assignments only,
  under a loop, switch arm or branch; D: anything else);
* every `FixedArrayWrite` row by the index expression's shape.

Measurement only: it changes nothing in the analyser.

  python3 census.py --checkout SRC --compile-database CDB \
      --contracts-root REPO --route NAME=console.log [...] --out census.json
"""
import argparse
import collections
import json
import os
import re
import shlex
import subprocess
import sys

ROW = re.compile(
    r"^\s*source review Unknown (\w+) (.+?)::(\S+) \((.+?):(\d+): (.*)\)\s*$"
)
UCA = re.compile(
    r"argument (\d+) of (.+?): initialization of automatic (\w+) is unproved"
)
FAW = re.compile(r"write to automatic array (\w+): (.*)")
EXIT_CALLS = {"abort", "exit", "_exit", "__assert_fail", "flb_abort", "longjmp"}


def parse_rows(routes):
    rows = {}
    for route, path in routes:
        with open(path, encoding="utf-8", errors="replace") as handle:
            for line in handle:
                m = ROW.match(line)
                if not m:
                    continue
                kind, unit, function, path_, lineno, message = m.groups()
                key = (kind, unit, function, path_, int(lineno), message)
                rows.setdefault(key, set()).add(route)
    return rows


# ---------------------------------------------------------------- AST helpers


def inner(node):
    return node.get("inner", []) if isinstance(node, dict) else []


def off(loc):
    if not loc:
        return None
    if "expansionLoc" in loc:
        loc = loc["expansionLoc"]
    return loc.get("offset")


def obegin(node):
    return off(node.get("range", {}).get("begin"))


# Ordering uses the AST's pre-order position, not file offsets: every node a
# macro expansion produces shares one expansion offset (librdkafka's buffer
# readers expand `&x` and the use of `x` on one line).
ORDER = {}


def begin(node):
    return ORDER.get(id(node), (None, None))[0]


def end(node):
    b, last = ORDER.get(id(node), (None, None))
    return None if last is None else last + 1


def oend(node):
    e = node.get("range", {}).get("end")
    if not e:
        return None
    if "expansionLoc" in e:
        e = e["expansionLoc"]
    if e.get("offset") is None:
        return None
    return e["offset"] + e.get("tokLen", 0)


def strip(node):
    while node.get("kind") in ("ImplicitCastExpr", "CStyleCastExpr", "ParenExpr"):
        kids = inner(node)
        if not kids:
            break
        node = kids[0]
    return node


def decl_ref_id(node):
    node = strip(node)
    if node.get("kind") == "DeclRefExpr":
        return node.get("referencedDecl", {}).get("id")
    return None


def callee_name(call):
    kids = inner(call)
    if not kids:
        return None
    c = strip(kids[0])
    if c.get("kind") == "DeclRefExpr":
        return c.get("referencedDecl", {}).get("name")
    return None


class Func:
    def __init__(self, decl, source):
        self.decl = decl
        self.source = source
        self.parent = {}
        self.nodes = []
        self._index(decl, None)

    def _index(self, node, parent):
        # Pre-order positions with each subtree's last position.
        stack = [(node, parent, False)]
        while stack:
            n, p, done = stack.pop()
            if done:
                ORDER[id(n)] = (ORDER[id(n)][0], len(self.nodes) - 1)
                continue
            self.parent[id(n)] = p
            ORDER[id(n)] = (len(self.nodes), None)
            self.nodes.append(n)
            stack.append((n, p, True))
            for k in reversed(inner(n)):
                stack.append((k, n, False))

    def ancestors(self, node):
        p = self.parent.get(id(node))
        while p is not None:
            yield p
            p = self.parent.get(id(p))

    def text(self, node):
        b, e = obegin(node), oend(node)
        if b is None or e is None or e < b:
            return "?"
        return " ".join(self.source[b:e].decode("utf-8", "replace").split())

    def line(self, offset):
        return self.source.count(b"\n", 0, offset) + 1


def contains(outer, node_offset):
    b, e = begin(outer), end(outer)
    return b is not None and e is not None and node_offset is not None and b <= node_offset < e


def exits(stmt):
    """Whether every path through `stmt` leaves the enclosing block (syntactic)."""
    k = stmt.get("kind")
    if k in ("ReturnStmt", "GotoStmt", "BreakStmt", "ContinueStmt"):
        return True
    if k == "CompoundStmt":
        kids = inner(stmt)
        return bool(kids) and any(exits(s) for s in kids)
    if k == "IfStmt":
        kids = inner(stmt)
        return len(kids) >= 3 and exits(kids[1]) and exits(kids[2])
    if k == "CallExpr":
        return callee_name(stmt) in EXIT_CALLS
    if k == "DoStmt":
        # `do { ...; goto err; } while (0)`: a statement macro that exits.
        return bool(inner(stmt)) and exits(inner(stmt)[0])
    if k in ("ExprWithCleanups",):
        return any(exits(s) for s in inner(stmt))
    return False


def relation_of(func, cond, status_test):
    """Render the comparison in `cond` that reads the status: the smallest
    BinaryOperator/UnaryOperator around `status_test` inside `cond`."""
    for anc in [status_test] + list(func.ancestors(status_test)):
        k = anc.get("kind")
        if k == "BinaryOperator" and anc.get("opcode") in ("==", "!=", "<", "<=", ">", ">="):
            return func.text(anc)
        if k == "UnaryOperator" and anc.get("opcode") == "!":
            return func.text(anc)
        if anc is cond:
            break
    return func.text(status_test) + " (truth)"


def assigns(stmt, vid):
    """Whether `stmt` (a branch) assigns `vid` at its top level."""
    if stmt is None:
        return False
    stmts = inner(stmt) if stmt.get("kind") == "CompoundStmt" else [stmt]
    return any(
        s.get("kind") == "BinaryOperator" and s.get("opcode") == "=" and decl_ref_id(inner(s)[0]) == vid
        for s in stmts
    )


def guard_for(func, write_call, use, status_var, vid=None):
    """Find a test of the writer's status that dominates the use. Returns
    (shape, relation text, guard line) or None."""
    use_off = begin(use)
    call_off = begin(write_call)
    checked = []
    # 1. The call itself (or its assignment) sits in a condition.
    for anc in func.ancestors(write_call):
        k = anc.get("kind")
        if k in ("IfStmt", "WhileStmt", "ForStmt", "ConditionalOperator") or (
            k == "BinaryOperator" and anc.get("opcode") in ("&&", "||")
        ):
            kids = inner(anc)
            if k == "ForStmt":
                cond = kids[2] if len(kids) > 2 else None
            elif k == "BinaryOperator":
                cond = kids[0]
            else:
                cond = kids[0] if kids else None
            if cond is None or not contains(cond, call_off):
                continue
            rel = relation_of(func, cond, write_call)
            gl = func.line(obegin(anc))
            if k == "BinaryOperator":
                if contains(kids[1], use_off):
                    return ("condition-short-circuit", rel, gl)
                continue
            if k == "IfStmt":
                if len(kids) > 1 and contains(kids[1], use_off):
                    return ("branch-then", rel, gl)
                if len(kids) > 2 and contains(kids[2], use_off):
                    return ("branch-else", rel, gl)
                if use_off > end(anc) and len(kids) > 1 and exits(kids[1]):
                    return ("early-exit", rel, gl)
                if use_off > end(anc) and len(kids) > 2 and exits(kids[2]):
                    return ("early-exit-else", rel, gl)
                if use_off > end(anc) and (assigns(kids[1], vid) or (len(kids) > 2 and assigns(kids[2], vid))):
                    return ("fallback-assign", rel, gl)
                if use_off > end(anc) and len(kids) > 1 and any(
                    m.get("kind") in ("GotoStmt", "ReturnStmt") for m in walk(kids[1])
                ):
                    # The failure branch exits only under a further test
                    # (librdkafka: `if (!rd_slice_read(..)) rd_kafka_buf_check_len(..)`).
                    return ("correlated-exit", rel, gl)
                checked.append((rel, gl))
                continue
            if k in ("WhileStmt", "ForStmt"):
                body = kids[-1]
                if contains(body, use_off):
                    return ("loop-condition", rel, gl)
                continue
            if k == "ConditionalOperator" and len(kids) == 3:
                if contains(kids[1], use_off) or contains(kids[2], use_off):
                    return ("conditional", rel, gl)
            continue
        if k in ("CompoundStmt",):
            break
    # 2. A named status variable tested between the call and the use.
    if status_var is None:
        if checked:
            return ("checked-no-dominating-exit",) + checked[0]
        return None
    # Later assignments to the status variable end the correlation.
    reassigned = sorted(
        begin(m) for m in func.nodes
        if m.get("kind") == "BinaryOperator" and m.get("opcode") == "="
        and decl_ref_id(inner(m)[0]) == status_var and begin(m) is not None
        and begin(m) > call_off and not contains(m, call_off)
    )
    horizon = reassigned[0] if reassigned else None
    for n in sorted(func.nodes, key=lambda m: begin(m) or 0):
        if n.get("kind") not in ("IfStmt", "WhileStmt", "ConditionalOperator"):
            continue
        kids = inner(n)
        if not kids:
            continue
        cond = kids[0]
        b = begin(cond)
        if b is None or b <= call_off or b >= use_off:
            continue
        if horizon is not None and b > horizon:
            continue
        refs = [m for m in walk(cond) if decl_ref_id(m) == status_var and m.get("kind") == "DeclRefExpr"]
        if not refs:
            continue
        rel = relation_of(func, cond, refs[0])
        gl = func.line(obegin(cond))
        if n.get("kind") == "IfStmt":
            if len(kids) > 1 and contains(kids[1], use_off):
                return ("status-then", rel, gl)
            if len(kids) > 2 and contains(kids[2], use_off):
                return ("status-else", rel, gl)
            if use_off >= end(n) and len(kids) > 1 and exits(kids[1]):
                return ("status-early-exit", rel, gl)
            if use_off >= end(n) and len(kids) > 2 and exits(kids[2]):
                return ("status-early-exit-else", rel, gl)
            if use_off >= end(n) and (assigns(kids[1], vid) or (len(kids) > 2 and assigns(kids[2], vid))):
                return ("status-fallback-assign", rel, gl)
        elif contains(kids[-1], use_off) or contains(n, use_off):
            return ("status-" + n["kind"], rel, gl)
    return None


def walk(node):
    stack = [node]
    while stack:
        n = stack.pop()
        yield n
        stack.extend(inner(n))


def status_var_of(func, call):
    """The variable that receives the call's result, if any."""
    node = call
    for anc in func.ancestors(call):
        k = anc.get("kind")
        if k in ("ImplicitCastExpr", "CStyleCastExpr", "ParenExpr"):
            node = anc
            continue
        if k == "BinaryOperator" and anc.get("opcode") == "=" and inner(anc)[1] is node:
            return decl_ref_id(inner(anc)[0])
        if k == "VarDecl":
            return anc.get("id")
        return None
    return None


def context_of(func, node, stop):
    """Control constructs between `stop` (the declaration's scope) and `node`."""
    out = []
    child = node
    for anc in func.ancestors(node):
        if anc is stop:
            break
        k = anc.get("kind")
        if k == "ForStmt" and child is inner(anc)[0]:
            out.append("for-init")
        elif (k == "ForStmt" and len(inner(anc)) > 2 and child is inner(anc)[2]) or (
            k == "WhileStmt" and child is inner(anc)[0]
        ):
            out.append("loop-condition")
        elif k in ("ForStmt", "WhileStmt", "DoStmt"):
            out.append("loop")
        elif k in ("CaseStmt", "DefaultStmt", "SwitchStmt"):
            if k != "SwitchStmt":
                out.append("switch-arm")
        elif k == "IfStmt":
            kids = inner(anc)
            if child is not kids[0]:
                out.append("if-branch")
            else:
                out.append("if-condition")
        elif k == "ConditionalOperator":
            out.append("conditional")
        elif k == "BinaryOperator" and anc.get("opcode") in ("&&", "||"):
            if child is inner(anc)[1]:
                out.append("short-circuit")
        elif k == "LabelStmt":
            out.append("label")
        child = anc
    return out


def escape_kind(func, addr):
    """How a non-call `&x` is used: the store kinds the must-init walk does not read."""
    node = addr
    for anc in func.ancestors(addr):
        k = anc.get("kind")
        if k in ("ImplicitCastExpr", "CStyleCastExpr", "ParenExpr"):
            node = anc
            continue
        if k == "UnaryOperator" and anc.get("opcode") == "*":
            return "escape:store-through-*&x"
        if k == "VarDecl":
            return "escape:pointer-alias-init"
        if k == "BinaryOperator" and anc.get("opcode") == "=":
            return "escape:pointer-alias-assign"
        if k == "CallExpr":
            return "escape:call-argument-indirect"
        return "escape:" + k
    return "escape:unknown"


def on_path(func, write, use):
    """False when the write and the use sit in different arms of one
    branch (then/else of an if or conditional)."""
    use_anc = {id(a): a for a in func.ancestors(use)}
    child = write
    for anc in func.ancestors(write):
        if id(anc) in use_anc:
            if anc.get("kind") in ("IfStmt", "ConditionalOperator"):
                kids = inner(anc)
                use_child = use
                for a in func.ancestors(use):
                    if a is anc:
                        break
                    use_child = a
                if child is not kids[0] and use_child is not kids[0] and child is not use_child:
                    return False
            return True
        child = anc
    return True


def classify_uca(func, row):
    m = UCA.match(row["message"])
    argno, callee, var = int(m.group(1)), m.group(2), m.group(3)
    row.update(use_callee=callee, argument=argno, variable=var)
    src = func.source
    # The use: a DeclRefExpr to `var` that is argument `argno` of a call on the row's line.
    uses = []
    for n in func.nodes:
        if n.get("kind") != "CallExpr":
            continue
        b = begin(n)
        if b is None:
            continue
        args = inner(n)[1:]
        if len(args) < argno:
            continue
        a = strip(args[argno - 1])
        if a.get("kind") == "DeclRefExpr" and a.get("referencedDecl", {}).get("name") == var:
            if func.line(obegin(a)) == row["line"]:
                uses.append(a)
    if not uses:
        row.update(cls="D", shape="use-not-located")
        return
    use = uses[0]
    vid = use["referencedDecl"]["id"]
    decl = next((n for n in func.nodes if n.get("id") == vid and n.get("kind") == "VarDecl"), None)
    if decl is None:
        row.update(cls="D", shape="declaration-not-located")
        return
    scope = func.parent.get(id(decl))
    while scope is not None and scope.get("kind") != "CompoundStmt":
        scope = func.parent.get(id(scope))
    row["declared_line"] = func.line(obegin(decl))
    use_off = begin(use)
    writes = []
    for n in func.nodes:
        k = n.get("kind")
        if k == "BinaryOperator" and n.get("opcode") == "=" and decl_ref_id(inner(n)[0]) == vid:
            writes.append(("assign", n, None, None))
        elif k == "UnaryOperator" and n.get("opcode") == "&" and decl_ref_id(inner(n)[0]) == vid:
            # Is it a direct call argument?
            node = n
            call = None
            index = None
            for anc in func.ancestors(n):
                if anc.get("kind") in ("ImplicitCastExpr", "CStyleCastExpr", "ParenExpr"):
                    node = anc
                    continue
                if anc.get("kind") == "CallExpr":
                    args = inner(anc)[1:]
                    for i, a in enumerate(args):
                        if a is node:
                            call, index = anc, i + 1
                break
            if call is not None:
                writes.append(("address-call", n, call, index))
            else:
                writes.append((escape_kind(func, n), n, None, None))
    before = [w for w in writes if begin(w[1]) is not None and begin(w[1]) < use_off
              and on_path(func, w[1], use)]
    after = [w for w in writes if begin(w[1]) is not None and begin(w[1]) > use_off]
    row["writes"] = [
        {"kind": w[0], "line": func.line(obegin(w[1])),
         "callee": callee_name(w[2]) if w[2] is not None else None, "argument": w[3]}
        for w in sorted(writes, key=lambda w: begin(w[1]))
    ]
    if not before:
        if after and any(ctx == "loop" for w in after for ctx in context_of(func, w[1], scope)):
            row.update(cls="C", shape="written-later-in-loop")
        else:
            row.update(cls="D", shape="no-write-before-use")
        return
    last = max(before, key=lambda w: begin(w[1]))
    calls_before = [w for w in before if w[0] == "address-call"]
    if calls_before:
        # The latest `&x` call write decides; later conditional assignments
        # (a fallback or refinement) are recorded, not used to reclassify.
        w = max(calls_before, key=lambda w: begin(w[1]))
        call = w[2]
        row["writer"] = callee_name(call) or "indirect call"
        row["writer_argument"] = w[3]
        row["writer_line"] = func.line(obegin(call))
        row["writer_context"] = context_of(func, call, scope)
        status = status_var_of(func, call)
        guard = guard_for(func, call, use, status, vid)
        if guard and guard[0] == "checked-no-dominating-exit":
            row.update(cls="B", shape=guard[0], guard=guard[1], guard_line=guard[2])
        elif guard:
            shape, rel, gl = guard
            row.update(cls="A", shape=shape, guard=rel, guard_line=gl)
        else:
            row.update(cls="B", shape="return-unchecked" if status is None else "return-not-guarding")
        later = [x for x in before if x[0] == "assign" and begin(x[1]) > begin(call)]
        if later:
            row["later_assignment_context"] = sorted({c for x in later for c in context_of(func, x[1], scope)})
        return
    escapes = [w for w in before if w[0].startswith("escape:")]
    if escapes:
        # A macro's store through `*&x` or a local alias is the write; later
        # conditional assignments are recorded only.
        e = max(escapes, key=lambda w: begin(w[1]))
        later = [x for x in before if x[0] == "assign" and begin(x[1]) > begin(e[1])]
        if later:
            row["later_assignment_context"] = sorted({c for x in later for c in context_of(func, x[1], scope)})
        row.update(cls="D", shape=e[0], escape_line=func.line(obegin(e[1])))
        return
    if last[0] == "assign":
        ctx = sorted({c for w in before if w[0] == "assign" for c in context_of(func, w[1], scope)})
        use_ctx = context_of(func, use, scope)
        row["assign_context"] = ctx
        row["use_context"] = sorted(set(use_ctx))
        if not ctx:
            row.update(cls="D", shape="straight-line-assignment")
        else:
            row.update(cls="C", shape="+".join(ctx))
        return
    row.update(cls="D", shape=last[0])


def classify_faw(func, row):
    m = FAW.match(row["message"])
    array, actual = m.group(1), m.group(2)
    row.update(array=array, actual=actual)
    code = re.search(r"(bounds-[a-z-]+)", actual)
    row["refusal"] = code.group(1) if code else actual
    target = None
    for n in func.nodes:
        if n.get("kind") != "ArraySubscriptExpr":
            continue
        b = begin(n)
        if b is None or func.line(obegin(n)) != row["line"]:
            continue
        base = strip(inner(n)[0])
        if base.get("kind") == "DeclRefExpr" and base.get("referencedDecl", {}).get("name") == array:
            target = n
            break
    if target is None:
        row.update(index_shape="access-not-located")
        return
    idx = strip(inner(target)[1])
    row["index_text"] = func.text(idx)
    k = idx.get("kind")
    if k == "DeclRefExpr":
        vid = idx["referencedDecl"]["id"]
        vkind = idx["referencedDecl"].get("kind")
        if vkind == "ParmVarDecl":
            row["index_shape"] = "parameter"
            return
        # How is the variable defined? Look at its loops and assignments.
        loops = []
        defs = []
        for n in func.nodes:
            kk = n.get("kind")
            if kk == "ForStmt":
                kids = inner(n)
                init = kids[0] if kids else {}
                cond = kids[2] if len(kids) > 2 else {}
                if any(decl_ref_id(x) == vid or x.get("id") == vid for x in walk(init)) and contains(n, begin(target)):
                    loops.append((n, cond))
            if kk == "BinaryOperator" and n.get("opcode") == "=" and decl_ref_id(inner(n)[0]) == vid:
                defs.append(strip(inner(n)[1]))
            if kk == "VarDecl" and n.get("id") == vid and inner(n):
                defs.append(strip(inner(n)[0]))
            if kk in ("CompoundAssignOperator",) and decl_ref_id(inner(n)[0]) == vid:
                defs.append(n)
            if kk == "UnaryOperator" and n.get("opcode") in ("++", "--") and decl_ref_id(inner(n)[0]) == vid:
                defs.append(n)
        if loops:
            n, cond = loops[-1]
            ctext = func.text(cond) if cond else ""
            consts = [x for x in walk(cond)] if cond else []
            bounded_by_literal = any(x.get("kind") == "IntegerLiteral" for x in consts)
            bounded_by_sizeof = any(x.get("kind") == "UnaryExprOrTypeTraitExpr" for x in consts)
            if not cond:
                row["index_shape"] = "loop-counter-unbounded"
            elif bounded_by_literal or bounded_by_sizeof:
                row["index_shape"] = "loop-counter-constant-bound"
            else:
                row["index_shape"] = "loop-counter-symbolic-bound"
            row["loop_condition"] = ctext
            return
        kinds = [d.get("kind") for d in defs]
        if any(k2 == "CallExpr" for k2 in kinds):
            row["index_shape"] = "assigned-from-call"
            row["index_calls"] = sorted({callee_name(d) or "indirect" for d in defs if d.get("kind") == "CallExpr"})
        elif any(k2 in ("CompoundAssignOperator", "UnaryOperator") for k2 in kinds):
            row["index_shape"] = "incremented-counter"
        elif defs:
            row["index_shape"] = "assigned-expression"
        else:
            row["index_shape"] = "no-definition-located"
        return
    if k == "BinaryOperator":
        row["index_shape"] = "arithmetic(" + idx.get("opcode", "?") + ")"
        return
    if k == "UnaryOperator" and idx.get("opcode") in ("++", "--"):
        row["index_shape"] = "post/pre-increment"
        return
    if k == "CallExpr":
        row["index_shape"] = "call-return"
        row["index_calls"] = [callee_name(idx) or "indirect"]
        return
    if k == "MemberExpr":
        row["index_shape"] = "member-field"
        return
    if k == "ArraySubscriptExpr":
        row["index_shape"] = "array-element"
        return
    row["index_shape"] = "other(" + str(k) + ")"


# ---------------------------------------------------------------- Clang driving


def compile_command(cdb, path):
    for entry in cdb:
        f = entry["file"]
        if not os.path.isabs(f):
            f = os.path.join(entry["directory"], f)
        if os.path.realpath(f) == os.path.realpath(path):
            args = entry.get("arguments") or shlex.split(entry["command"])
            return entry["directory"], args
    return None


def dump_function(clang, cdb, path, function):
    found = compile_command(cdb, path)
    if found is None:
        return None, "no compile command"
    directory, args = found
    out = [clang]
    skip = False
    for a in args[1:]:
        if skip:
            skip = False
            continue
        if a in ("-o", "-MF", "-MT", "-MQ"):
            skip = True
            continue
        if a in ("-c", "-MD", "-MMD") or a.startswith("-W") or a == path or os.path.realpath(os.path.join(directory, a)) == os.path.realpath(path):
            continue
        out.append(a)
    out += ["-fsyntax-only", "-Wno-everything", "-Xclang", "-ast-dump=json",
            "-Xclang", "-ast-dump-filter=" + function, path]
    proc = subprocess.run(out, cwd=directory, capture_output=True)
    text = proc.stdout.decode("utf-8", "replace")
    decoder = json.JSONDecoder()
    i = 0
    best = None
    while i < len(text):
        while i < len(text) and text[i] != "{":
            i += 1
        if i >= len(text):
            break
        try:
            obj, j = decoder.raw_decode(text, i)
        except json.JSONDecodeError:
            break
        i = j
        if obj.get("kind") == "FunctionDecl" and obj.get("name") == function and any(
            k.get("kind") == "CompoundStmt" for k in inner(obj)
        ):
            best = obj
    if best is None:
        return None, "function not found (exit %d)" % proc.returncode
    return best, None


# ---------------------------------------------------------------- contracts


def contract_index(root):
    index = {}
    pat = re.compile(r"extern fn (\w+)\s*\(")
    for base in ("providers", "contract"):
        for dirpath, _, files in os.walk(os.path.join(root, base)):
            if "/target" in dirpath or "/acceptance" in dirpath or "/tests" in dirpath:
                continue
            for name in files:
                if not name.endswith(".qv"):
                    continue
                full = os.path.join(dirpath, name)
                text = open(full, encoding="utf-8", errors="replace").read()
                matches = list(pat.finditer(text))
                for i, m in enumerate(matches):
                    stop = matches[i + 1].start() if i + 1 < len(matches) else len(text)
                    body = text[m.start():stop]
                    rel = os.path.relpath(full, root)
                    index.setdefault(m.group(1), []).append({
                        "module": rel,
                        "out": "resource_out(" in body.split("resource_on_return")[0],
                        "relational": "resource_on_return" in body,
                    })
    return index


# ---------------------------------------------------------------- summary


def summarize(all_rows, routes):
    """Counts over distinct sites: a unit audited under two labels (the
    core-throttle group and the current route's library) is one site."""
    C = collections.Counter
    merged = {}
    for r in all_rows:
        key = (r["kind"], r["source"], r["function"], r["line"], r["message"])
        if key in merged:
            merged[key]["routes"] = sorted(set(merged[key]["routes"]) | set(r["routes"]))
        else:
            merged[key] = dict(r)
    rows = list(merged.values())
    out = {"rows_per_route_kind": {}, "union_rows_per_kind": dict(C(r["kind"] for r in rows))}
    for route in routes:
        out["rows_per_route_kind"][route] = dict(C(r["kind"] for r in all_rows if route in r["routes"]))
        out["sites_per_route_kind"] = out.get("sites_per_route_kind", {})
        out["sites_per_route_kind"][route] = dict(C(r["kind"] for r in rows if route in r["routes"]))
    out["printed_rows"] = len(all_rows)
    out["distinct_sites"] = len(rows)
    for scope, pick in (("core-throttle-only", lambda r: r["routes"] == ["core-throttle"]),
                        ("current-only", lambda r: r["routes"] == ["current"]),
                        ("both", lambda r: len(r["routes"]) == 2)):
        out.setdefault("sites_by_route_overlap", {})[scope] = len([r for r in rows if pick(r)])
    out["uca_class_by_library"] = {
        "%s %s" % k: v for k, v in sorted(C(
            (r["source"].split("/")[1] if r["source"].startswith("lib/") else "fluent-bit", r.get("cls"))
            for r in rows if r["kind"] == "UninitializedCallArgument").items())}
    uca = [r for r in rows if r["kind"] == "UninitializedCallArgument"]
    out["uca_class"] = dict(C(r.get("cls") for r in uca))
    out["uca_class_shape"] = {"%s %s" % k: v for k, v in sorted(C((r.get("cls"), r.get("shape")) for r in uca).items())}
    out["uca_functions_per_class"] = {
        c: len({(r["unit"], r["function"]) for r in uca if r.get("cls") == c}) for c in "ABCD"}
    out["uca_functions"] = len({(r["unit"], r["function"]) for r in uca})
    writers = {}
    for r in uca:
        if r.get("cls") not in ("A", "B"):
            continue
        w = writers.setdefault(r["writer"], {"rows": 0, "A": 0, "B": 0, "functions": set(),
                                              "relations": C(), "contracts": r.get("writer_contracts", [])})
        w["rows"] += 1
        w[r["cls"]] += 1
        w["functions"].add((r["unit"], r["function"]))
        if r.get("cls") == "A":
            w["relations"][r.get("guard")] += 1
    table = []
    for name, w in writers.items():
        table.append({
            "writer": name, "rows": w["rows"], "A": w["A"], "B": w["B"],
            "functions": len(w["functions"]),
            "relations": [[k, v] for k, v in w["relations"].most_common()],
            "contracts": w["contracts"],
        })
    table.sort(key=lambda e: (-e["rows"], e["writer"]))
    out["writers"] = table
    faw = [r for r in rows if r["kind"] == "FixedArrayWrite"]
    out["faw_refusal_shape"] = {"%s %s" % k: v for k, v in sorted(C((r.get("refusal"), r.get("index_shape")) for r in faw).items())}
    return out


# ---------------------------------------------------------------- main


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--checkout", required=True)
    ap.add_argument("--compile-database", action="append", required=True)
    ap.add_argument("--contracts-root", required=True)
    ap.add_argument("--clang", default="/usr/lib/llvm-21/bin/clang")
    ap.add_argument("--route", action="append", required=True, help="NAME=console.log")
    ap.add_argument("--out", required=True, help="full rows (private)")
    ap.add_argument("--compact-out", help="committed per-site table")
    ns = ap.parse_args()
    routes = [tuple(r.split("=", 1)) for r in ns.route]
    rows = parse_rows(routes)
    cdb = [e for path in ns.compile_database for e in json.load(open(path))]
    contracts = contract_index(ns.contracts_root)
    cache = {}
    out_rows = []
    for (kind, unit, function, path, line, message), seen in sorted(rows.items()):
        row = {"kind": kind, "unit": unit, "function": function, "path": path,
               "line": line, "message": message, "routes": sorted(seen)}
        out_rows.append(row)
        # Sites are `<unit label>/<checkout-relative path>`.
        # A unit compiled twice carries a `#N` suffix on its label path.
        relative = re.sub(r"#\d+$", "", path.split("/", 1)[1] if "/" in path else path)
        full = os.path.join(ns.checkout, relative)
        row["source"] = os.path.relpath(full, ns.checkout)
        if kind not in ("UninitializedCallArgument", "FixedArrayWrite"):
            continue
        key = (full, function)
        if key not in cache:
            decl, err = dump_function(ns.clang, cdb, full, function)
            cache[key] = (Func(decl, open(full, "rb").read()) if decl else None, err)
        func, err = cache[key]
        if func is None:
            row.update(cls="D", shape="ast-unavailable: " + err) if kind == "UninitializedCallArgument" else row.update(index_shape="ast-unavailable: " + err)
            continue
        try:
            if kind == "UninitializedCallArgument":
                classify_uca(func, row)
            else:
                classify_faw(func, row)
        except Exception as exc:  # recorded, never hidden
            row.update(cls="D", shape="classifier-error: %r" % exc)
    for row in out_rows:
        w = row.get("writer")
        if w:
            row["writer_contracts"] = contracts.get(w, [])
    json.dump({"schema": "uninit-arg-census/1", "routes": dict(routes),
               "summary": summarize(out_rows, [r for r, _ in routes]), "rows": out_rows},
              open(ns.out, "w"), indent=1, sort_keys=True)
    if ns.compact_out:
        # The committed form: the summary plus one array per distinct site.
        fields = ["kind", "source", "line", "function", "variable", "use_callee", "argument",
                  "cls", "shape", "writer", "writer_argument", "writer_line", "guard", "guard_line",
                  "array", "refusal", "index_shape", "index_text", "routes"]
        sites = {}
        for r in out_rows:
            key = (r["kind"], r["source"], r["function"], r["line"], r["message"])
            if key in sites:
                sites[key]["routes"] = sorted(set(sites[key]["routes"]) | set(r["routes"]))
            else:
                sites[key] = dict(r)
        table = [[r.get(f) for f in fields] for r in sorted(
            sites.values(), key=lambda r: (r["kind"], r["source"], r["line"], r.get("variable") or ""))]
        with open(ns.compact_out, "w") as handle:
            handle.write('{"schema": "uninit-arg-census/1",\n "routes": %s,\n "summary": %s,\n "fields": %s,\n "sites": [\n'
                         % (json.dumps({k: os.path.basename(os.path.dirname(v)) for k, v in routes}),
                            json.dumps(summarize(out_rows, [r for r, _ in routes]), sort_keys=True),
                            json.dumps(fields)))
            handle.write(",\n".join("  " + json.dumps(t, separators=(",", ":")) for t in table))
            handle.write("\n ]}\n")
    print("rows", len(out_rows), file=sys.stderr)


if __name__ == "__main__":
    main()
