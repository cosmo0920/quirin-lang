#!/usr/bin/env python3
"""pair_census.py REPORT UNITS_DIR [LEAF_FAMILY...] : the refused leaves whose
Clang statement holds a binary operator over two pointer operands (`P - Q`,
`P == Q`, `P < Q`, `P != NULL`) whose value is an integer. For each: the
operator, the statement's position, and whether the statement holds a call or
a pointer-valued store as well (then the pair is not its only question)."""
import collections, json, multiprocessing, pathlib, re, sys
HERE = pathlib.Path(__file__).resolve()
ROOT = next(p for p in HERE.parents if (p / "docs/reports/archive/waves-40-47/w46-access-path-census").is_dir())
sys.path.insert(0, str(ROOT / "docs/reports/archive/waves-40-47/w46-access-path-census/scripts"))
import access_census as c
import subprocess
c.CLANG = "/usr/lib/llvm-21/bin/clang"
FAMS = {"IND": "indirect memory access is outside the resource projection",
        "COND": "unmodeled call, aggregate or indirect access in branch condition"}
OPS = {"-", "==", "!=", "<", ">", "<=", ">="}
def ptr(unit, n): return unit.kind_of(n.get("type", {}).get("desugaredQualType") or unit.qual(n) or "")[0] == "pointer"
def unit_scan(a):
    d, r = a
    text = (pathlib.Path(d) / r["file"]).read_bytes()
    p = subprocess.run([c.CLANG, "--driver-mode=gcc", *r["frontend_flags"], "-x", "c", r["dialect"], "-fsyntax-only", "-Xclang", "-ast-dump=json", "-"], input=text, capture_output=True)
    if p.returncode: return r["unit_seq"], {}
    tu = json.loads(p.stdout); unit = c.Unit(text); c.collect_tables(unit, tu); out = {}
    def feats(n, f, inner=False):
        k = n.get("kind")
        if k == "UnaryExprOrTypeTraitExpr": return
        if k == "CallExpr": f["call"] += 1
        if k in ("ConditionalOperator", "StmtExpr"): f["cond-or-stmtexpr"] += 1
        if k == "BinaryOperator" and n.get("opcode") in OPS:
            l, rr = c.children(n)
            if ptr(unit, l) and ptr(unit, rr):
                null = c.is_null_constant(l) or c.is_null_constant(rr)
                f["pair:" + ("null" if null else "diff" if n["opcode"] == "-" else "cmp")] += 1
        if k == "CStyleCastExpr" and n.get("castKind") == "PointerToIntegral": f["ptr2int"] += 1
        if k == "BinaryOperator" and n.get("opcode") == "=" and ptr(unit, n): f["pointer-assign"] += 1
        if k == "VarDecl" and ptr(unit, n) and c.children(n): f["pointer-init"] += 1
        for x in c.children(n): feats(x, f)
    def stmts(n, res):
        k = n.get("kind")
        if k == "CompoundStmt":
            for x in c.children(n): stmts(x, res)
        elif k in ("IfStmt", "WhileStmt", "DoStmt", "ForStmt", "SwitchStmt", "CaseStmt", "DefaultStmt", "LabelStmt"):
            for x in c.children(n):
                if x.get("kind"): stmts(x, res) if x["kind"].endswith("Stmt") else add(x, "cond", res)
        elif k: add(n, "return" if k == "ReturnStmt" else "statement", res)
    def add(n, pos, res):
        f = collections.Counter(); feats(n, f)
        a, b = unit.line(n), unit.end_line(n)
        if a is None: return
        res.append((a, b or a, pos, dict(f)))
    for d in c.children(tu):
        if d.get("kind") == "FunctionDecl":
            b = [x for x in c.children(d) if x.get("kind") == "CompoundStmt"]
            if b: res = []; stmts(b[0], res); out[d["name"]] = res
    return r["unit_seq"], out
def main():
    rep = json.load(open(sys.argv[1])); ud = sys.argv[2]
    recs = [json.loads(l) for l in open(f"{ud}/units.jsonl")]
    with multiprocessing.Pool(4) as pool: ex = dict(pool.map(unit_scan, [(ud, r) for r in recs], chunksize=1))
    tot = collections.Counter(); fn = collections.defaultdict(set); only = collections.defaultdict(set); rows = []
    for i, u in enumerate(rep["units"]):
        for f in u["functions"]:
            if f["status"] != "Unknown": continue
            ls = []
            for d in f["diagnostics"]:
                fam = next((k for k, t in FAMS.items() if t in d["description"]), None)
                hit = [s for s in ex.get(i, {}).get(f["function"], []) if s[0] <= d["line"] <= s[1]]
                hit = min(hit, key=lambda s: s[1] - s[0]) if hit else None
                feat = hit[3] if hit else {}
                pairs = [k for k in feat if k.startswith("pair:")]
                pure = bool(pairs) and not any(k in feat for k in ("call", "cond-or-stmtexpr", "pointer-assign", "pointer-init", "ptr2int"))
                ls.append((fam, pairs, pure))
                if fam and pairs:
                    key = f"{fam}/{hit[2]}/{'+'.join(sorted(pairs))}/{'pure' if pure else 'mixed'}"
                    tot[key] += 1; fn[key].add((u["file"], f["function"]))
                    rows.append((key, u["file"], f["function"], d.get("origin"), len(f["diagnostics"])))
            if ls and all(x[2] and x[0] for x in ls): only["all-leaves-pure"].add((u["file"], f["function"]))
    for k, n in tot.most_common(): print(f"| `{k}` | {n} | {len(fn[k])} |")
    print("all leaves pure:", sorted(only["all-leaves-pure"]))
    if len(sys.argv) > 3: json.dump(rows, open(sys.argv[3], "w"), indent=0)
if __name__ == "__main__": main()
