#!/usr/bin/env python3
"""Card FQ-77: the measurement-only patches of the branch-pruning diff.

Usage: python3 branch_pruning_patch.py <census|noprune> <tree root>

Edits a *private copy* of the source tree in place (never the card's own
worktree): `census` adds a read-only census of the branch edges the value
route calls `Infeasible`; `noprune` adds the same census and also keeps every
such edge at a node that is not a loop header, in the work list and in both
leak-witness replays, carrying the state the refinement left (the arms that
answer `Infeasible` mutate nothing). A loop header's exit edge is already kept
(card SCALAR-ROUTE-EXIT-EDGE) and its body edge is deliberately still pruned
(`SCALAR-ROUTE-BACK-EDGE-UNDEFENDED` owns it), so the diff isolates the `if`
arm this card is about.

The census is schedule-neutral: each node's entries are replaced every time
the work list processes the node, so what is left after the fixed point is
what the node's settled incoming state decides (constraint 6). It writes one
JSON line per (function, node, edge) to `$QCORE_FQ77_BRANCH_CENSUS`, appended
once per analysed function, and reads nothing back.
"""
import pathlib
import sys

GATEWAY = "crates/qcore-c-gateway/src"

DECLARE_ANCHOR = (
    "    while let Some(node_id) = work.pop_front() {\n"
    "        steps += 1;\n"
)
DECLARE = (
    "    // FQ-77 measurement census (not landed).\n"
    "    let mut fq77_pruned: std::collections::BTreeMap<(usize, usize), (usize, &'static str, &'static str)> =\n"
    "        std::collections::BTreeMap::new();\n"
)
EDGES_ANCHOR = "        for (edge, &successor) in node.successors.iter().enumerate() {\n            let mut edge_output = output.clone();\n            // Card MK-EVENT-CELL-CROSS-FUNCTION (rule 38c)"
EDGES = "        fq77_pruned.retain(|(pruned_node, _), _| *pruned_node != node_id);\n"
ARM_ANCHOR = (
    "            refine_nonzero_flag_edge(&node.instruction, edge, &mut edge_output);\n"
    "            if let Some((source, refinement)) = refine_edge(\n"
)
ARM = "            let fq77_arm = fq77_arm_of(&node.instruction, &edge_output);\n"
PRUNE_ANCHOR = "                    PointerRefinement::Infeasible => continue,\n"
PRUNE_CENSUS = (
    "                    PointerRefinement::Infeasible => {\n"
    "                        let role = if node.loop_exit_edge.is_some() { \"body\" } else { \"branch\" };\n"
    "                        fq77_pruned.insert((node_id, edge), (node.line, fq77_arm, role));\n"
    "                        continue;\n"
    "                    }\n"
)
PRUNE_NOPRUNE = (
    "                    PointerRefinement::Infeasible => {\n"
    "                        let role = if node.loop_exit_edge.is_some() { \"body\" } else { \"branch\" };\n"
    "                        fq77_pruned.insert((node_id, edge), (node.line, fq77_arm, role));\n"
    "                        if node.loop_exit_edge.is_some() {\n"
    "                            continue;\n"
    "                        }\n"
    "                    }\n"
)
EMIT_ANCHOR = "    report_retained_loop_exit_edges(&cfg, &incoming, &context.site_kinds, &mut diagnostics);\n"
EMIT = r'''    if let Some(path) = std::env::var_os("QCORE_FQ77_BRANCH_CENSUS") {
        use std::io::Write as _;
        let mut lines = String::new();
        for ((pruned_node, edge), (line, arm, role)) in &fq77_pruned {
            lines.push_str(&format!(
                "{{\"function\":{:?},\"line\":{},\"node\":{},\"edge\":{},\"role\":{:?},\"arm\":{:?}}}\n",
                cfg.function, line, pruned_node, edge, role, arm
            ));
        }
        if !lines.is_empty()
            && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path)
        {
            let _ = file.write_all(lines.as_bytes());
        }
    }
'''
ARM_FN = r'''
// FQ-77 measurement census (not landed): which arm of `refine_pointer_null`
// the tested binding reaches, read before the refinement.
fn fq77_arm_of(instruction: &LegacyInstruction, state: &AbstractState) -> &'static str {
    let LegacyInstruction::BranchOnNull { source, .. } = instruction else {
        return "validity";
    };
    match state.pointers.get(source.as_str()) {
        None => "unbound_name",
        Some(pointer) if pointer.unknown || pointer.targets.len() > 1 => "unknown_or_multi",
        Some(pointer) if pointer.targets.is_empty() => "empty_targets",
        Some(pointer) => {
            let site = *pointer.targets.iter().next().expect("one target");
            if !pointer.may_be_null && !state.nullable_sites.contains(&site) {
                "known_non_null"
            } else {
                "nullable_single"
            }
        }
    }
}
'''
WITNESS_ANCHOR = (
    "                        if node.loop_exit_edge == Some(edge) {\n"
    "                            edge_output = output.clone();\n"
    "                        } else {\n"
    "                            return None;\n"
    "                        }\n"
)
WITNESS = (
    "                        if node.loop_exit_edge == Some(edge) {\n"
    "                            edge_output = output.clone();\n"
    "                        } else if node.loop_exit_edge.is_some() {\n"
    "                            return None;\n"
    "                        }\n"
)
JOINED_ANCHOR = "                        PointerRefinement::Infeasible => return None,\n"
JOINED = (
    "                        PointerRefinement::Infeasible if node.loop_exit_edge.is_some() => return None,\n"
    "                        PointerRefinement::Infeasible => {}\n"
)


def replace_once(text, anchor, new, name):
    count = text.count(anchor)
    if count != 1:
        raise SystemExit(f"{name}: anchor occurs {count} times")
    return text.replace(anchor, new)


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("census", "noprune"):
        print(__doc__, file=sys.stderr)
        return 2
    mode, root = sys.argv[1], pathlib.Path(sys.argv[2])
    if (root / ".git").exists():
        raise SystemExit("refusing a git checkout: patch a private copy")
    transfer = root / GATEWAY / "legacy_transfer.rs"
    text = transfer.read_text()
    text = replace_once(text, DECLARE_ANCHOR, DECLARE + DECLARE_ANCHOR, "declare")
    text = replace_once(text, EDGES_ANCHOR, EDGES + EDGES_ANCHOR, "edges")
    text = replace_once(text, ARM_ANCHOR, ARM + ARM_ANCHOR, "arm")
    text = replace_once(
        text, PRUNE_ANCHOR, PRUNE_NOPRUNE if mode == "noprune" else PRUNE_CENSUS, "prune"
    )
    text = replace_once(text, EMIT_ANCHOR, EMIT_ANCHOR + EMIT, "emit")
    transfer.write_text(text + ARM_FN)
    if mode == "noprune":
        witness = root / GATEWAY / "legacy_leak_witness.rs"
        witness.write_text(replace_once(witness.read_text(), WITNESS_ANCHOR, WITNESS, "witness"))
        joined = root / GATEWAY / "legacy_joined_leak_witness.rs"
        joined.write_text(replace_once(joined.read_text(), JOINED_ANCHOR, JOINED, "joined"))
    print(f"patched {mode} -> {root}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
