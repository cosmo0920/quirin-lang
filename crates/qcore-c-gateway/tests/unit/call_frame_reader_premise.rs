// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Card **FQ-42** (follow-up `CALL-FRAMES-FRAME-READER-PREMISE`): the frame
//! reader's exclusions, driven from the call-frame rule's side.
//!
//! The call arm of `Facts::step` keeps a `site -> name` relation across a
//! contracted call only for a name in `cfg.conditional_names`, which is
//! `unique_local_names ∩ frame_protected_locals − formals`. That set is built
//! by code the call-frame card read and did not write, so its mutation suite
//! never touched it. This suite is that missing half.
//!
//! Every control below has the same shape: a conditional acquisition the
//! joined-provenance pre-pass can name, then a **contracted call**
//! (`q_observe(…)`, a borrowed parameter and no result) that the relation must
//! survive, then the release the relation would settle. In each control one
//! exclusion is what stops the name entering the frame, and the call (or the
//! name's other designation) is what makes keeping it unsound:
//!
//! | control | exclusion | why keeping the name across the call is unsound |
//! |---|---|---|
//! | `STATIC_LOCAL` | static duration | the callee may re-enter `subject`, which rebinds the one shared slot |
//! | `FILE_SCOPE` | file scope | the callee reaches the object through its linkage |
//! | `BLOCK_SCOPE_EXTERN` | static duration (block-scope `extern`, added by this card) | the same, with the unit's only declaration at block scope |
//! | `ADDRESS_TAKEN` | address-taken | the callee is handed `&p` and may store through it |
//! | `SHADOWED` | shadowed | the released `p` is not the acquiring `p`, so the acquisition leaks |
//! | `SHADOWED_FORMAL` | formal | the same, with the outer `p` a formal the body's reader never counts |
//!
//! Each control asserts that the site is **not** settled `Released` and that
//! no relation naming `p` survives the call. Removing the exclusion that
//! guards it settles the site — the leak obligation of an acquisition that may
//! still be live is discharged — except for static duration, where the call
//! arm keeps the unsound relation but CTWIN-PUBLISH's refusal of the store
//! into a static object independently blocks the settlement. `docs/reports/fq-42-call-frames-frame-reader-premise/
//! scripts/mutations.py` applies each removal to a temporary copy of the tree
//! and records that exactly the named control goes red. The positive twin
//! (`AUTOMATIC_LOCAL`) is the same shape with every premise holding; it settles
//! the site *through the call*, so the controls are not vacuous: what refuses
//! them is the exclusion, not the call.

use super::*;

const Q_BASE: &str = include_str!("../fixtures/contracts/q_base.qv");
const Q_NULLABLE: &str = include_str!("../fixtures/contracts/q_nullable.qv");
const Q_RICH_MODES: &str = include_str!("../fixtures/contracts/q_rich_modes.qv");

fn contracts() -> ResourceContracts {
    let sources = [
        ("q_base.qcore", Q_BASE),
        ("q_nullable.qcore", Q_NULLABLE),
        ("q_rich_modes.qcore", Q_RICH_MODES),
    ]
    .into_iter()
    .map(|(name, text)| (name.to_owned(), text.to_owned()))
    .collect();
    crate::contract_loader::load_resource_contract_sources(&sources).unwrap()
}

/// The positive twin: `p` is an automatic local, declared once, never
/// address-taken, not a formal. Every premise of the frame holds.
const AUTOMATIC_LOCAL: &str = "extern void *external; extern void *other; \
     void subject(void) { void *p = external; \
     if (!p) { p = q_maybe_alloc(); if (!p) return; } \
     q_observe(other); q_free(p); }";

/// Static duration: one slot shared by every activation of `subject`.
const STATIC_LOCAL: &str = "extern void *external; extern void *other; \
     void subject(void) { static void *p; p = external; \
     if (!p) { p = q_maybe_alloc(); if (!p) return; } \
     q_observe(other); q_free(p); }";

/// File scope: the body names the global `p` and later declares an automatic
/// `p` of its own in an inner block, once. The body's declaration readers see
/// one `p`, so only the file-scope exclusion keeps the global out of the frame.
const FILE_SCOPE: &str = "extern void *external; extern void *other; void *p; \
     void subject(void) { p = external; \
     if (!p) { p = q_maybe_alloc(); if (!p) return; } \
     q_observe(other); q_free(p); \
     if (other) { void *p = external; q_observe(p); } }";

/// Block-scope `extern` (card FQ-42's gap): the object has linkage and the unit
/// declares it nowhere else, so before this card neither the static-duration
/// set nor the file-scope set named it, `p` entered the frame, and the site
/// was settled across a call that may write `p` through its linkage.
const BLOCK_SCOPE_EXTERN: &str = "extern void *external; extern void *other; \
     void subject(void) { extern void *p; p = external; \
     if (!p) { p = q_maybe_alloc(); if (!p) return; } \
     q_observe(other); q_free(p); }";

/// Address-taken: the call is handed `&p`'s value and may store through it.
const ADDRESS_TAKEN: &str = "extern void *external; \
     void subject(void) { void *p = external; void **slot = &p; \
     if (!p) { p = q_maybe_alloc(); if (!p) return; } \
     q_observe(slot); q_free(p); }";

/// Shadowed: the inner `p` acquires, the outer `p` is released.
const SHADOWED: &str = "extern void *external; extern void *other; \
     void subject(void) { void *p = external; \
     if (!p) { void *p = q_maybe_alloc(); if (!p) return; } \
     q_observe(other); q_free(p); }";

/// A formal shadowed by a block-scope local: the body declares `p` once, so
/// `unique_local_names` (which reads the body only) keeps it, and only the
/// formal subtraction removes it. The formal is first overwritten with an
/// unknown pointer, as `SHADOWED`'s outer local is, and the inner declaration
/// carries no initializer, so rule 86's shadow guard refuses the declaration
/// alone and the acquisition after it is still imported.
const SHADOWED_FORMAL: &str = "extern void *external; extern void *other; \
     void subject(void *p) { p = external; \
     if (!p) { void *p; p = q_maybe_alloc(); if (!p) return; } \
     q_observe(other); q_free(p); }";

fn summarise(source: &str) -> LegacyFunctionSummary {
    analyze_legacy_c(source, "subject", &contracts()).unwrap()
}

fn settles(summary: &LegacyFunctionSummary) -> bool {
    summary
        .exits
        .iter()
        .flat_map(|exit| &exit.sites)
        .any(|site| site.disposition == SiteDisposition::Released)
}

/// The contracted call the relation has to cross, located in the CFG so a
/// control cannot pass because the importer refused the call instead.
fn has_contracted_call(summary: &LegacyFunctionSummary) -> bool {
    summary.cfg.nodes.iter().any(|node| {
        matches!(
            &node.instruction,
            LegacyInstruction::ContractCall { function, .. } if function == "q_observe"
        )
    })
}

/// The call-frame decision itself: whether the derived relation still claims,
/// on an edge leaving the contracted call, that `p` names an acquisition site.
/// This is what the call arm of `Facts::step` decides, read through `derive`,
/// the route the analyzer takes.
fn p_named_after_the_call(summary: &LegacyFunctionSummary) -> bool {
    let facts = derive(&summary.cfg);
    summary
        .cfg
        .nodes
        .iter()
        .filter(|node| {
            matches!(
                &node.instruction,
                LegacyInstruction::ContractCall { function, .. } if function == "q_observe"
            )
        })
        .flat_map(|node| &node.successors)
        .any(|next| facts[*next].values().any(|names| names.contains("p")))
}

/// One refusing control: the call is a real contracted call, the site is not
/// settled, the relation does not survive the call, and the name is outside
/// the frame.
fn assert_refused(source: &str, control: &str) {
    let summary = summarise(source);
    assert!(
        has_contracted_call(&summary),
        "{control}: the call the relation must cross was not imported as a contracted call"
    );
    // The verdict-bearing decision first, so a mutation that breaks it is
    // reported as the unsound settlement it is rather than as set membership.
    assert!(
        !settles(&summary),
        "{control}: UNSOUND SETTLEMENT: the site was settled across the call: {:?}",
        summary.exits
    );
    assert_ne!(summary.status, AnalysisStatus::Safe, "{control}");
    // Then the call-frame decision, which is unsound on its own even where a
    // later premise of the release happens to block the settlement.
    assert!(
        !p_named_after_the_call(&summary),
        "{control}: UNSOUND CALL FRAME: `p` still names a site after the call"
    );
    assert!(
        !summary.cfg.conditional_names.contains("p"),
        "{control}: `p` entered the call frame: {:?}",
        summary.cfg.conditional_names
    );
}

#[test]
fn an_automatic_local_is_carried_across_the_call_and_settles() {
    // Non-vacuity: the shape every control shares does settle when the
    // frame's premises hold, and it settles *through* the contracted call.
    let summary = summarise(AUTOMATIC_LOCAL);
    assert!(has_contracted_call(&summary));
    assert!(
        summary.cfg.conditional_names.contains("p"),
        "{:?}",
        summary.cfg.conditional_names
    );
    assert!(p_named_after_the_call(&summary));
    assert!(settles(&summary), "{:?}", summary.exits);
    // The lookup's identity refusal is retained (constraint 10b): this rule
    // settles a disposition, it never resolves an identity.
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn a_static_local_is_not_carried_across_a_call() {
    assert_refused(STATIC_LOCAL, "static duration");
}

#[test]
fn a_file_scope_object_is_not_carried_across_a_call() {
    assert_refused(FILE_SCOPE, "file scope");
}

#[test]
fn an_address_taken_local_is_not_carried_across_a_call() {
    assert_refused(ADDRESS_TAKEN, "address-taken");
}

#[test]
fn a_shadowed_local_is_not_carried_across_a_call() {
    assert_refused(SHADOWED, "shadowed");
}

#[test]
fn a_formal_shadowed_in_the_body_is_not_carried_across_a_call() {
    assert_refused(SHADOWED_FORMAL, "formal");
}

#[test]
fn a_block_scope_extern_object_is_not_carried_across_a_call() {
    // The gap this suite found: before card FQ-42 this control settled.
    assert_refused(BLOCK_SCOPE_EXTERN, "block-scope extern");
}

#[test]
fn a_block_scope_extern_is_outside_the_frame_reader_itself() {
    // The same decision one level down, where the rule-10a sparing frame and
    // rule 12e's tie names read it too: `p` is declared, plain, not a formal,
    // never address-taken and not a file-scope object of this unit, and is
    // still not protected, because a block-scope `extern` gives it linkage.
    // `q`, declared beside it without the storage class, stays protected, so
    // the exclusion is the specifier and not the run.
    let unit = "void subject ( void ) { extern void * p ; void * q ; }"
        .split_whitespace()
        .collect::<Vec<_>>();
    let body = &unit[unit.iter().position(|text| *text == "{").unwrap() + 1..unit.len() - 1];
    let protected = frame_protected_locals(&unit, body, &BTreeSet::new());
    assert!(!protected.contains("p"), "{protected:?}");
    assert!(protected.contains("q"), "{protected:?}");
}
