#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Mutate each check of the termination-measure rule and require a control of
compiler/tests/scalar_call_recursion.rs to fail. Run from the repository root
on a clean tree: `python3 <this> <log directory>`. Writes one log per mutation;
exits nonzero when a mutation survives, does not build, or a baseline is red."""
import pathlib
import subprocess
import sys

M = pathlib.Path("crates/qcore-core/src/scalar_call_measure.rs")
C = pathlib.Path("crates/qcore-core/src/scalar_calls.rs")
MUTATIONS = [
    ("step-sign-unchecked", M, "if step < 1 || high < low", "if high < low"),
    ("empty-interval-admitted", M, "step < 1 || high < low ||", "step < 1 ||"),
    ("decrement-may-leave-type", M, " || low - step < min {", " {"),
    ("frames-off-by-one", M, "(high - low) / step + 2", "(high - low) / step + 1"),
    ("add-guard-reads-low", M, "high.min(max - c)),", "high),"),
    ("sub-guard-no-floor", M, "(low.max(min + c),", "(low,"),
    ("divisor-floors-signed", M, "if low == 0 { 1 } else { low }", "1"),
    ("non-positive-step-is-a-decrement", M, ".filter(|k| *k >= 1)", ""),
    ("any-local-is-the-measure", M, "(n.kind == TKind::Local(slot))", "matches!(n.kind, TKind::Local(_))"),
    ("one-lowered-call-suffices", M, "!calls.iter().all(|args|", "!calls.iter().any(|args|"),
    ("greatest-step", M, "sites.iter().map(|s| s.step).min()", "sites.iter().map(|s| s.step).max()"),
    ("greatest-low", M, "sites.iter().map(|s| s.low).min()", "sites.iter().map(|s| s.low).max()"),
    ("least-high", M, "sites.iter().map(|s| s.high).max()", "sites.iter().map(|s| s.high).min()"),
    ("site-check-skipped", M, "        return 0;\n    }\n    let step", "        return 1;\n    }\n    let step"),
    ("err-arm-narrowed", M, "Pattern::Err(_) => interval,", "Pattern::Err(_) => self.completed(&m.call, interval),"),
    ("guard-narrows-its-own-statement", M,
     "            self.expr(e, interval);\n            // Only", "            // Only"),
    ("guard-on-any-value", M, "if arg.kind == TKind::Local(self.slot) =>", "if arg.kind != TKind::Local(usize::MAX) =>"),
    ("subtrahend-is-a-guard", M, "Op::Sub if is_parameter(a) => b.constant.map(Guard::Sub),",
     "Op::Sub if is_parameter(a) => b.constant.map(Guard::Sub),\n        Op::Sub if is_parameter(b) => a.constant.map(|_| Guard::Divisor),"),
    ("quotient-is-a-guard", M, "Op::Div | Op::Rem if is_parameter(b) => a.constant.map(|_| Guard::Divisor),",
     "Op::Div | Op::Rem => Some(Guard::Divisor),"),
    ("mutual-cycle-not-named", M, "if self.mutual.contains(&id) {", "if false {"),
    ("own-depth-uncapped", M, ".filter(|own| *own <= MAX_DEPTH)", ""),
    ("total-depth-uncapped", M, "if depth > MAX_DEPTH {", "if false {"),
    ("callee-frames-ignored", M, "let depth = own + below;", "let depth = own.max(below);"),
    ("measure-rescues-a-run", C, "RecursionDecision::RefuseLibrary | RecursionDecision::RefuseUnreached if measured",
     "RecursionDecision::RefuseLibrary | RecursionDecision::RefuseUnreached | RecursionDecision::RefuseRun if measured"),
    ("measure-of-nothing", C, "            depths.of(id)?;", "            let _ = depths.of(id);"),
    ("unreached-not-followed", C, "if targets.contains(&next) {", "if false {"),
    ("every-unreached-function-measured", C, "if targets.contains(&next) {", "if true {"),
    ("invoked-functions-measured", C, "!invoked.contains(id) && self.reaches_any", "self.reaches_any"),
]
COMMAND = ["cargo", "test", "-p", "qcore-compiler", "--test", "scalar_call_recursion"]


def run(log):
    done = subprocess.run(COMMAND, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    log.write_text(done.stdout)
    return done.returncode, done.stdout


def main():
    logs = pathlib.Path(sys.argv[1])
    logs.mkdir(parents=True, exist_ok=False)
    bad = []
    if run(logs / "baseline-before.log")[0] != 0:
        sys.exit("the baseline is red")
    for name, path, old, new in MUTATIONS:
        original = path.read_bytes()
        text = original.decode()
        if text.count(old) != 1:
            sys.exit(f"{name}: {text.count(old)} matches")
        try:
            path.write_bytes(text.replace(old, new).encode())
            code, out = run(logs / f"{name}.log")
        finally:
            path.write_bytes(original)
        assert path.read_bytes() == original
        failed = [l.split()[1] for l in out.splitlines() if l.startswith("test ") and l.endswith("FAILED")]
        if "SIGABRT" in out or "SIGSEGV" in out:
            failed.append("(the test process died)")
        caught = code != 0 and bool(failed)
        if not caught:
            bad.append(name)
        print(f"{'caught' if caught else 'NOT CAUGHT'}  {name}: {', '.join(failed) or f'exit {code}, no test failed'}", flush=True)
    if run(logs / "baseline-after.log")[0] != 0:
        sys.exit("the baseline after the last mutation is red")
    print(f"{len(MUTATIONS) - len(bad)} of {len(MUTATIONS)} caught; both baselines green")
    sys.exit(bool(bad))


main()
