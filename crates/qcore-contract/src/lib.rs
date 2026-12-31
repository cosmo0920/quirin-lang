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

//! Declarative `.qcore` contract machinery (layer L1 of
//! `docs/GENERALIZATION_PLAN.md` §3.1, the W1 target crate): the
//! total-or-reject resource-contract loader and the contract-observation
//! interpreter. Contracts are trusted assumptions, never verified facts.
//!
//! `chunk_contract` evaluates declared schema paths; source import remains a
//! separately checked boundary in the caller.

/// The premise-formula vocabulary and validator, re-exported for the gateway
/// (rules 38k, 79 and 81 check their conditions with it): the workspace
/// layering lets `qcore-c-gateway` depend on this crate, never on
/// `qcore-frontend` directly.
pub use qcore_frontend::premise_formula;
/// The G01p lexer and quantified-proposition printer behind
/// [`premise_formula`], re-exported for the gateway's formula-table tests
/// (canonical printing checks), under the same layering rule.
pub mod audited_project;
pub mod formula_syntax {
    pub use qcore_frontend::{lexer, quant_proposition};
}
pub mod arena_conditional;
pub mod array_bounds_contract;
pub mod bounds_contract;
pub mod bounds_hypotheses;
pub mod bounds_quant;
pub mod bundle;
pub mod callback_return_out;
pub mod conditional_release;
pub mod contract_inclusion;
// Card R130-INSTANCE-TRAIT: custody traits (§C04.23).
pub mod contract_lifecycle;
pub mod contract_loader;
pub mod contract_observation;
pub mod contract_revision;
pub mod contract_supersession;
pub mod contract_trait;
pub mod contract_views;
pub mod depends_on_contract;
pub mod deref_parts;
pub mod descriptor_contract_binding;
pub mod descriptor_observation;
pub mod distinct_type_disjointness;
pub mod errno_write_set;
pub mod event_concurrency_contract;
pub mod event_loop_concurrency;
mod extension_compatibility;
pub mod extern_bridge;
pub mod field_invariance;
// Card RUST-SIDE-CONTRACT-MIGRATION phase 2: declared frame effects (rule 48).
pub mod frame_effects;
// Card RUST-SIDE-CONTRACT-MIGRATION phase 3: one-fact callee declarations
// (rules 14e and 38c).
pub mod library_version;
pub mod literal_facts;
pub mod member_slot_out;
pub mod multi_parent_borrow;
pub mod ptr_nullness_handoff;
pub mod refcount_acquire;
pub mod require_bundle;
pub mod struct_field_arena;
pub mod value_identity;
pub mod vtable_dispatch;
// Card QUIRIN-AUDIT-CONNECT: declared cross-crate contract dependencies (C15.2).
pub mod contract_dependency;
pub mod list_finiteness;
pub mod load_path_manifest;
pub mod local_condition;
pub mod outer_contract;
pub mod parallel_contract;
pub mod profile_loader;
pub mod provider_location;

mod profile_json;
pub mod typed_profile;
// Card R131-CONST-REFINES-MUT: built-in type targets and the closed
// refinement prelude (§C04.23.6).
pub mod view_refinement;

pub mod chunk_contract;

pub mod formal_binding;
pub mod hypothesis;
pub mod hypothesis_bindings;

pub mod premise_flow;

pub mod premise_flow_consumer;

pub mod premise_metadata_bridge;

pub mod guarded_decomposition;

pub mod guarded_metadata_bridge;

pub mod logger_effects;

/// Card W48-RK-LOG-CALLER-FRAME (rule 32): the caller-frame projection of a
/// reviewed logger effect model and its declarations' exact premise sets.
pub mod caller_frame;

/// Finite source-bound Monkey scheduler lifetime obligations.
pub mod scheduler_lifetime;

pub mod quant_theorem;

pub mod quant_condition;

pub mod quant_variant_loader;

pub mod boolean_condition_profile;
