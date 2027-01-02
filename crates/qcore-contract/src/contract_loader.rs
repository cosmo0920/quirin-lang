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

//! Total-or-reject bridge from native contract modules to legacy-C custody.
//!
//! # Interpreter selection
//!
//! `the canonical contract corpus` is shared by three consumers with disjoint vocabularies.
//! The **`requires resource_contract_v1` marker is the selector**: a declaration
//! that carries it must map completely into [`ResourceFunctionContract`], and a
//! declaration that does not carry it is rejected here rather than skipped, so
//! asking this loader for a `ResourceContracts` environment over an
//! observation/lifecycle module fails closed instead of silently producing a
//! weaker table. `compiler/tests/contract_loader.rs::
//! every_corpus_module_outside_the_v1_vocabulary_is_rejected_not_skipped` pins
//! that split over the whole corpus.
//!
//! | Clause family | Owner |
//! | --- | --- |
//! | `requires resource_contract_v1` + the `resource_*` predicates below | this loader |
//! | integer/Boolean ghost predicates (`result == 0`, `field_NAME`, `busy`, `lock`, `allocations`, `releases`, `old(...)` arithmetic) | `contract_observation` and the ChunkIO/source interpreters |
//! | named atomic lifecycle propositions (`chunk_is_live`, `arena_is_discharged`, `descriptor_custody_is_discharged_once`, ...) | the mechanism/lifecycle interpreters |
//! | `own<T>` / `borrow<'a, _, T>` parameters, `use` annotations, `effects { .. }` rows, `quant` clauses, `ensures any`, `ensures error(E)`, `result<T, E>` returns, `resource type` / `error` / `axis` declarations | the QCore language front end and checker |
//!
//! These families are not approximated into custody modes. A resource
//! projection of a lifecycle module is written as its own v1 module (as
//! `fluent_bit/resource_memory.qv` projects `fluent_bit/memory.qv`);
//! it is never inferred by dropping predicates this loader cannot check.
//!
//! # Version 1 vocabulary
//!
//! Every parameter and the result must occur exactly once, and all clauses
//! other than the marker must be `ensures normal` calls:
//!
//! - `resource_borrowed(p)` -> Borrowed (no custody requirement).
//! - `resource_{owned,consumed,released,out}(p, nullable|nonnull)` -> that mode.
//! - `resource_{stored,removed}(p, owner, nullable|nonnull)` -> indexed custody.
//! - `resource_return_none()` -> None; `resource_return_owned(nullability)` -> Owned.
//! - `resource_return_reallocated(p, nullability)` -> Reallocated, requiring
//!   an Owned parameter; null failure preserves it, success replaces it once.
//! - `resource_return_alias(p, nullability)` and
//!   `resource_return_interior(p, nullability)` -> Derived (card
//!   W43-LIBC-RESULT-ALIAS): the result is `p`'s own value, or a pointer into
//!   the object `p` points to, and owns nothing. See below.
//! - `resource_variadic_data_tail()` -> the declaration additionally covers
//!   calls that pass *more* actuals than it names. See below.
//! - `resource_variadic_borrowed_tail()` -> the data tail, strengthened: every
//!   trailing argument is `Borrowed` (card CG26-VARIADICS). See below.
//! - `resource_kind(p, KIND)` and `resource_return_kind(KIND)` -> the non-heap
//!   kind of a custody position (card W43-DESCRIPTOR-RESOURCE-TRACKING). See
//!   below.
//! - `resource_no_return()` -> the call never returns and no frame of the
//!   caller's thread resumes (card CG21-CALL-EXITS-AND-BOUNDARIES). See
//!   below.
//! - `resource_non_local_exit()` -> the call has no normal return and transfers
//!   control non-locally (`longjmp`, `luaL_error`, etc.) to an enclosing frame
//!   while the program continues. Distinct from `resource_no_return()` because
//!   live caller resources are abandoned, never discharged by process exit.
//!   See below.
//! - `resource_kind_failure_use(p, KIND)` -> the in-place use at `p` is
//!   defined on an object whose initialiser may have failed (card
//!   CG25-IN-PLACE-REGEX-REGERROR-FAILURE-EDGE; `contract_in_place.rs`).
//! - `resource_written(p)` -> on every normal return the callee has stored a
//!   complete plain value of the pointee type through the borrowed mutable
//!   pointer `p` when `p` is non-null; no custody moves (card
//!   OUT-PARAM-UNCONDITIONAL-WRITERS). Read only by the source review's
//!   initialization check. A parameter takes it or a §C04.13.3
//!   return-correlated write (`resource_on_return(OP, K, resource_written(p))`),
//!   never both.
//!
//! and one further **precondition** beside the marker:
//!
//! - `requires resource_literal_argument(p, LITERAL);` -> the declaration
//!   applies only at call sites whose actual at `p` is exactly `LITERAL`. See
//!   below.
//!
//! # The variadic data tail (card O04-TRACE)
//!
//! A C variadic function (`void flb_trace(const char *, ...)`) has no
//! per-argument declaration for its tail, so before this clause the vocabulary
//! could only describe one arity at a time — card O04-ARMS declared `flb_error`
//! at its single call site's arity and recorded the gap as
//! **`O04-ARMS-VARIADIC`**.
//!
//! `ensures normal resource_variadic_data_tail();` is that missing form. It
//! declares, for **every** argument beyond the named parameter vector:
//!
//! * the callee takes **no custody** of it, and
//! * the callee **retains no pointer** to it past the call.
//!
//! **What it does not say.** It is a trusted assumption about the callee's
//! contract, exactly like every other clause here; it verifies nothing about
//! the callee's body, and it is not a claim that the callee is a `printf`-style
//! formatter, that the tail is type-correct against a format string, or that
//! the tail arguments are read at all. It also does not admit anything on its
//! own: a consumer that honours the tail must still establish, per call site,
//! that each tail actual really is data. The C gateway does exactly that
//! (`qcore_c_gateway::variadic_nested`), and an actual that carries a tracked
//! resource identity is refused there even under this declaration — the
//! declaration covers what it covers.
//!
//! **The borrowed tail (card CG26-VARIADICS).**
//! `ensures normal resource_variadic_borrowed_tail();` states the same two
//! facts and one more: every trailing argument is a `Borrowed` position. A
//! consumer may then read a tracked identity there as a borrow (its liveness
//! required, nothing acquired, released or transferred) instead of refusing
//! it. It is a strengthening of the data tail, not a second clause beside it:
//! a declaration carries at most one of the two, and the borrowed tail sets
//! the data-tail flag as well, so every check keyed on the data tail (the C
//! declaration must be variadic) applies to it unchanged.
//!
//! The tail flag is **not** carried on [`ResourceFunctionContract`]. It is
//! rederived from the retained trusted source texts by
//! [`variadic_data_tails`], so a contract environment that has no declared
//! sources — an inferred W4 summary, a provider proposal, a directly
//! constructed table — has no tails at all, which is the fail-closed direction.
//!
//! # The no-return exit (card CG21-CALL-EXITS-AND-BOUNDARIES)
//!
//! `ensures normal resource_no_return();` states that the call has **no
//! normal exit**: its normal postcondition is false, so every other
//! `ensures normal` clause of the declaration holds vacuously and states only
//! what the call requires of its actuals. It also states the **kind** of the
//! exit the call takes instead: the program terminates (or the behaviour is
//! undefined), and no frame of the calling thread resumes. A non-local exit
//! (`longjmp`, `pthread_exit`) is not this exit and must never be declared
//! with it: a frame's live resources are abandoned there, not discharged.
//! The C attribute `noreturn` alone cannot tell the two apart, which is why
//! the kind is a declaration and not an inference.
//!
//! The loader admits it only on a `unit` result with `resource_return_none()`
//! and `resource_borrowed` on every parameter (the declaration's whole custody
//! statement is then its preconditions). Like the variadic tail it is **not**
//! carried on [`ResourceFunctionContract`]; it is rederived from the retained
//! trusted texts by [`no_return_callees`]. A consumer that does not read it
//! applies the declaration as an ordinary borrowing call with a continuation
//! C does not have, which over-approximates the paths and is never the unsound
//! direction; the C gateway reads it where it lowers the call as a path end
//! (rule 11o), and only where the call's own Clang declaration is `noreturn`.
//!
//! # The non-local exit (`resource_non_local_exit()`)
//!
//! `ensures normal resource_non_local_exit();` states that the call has **no
//! normal return** and transfers control non-locally (e.g. `longjmp`,
//! `luaL_error`, `lua_error`, `luaL_argerror`) to an enclosing handler frame
//! while the program continues. Unlike `resource_no_return()`, an enclosing
//! frame may resume, so live owned resources held in the caller's frame are
//! **abandoned** (leaked) rather than discharged by process termination.
//!
//! Because C APIs such as LuaJIT declare non-local error exits with a dummy
//! scalar return type (`int luaL_error(...)` for the `return luaL_error(...);`
//! idiom) even though no return value is ever produced, the loader admits
//! `resource_non_local_exit()` on `unit` or a scalar C return type with
//! `resource_return_none()` and `resource_borrowed` on every parameter. It is
//! mutually exclusive with `resource_no_return()`. Like `resource_no_return()`,
//! it is rederived from the retained trusted texts by
//! [`non_local_exit_callees`] / [`declared_non_local_exit_callees`]; the C
//! gateway refuses every call to a `resource_non_local_exit()` callee
//! fail-closed (`Unknown`) and never lowers it as a `PathEnd` or normal
//! continuation.
//!
//! # Derived results (card W43-LIBC-RESULT-ALIAS)
//!
//! `memcpy` returns its first argument and `strchr` returns a pointer into its
//! first argument or NULL. Neither result is fresh custody, and
//! `resource_return_none()` would drop the relation between the result and the
//! base, so neither was declarable. Two result predicates now state it:
//!
//! * `resource_return_alias(p, n)` — the result is the value of `p` itself
//!   ([`DerivedExtent::Exact`]); with `nullable` the call may return NULL
//!   instead (`gmtime_r`), with `nonnull` it never substitutes NULL (`memcpy`).
//! * `resource_return_interior(p, n)` — the result points into the object `p`
//!   points to ([`DerivedExtent::Interior`]); with `nullable` it may be NULL.
//!
//! Both load to [`ResourceReturnMode::Derived`]. The result is **non-owning**:
//! it acquires, discharges and transfers nothing. `p` must be a
//! `resource_borrowed` parameter of type `ptr<mut, u8>` or `ptr<const, u8>`,
//! and the result type must be one of those two; a base declared
//! `ptr<const, u8>` under a `ptr<mut, u8>` result records `const_dropped`.
//! Every other placement rejects the module. What a consumer must do with the
//! relation — a release of the result is not a release of the base, a release
//! of the base invalidates the result — is contract spec §C04.3; this loader
//! only states it.
//!
//! **Version.** This is an addition to resource vocabulary version 1, as the
//! variadic tail and the literal premise were: the marker is unchanged, every
//! module that loaded before loads to the same functions, and a loader that
//! predates the predicates rejects a module using them (unknown predicate)
//! rather than misreading it. The exact module texts travel with every
//! verdict in `source_assumptions`, so the evidence identity already names
//! which declarations — and therefore which vocabulary — a verdict rests on.
//!
//! # Resource kinds (card W43-DESCRIPTOR-RESOURCE-TRACKING)
//!
//! A custody position carries a [`ResourceKind`]: `heap` (spelled by the
//! **absence** of a kind clause, so every earlier module loads to exactly the
//! contract it loaded to before), `descriptor`, `stream`, `directory`,
//! `dynamic_library` or the in-place `regex` (card CG25-RESOURCE-KINDS, whose
//! placement rules are in `contract_in_place.rs`, contract spec §C04.6.1).
//! A consumer discharges an obligation only
//! with a release of its own kind (contract spec §C04.6). The clauses are
//! `ensures normal resource_kind(p, KIND);` on an owned, consumed, released or
//! out parameter and `ensures normal resource_return_kind(KIND);` on an owned
//! result; a borrowed, stored, removed or reallocated position, a derived or
//! `none` result, an unknown kind, the spelled-out `heap` and a duplicate each
//! reject the whole module.
//!
//! `descriptor` is the one kind carried by an **integer**. Its position must be
//! typed `i32`, and its validity is spelled `sentinel` (may be the failure value
//! `-1`) or `valid`, never `nullable`/`nonnull`; conversely `sentinel`/`valid`
//! on any other position rejects the module. That is the only way a scalar ever
//! carries custody here: an `i32` position without the `descriptor` kind keeps
//! the borrowed-only rule and its verbatim refusals. A descriptor has no out
//! slot in this vocabulary.
//!
//! **Version.** An addition to vocabulary version 1, as the derived results
//! were: the marker is unchanged, kinds serialize only when non-heap, and a
//! loader that predates the clauses rejects them (unsupported predicate or
//! nullability) rather than misreading them.
//!
//! # The literal-argument premise (card HASH-CLAUSE)
//!
//! A v1 declaration names one custody mode per parameter and says nothing about
//! argument *values* (§C04.2 has no value-dependent mode). Some real C entry
//! points switch behaviour on a scalar argument:
//! `flb_hash_table_add(ht, key, key_len, val, val_size)` stores the caller's
//! pointer uncopied and never frees it at `val_size == 0`, and allocates its own
//! copy at a positive size. A declaration read off one arm must not be believed
//! on the other.
//!
//! `requires resource_literal_argument(p, LITERAL);` is that restriction, as a
//! first-class clause. It declares that the contract applies **only** at call
//! sites whose actual at parameter `p` is exactly the token sequence a C lexer
//! produces for `LITERAL`; everywhere else a consumer MUST treat the callee as
//! undeclared. The clause can therefore only ever **withdraw** call sites the
//! declaration would otherwise have covered — it can never admit one, and it
//! never alters the modes.
//!
//! It is a `requires` clause because it is a precondition on *applicability*,
//! and it names its parameter by name because every other predicate in this
//! vocabulary does. `LITERAL` is a decimal integer with an optional leading
//! minus and no suffix, alternate base, leading zero or second spelling of zero;
//! a spelling this loader cannot compare exactly against a C token vector is
//! rejected rather than approximated. The declared spelling is therefore
//! **canonical**: one spelling per value. The *call site* may spell the same
//! value several ways, and which of those a consumer admits is decided by the
//! consumer against this canonical form — see
//! `qcore_c_gateway::legacy_literal_premise` and §C04.5.
//!
//! ## Any parameter, deliberately (card HASH-REFINE)
//!
//! `p` may name a parameter of **any** declared type in this vocabulary. The
//! decision is closed rather than open-ended, because the vocabulary is: a
//! parameter is either a [`SCALAR_ABI_TYPES`] projection or a
//! [`POINTER_ABI_TYPES`] one, so restricting the clause could only mean
//! "scalars only". Three measured reasons against that restriction:
//!
//! 1. A literal premise on a pointer parameter is **meaningful**: an integer
//!    constant expression with value `0` is C's null pointer constant
//!    (C11 6.3.2.3p3), so `requires resource_literal_argument(p, 0);` declares
//!    a contract read off the arm where `p` is null. That is a legitimate C04
//!    use, exercised end to end by the gateway's null-sentinel fixture.
//! 2. A premise on any parameter can only ever **withdraw** call sites, so a
//!    premise that no call site can satisfy — a nonzero literal at a pointer
//!    parameter, which is not even valid C without a cast — is vacuous in the
//!    *refusing* direction. Restricting buys no soundness.
//! 3. The retired comment directive imposed no such restriction either, so
//!    adding one would move the migration baseline in the refusing direction
//!    with no measured need.
//!
//! What the loader does still refuse is unchanged: the name must be a parameter
//! of this declaration, and at most one premise may name each parameter.
//!
//! ## The non-null arm (card FQ-35, `OPENSSL-NONNULL-ARGUMENT-PREMISE`)
//!
//! Some functions split on whether a pointer argument is NULL, and the
//! interesting arm is the other one: `X509_NAME_oneline(a, buf, size)`
//! allocates when `buf` is NULL and returns `buf` otherwise.
//! `requires resource_literal_argument(p, nonnull);` bounds a declaration to
//! that arm. It is admitted only at a `ptr` parameter (a scalar or `fnptr`
//! parameter rejects the module) and loads as
//! [`DeclaredLiteralArgument::nonnull`]. A consumer meets it only where the
//! actual is *structurally* a pointer to an object, never where it is a
//! pointer value that happens to be non-null on some path: the gateway admits
//! the address of a named object (`&x`) and an array object's name, and
//! withdraws the declaration everywhere else. A consumer that does not decide
//! the arm must withdraw too; the declared token vector `["nonnull"]` is a
//! marker, not a C spelling.
//!
//! ## Beside a synchronous invocation (card OPENSSL-PEM-CALLBACK-ARM)
//!
//! A premise stands beside retaining clauses only when every one of them is a
//! synchronous invocation, `resource_callback_invoked` or
//! `resource_callback_invoked_or_default` (§C04.19), or (card
//! OPENSSL-BIO-READER-INVOCATIONS) an opaque slot invocation,
//! `resource_callback_slot_invoked` (§C04.19.3): the PEM
//! readers' `x` reuse arm is withdrawn by a premise while their password
//! callback and the BIO's slots are stated exactly. Such a declaration is
//! withheld from the function map like every callback declaration, so the
//! gateway's premise rewrite reaches retaining declarations too
//! (`qcore_c_gateway::legacy_literal_premise`, gateway rule 57). A table, a
//! registration, a registry, a plain member invocation, and every other
//! retaining clause beside a premise still reject.
//!
//! Total-or-reject applies in full: an unknown parameter name, a malformed
//! literal, a second premise on the same parameter, and any other `requires`
//! spelling each reject the **whole module**, so a typo can never leave a
//! declaration silently unrestricted.
//!
//! Like the variadic tail, the premise is **not** carried on
//! [`ResourceFunctionContract`]; it is rederived from the retained trusted
//! source texts by [`literal_argument_premises`], so an environment with no
//! declared sources — an inferred W4 summary, a provider proposal, a directly
//! constructed table — declares no premises. That direction is fail-closed for
//! the *loader* (no premise is claimed) and consumers must treat a rederivation
//! failure over sources that mention the clause as a refusal, never as an empty
//! premise set: `qcore_c_gateway::legacy_literal_premise` does exactly that.
//!
//! The mechanism this clause replaces was the machine-parsed
//! `// qcore-premise: literal_argument(...)` comment directive of card
//! HASH-CONTRACTS. That carrier is **retired**, and a leftover occurrence of it
//! must fail loudly rather than rot: a module whose text still contains the
//! directive introducer is rejected by name — see
//! [`RETIRED_PREMISE_DIRECTIVE`]. Silently ignoring one would drop a declared
//! restriction, which is exactly the fail-open direction.
//!
//! Signatures are opaque C ABI projections, not checked C layouts. The type
//! vocabulary is likewise an explicit table, not a wildcard:
//!
//! - [`SCALAR_ABI_TYPES`] — sizes, counts, flags, descriptors, offsets and
//!   real-valued readings. Borrowed only, unless the position declares the
//!   integer-carried `descriptor` kind on an `i32` (see *Resource kinds*):
//!   every other custody mode on a scalar is rejected. Card NEIGHBOURS admitted `f32` and
//!   `f64` under exactly the condition this note stated for them — a resource
//!   API in scope that passes one: Fluent Bit's `double flb_time_now()`
//!   (`src/flb_lib.c:936`), whose reading `flb_input_chunk_create` stores in
//!   `ic->create_time`. Before that there was no use, and the table had none.
//! - [`POINTER_ABI_TYPES`] — the custody-bearing projections. `resource_out`
//!   additionally requires `ptr<mut, ptr<mut, u8>>`, and any non-`None` result
//!   requires a pointer return type.
//! - [`FUNCTION_POINTER_ABI_TYPE`] (`fnptr`) — the projection of a pointer to
//!   function. Borrowed only, by the same two gates that hold every scalar
//!   borrowed-only: both key on the leading word `ptr`, which `fnptr` is not.
//! - [`VA_LIST_ABI_TYPE`] (`va_list`) — the projection of the compiler's
//!   `__builtin_va_list` at a parameter. Borrowed only, by the same two gates,
//!   and a parameter type only (card W44-LIBC-RESIDUALS).
//! - `unit` is a result type only, never a parameter type.
//!
//! Acquire/Release/Escape/Neutral compatibility kinds map respectively to Owned
//! results, Released/Consumed parameters, and borrowed-only/None contracts.
//! A pointer error sentinel (a resource returned as `MAP_FAILED` rather than
//! null) remains unrepresentable and is rejected. The integer sentinel `-1` of
//! a file descriptor is representable only through the `descriptor` kind and
//! its `sentinel`/`valid` words (card W43-DESCRIPTOR-RESOURCE-TRACKING); no
//! other scalar sentinel is, and nullability is never reinterpreted as one. Conditional effects, effects
//! rows, quantitative clauses, arbitrary predicates and other exits are
//! likewise rejected.
//!
//! Files are trusted assumptions, not proofs. The exact input texts are retained
//! in ResourceContracts and independently reloaded by the certificate checker.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::contract_inclusion::{
    ContractInclusionError, ContractLoadPath, Elaborated, Elaborator, InclusionCode,
    LoadPathResolver, module_key, reject_unresolved_inclusion, replay_evidence,
};
use qcore_frontend::frontend::{
    DeclarationKind, SourceContractClauseKind, SourceContractExitSelector, SourceDeclaration,
    SourceModuleMode, parse_source_program,
};
use qcore_frontend::lexer::{Symbol, TokenKind, lex};

// Card W45-FB-RETRY-LIFETIME: counted-user and container clauses.
#[path = "contract_counted_users.rs"]
mod counted_users;
#[path = "contract_in_place.rs"]
mod in_place;
// Card CG23-RELATIONAL-POSTCONDITIONS: return-code dispositions (§C04.13).
#[path = "contract_relational.rs"]
mod relational;

// Card CALLEE-RETENTION-CLASS1: the retention clauses (§C04.14).
#[path = "contract_retained_by.rs"]
mod retained_by;
// Card R130-INSTANCE-TRAIT: the registration clauses a custody trait
// elaborates into (§C04.23.4).
#[path = "contract_registration.rs"]
mod registration;
// Card SLOT-MOVE-AND-INTERIOR-BORROW: the slot clauses (§C04.15, §C04.16) and
// the borrowed result (§C04.3.4).
#[path = "contract_slot_move.rs"]
pub mod slot_move;
// Card REFCOUNT-RESOURCE-KIND: the reference clauses (§C04.17).
#[path = "contract_reference_count.rs"]
mod reference_count;
// Card CG22-CALLBACK-REGISTRY-CONTRACT: the callback clauses (§C04.19).
#[path = "contract_callback.rs"]
mod callback;
// Card CG22-OP-CALLBACKS-AND-SERVED-QUEUES: the type-switched release
// (§C04.19.2).
#[path = "contract_arm_release.rs"]
mod arm_release;
// Card OP-CONSTRUCTOR-DECLARATIONS: a constructor's result state (§C04.19.4).
#[path = "contract_constructed_state.rs"]
mod constructed_state;
// Card SUPPLIED-OWNED-RETURN-CODE-HANDOFF: a formal the callback takes
// depending on its return code, and the module's aliases (§C04.19.5).
#[path = "contract_descriptor_cell.rs"]
mod descriptor_cell;
#[path = "contract_handoff.rs"]
mod handoff;
#[path = "contract_member_path.rs"]
mod member_path;
// Card O00-CHUNK-BACKEND-CONSTRUCTORS: a result a parameter's member also
// holds, invalid there after a null result (§C04.34).
#[path = "contract_published_result.rs"]
mod published_result;
use qcore_schemas::contract::{
    ContractTrust, DerivedExtent, PendingHumanReview, ResourceContracts, ResourceFunctionContract,
    ResourceKind, ResourceParameterMode, ResourceReturnMode, ReviewDeferral, ReviewDisposition,
    ReviewScope,
};

/// Opaque C ABI scalar projections. Borrowed only: they carry sizes, counts,
/// flags, descriptors, offsets and real-valued readings, never custody.
/// Widening this table changes which signatures can be *written*, never what a
/// loaded contract means.
///
/// `f32`/`f64` were added by card NEIGHBOURS so that Fluent Bit's
/// `double flb_time_now()` could be declared with its OWN return type rather
/// than projected onto an integer it does not have. Nothing else moved with
/// them: a float is refused in every custody mode exactly as every other scalar
/// is, and a non-`None` result still requires a pointer return type, so no
/// float can occupy a custody position. `unit` and every pointer spelling
/// outside [`POINTER_ABI_TYPES`] stay refused as parameter types.
pub const SCALAR_ABI_TYPES: &[&str] = &[
    "bool", "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize", "f32", "f64",
    "c_long", "c_ulong",
];

/// Opaque C ABI pointer projections. These are the custody-bearing types.
///
/// Card **W43-ABI-ENUM-AND-CONST-PP** (gateway rule 12v) added
/// `ptr<mut, ptr<const, u8>>`, a pointer to a pointer to const (`const char
/// **`, `const void **`): the outer `mut` says the slot the outer pointer
/// designates is not `const`, the inner `const` is the innermost pointee's.
/// It carries custody exactly as `ptr<mut, ptr<mut, u8>>` does, except that
/// `resource_out` still requires that one spelling (a fresh object delivered
/// through a slot of pointers to const has no measured need). A qualifier on
/// the slot (`char *const *`) has no spelling and stays refused.
pub const POINTER_ABI_TYPES: &[&str] = &[
    "ptr<mut, u8>",
    "ptr<const, u8>",
    "ptr<mut, ptr<mut, u8>>",
    "ptr<mut, ptr<const, u8>>",
];

/// The opaque C ABI projection of a **pointer to function** (card
/// **CONSTRUCTOR-RESIDUALS-ABI-TYPEDEF**).
///
/// It is deliberately *not* an entry of [`POINTER_ABI_TYPES`] and deliberately
/// not spelled `ptr<…>`. A function designator is never a resource identity in
/// this model, so a function pointer can never carry custody, and the two gates
/// that decide custody both key on the leading word `ptr`:
/// `custody mode requires a pointer parameter` and
/// `owned result requires a pointer return type`. Spelling this projection
/// `fnptr` therefore makes every custody mode on it — and an owned result of it
/// — a **load-time rejection**, by the rules that were already there.
///
/// It is not folded onto `u64`/`usize` either. That would be the same
/// eight-byte reading on the LP64 targets audited here, but it would also make
/// a declaration of an *integer* parameter and a declaration of a *callback*
/// parameter indistinguishable, and card LOADER-ABI's whole point is that the
/// declared spelling is compared against the C declaration. A separate spelling
/// keeps the comparison exact in both directions: a `fnptr` declaration is
/// refused for every C type that is not a pointer to function, and every other
/// spelling is refused for one that is.
///
/// Like [`SCALAR_ABI_TYPES`], widening the vocabulary changes which signatures
/// can be *written*, never what a loaded contract means. The condition card
/// NEIGHBOURS stated for `f32`/`f64` is met here too: a resource API in scope
/// passes one — msgpack's
/// `msgpack_packer_init(msgpack_packer *, void *, msgpack_packer_write)`,
/// whose third parameter is `typedef int (*msgpack_packer_write)(void *, const
/// char *, size_t)` and which the production `flb_input_chunk_create` calls.
pub const FUNCTION_POINTER_ABI_TYPE: &str = "fnptr";

/// The opaque C ABI projection of the compiler's variable-argument list type,
/// `__builtin_va_list` (card **W44-LIBC-RESIDUALS**, `LIBC-PRINTF-VA-LIST`).
///
/// glibc spells the last parameter of `vsnprintf`, `vprintf`, `vfprintf` and
/// `vsprintf` `__gnuc_va_list __arg`, a typedef of the builtin. What the
/// builtin *is* depends on the target — `__va_list_tag[1]`, adjusted to an
/// object pointer at a parameter, on x86-64; a structure passed by value on
/// AArch64 — so no existing spelling reads it without binding the reader to a
/// target. This spelling names the type, not its representation, and so it is
/// target-independent.
///
/// It is deliberately **not** spelled `ptr<…>`: the two custody gates key on
/// the leading word `ptr`, exactly as they do for [`FUNCTION_POINTER_ABI_TYPE`],
/// so `resource_borrowed` is the only mode a declaration can write on it. A
/// variable-argument list is read as data by the callee; it is never a resource
/// identity. It is a **parameter** type only: a function cannot return the
/// array type the builtin is on x86-64, and no declaration in scope needs a
/// result of it, so it is left out of the result vocabulary.
///
/// Like [`SCALAR_ABI_TYPES`], widening the vocabulary changes which signatures
/// can be *written*, never what a loaded contract means. The condition card
/// NEIGHBOURS stated is met: a resource API in scope passes one — glibc's
/// `vsnprintf`, called in 25 functions of the pinned corpus.
pub const VA_LIST_ABI_TYPE: &str = "va_list";

/// Projection of a C `struct` or `union` passed by value at a parameter
/// (borrowed-only) or returned by value when verified transitively scalar-only
/// (`resource_return_none()` only, card E1-S1 / `MPACK-STRUCT-RESULT-BY-VALUE`).
pub const RECORD_ABI_TYPE: &str = "record";

/// Projection of a scalar-lane SIMD vector type (`__attribute__((vector_size(..)))`,
/// `ext_vector_type`, `neon_vector_type`, e.g. `__m128i` / `flb_vector8`).
///
/// Deliberately not in [`POINTER_ABI_TYPES`]: every lane is a scalar value and
/// holds zero resource handles, so only `resource_borrowed` (parameters) and
/// `resource_return_none()` (results) are admitted.
pub const SIMD_VECTOR_ABI_TYPE: &str = "simd_vec";

/// The introducer of the retired `qcore-premise` comment directive (card
/// HASH-CONTRACTS, superseded by HASH-CLAUSE's `resource_literal_argument`
/// clause).
///
/// A contract module whose text still contains it is **rejected**, anywhere in
/// the text and in any comment shape. Ignoring a leftover directive would drop
/// the restriction it declares and silently widen the declaration back to every
/// call site, so the refusal is deliberately broader than the shape the
/// directive parser recognised: prose that names the retired introducer belongs
/// in this loader's own documentation, never in a contract module.
pub const RETIRED_PREMISE_DIRECTIVE: &str = "qcore-premise:";

/// Reject a module carrying the retired directive.
fn reject_retired_premise_directive(path: &str, source: &str) -> Result<(), String> {
    if source.contains(RETIRED_PREMISE_DIRECTIVE) {
        return Err(format!(
            "{path}: the `{RETIRED_PREMISE_DIRECTIVE}` comment directive is retired; \
             declare `requires resource_literal_argument(PARAMETER, LITERAL);` instead"
        ));
    }
    Ok(())
}

/// One declared literal-argument premise (card HASH-CLAUSE): the contract
/// applies only where the actual at `parameter` is exactly `literal`.
///
/// `literal` is the token *texts* a C lexer produces for the declared spelling,
/// so a consumer comparing against a C token stream compares vectors and never
/// re-parses a number: `0` is `["0"]` and `-1` is `["-", "1"]`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeclaredLiteralArgument {
    /// Index into the declaration's parameter list.
    pub parameter: usize,
    /// The declared literal, as C token texts.
    pub literal: Vec<String>,
    /// Card **CURRENT-CONTEXT-NEW-TRIAGE** (D3, §C04.5.1): whether the
    /// parameter is pointer-typed (`ptr<…>` or `fnptr`). At such a parameter
    /// with the declared literal `0`, a consumer also admits the C11 6.3.2.3p3
    /// null pointer constant `(void *) 0`.
    pub pointer: bool,
    /// Card **FQ-35** (`OPENSSL-NONNULL-ARGUMENT-PREMISE`, §C04.5): the
    /// premise is the non-null arm, `resource_literal_argument(p, nonnull)`,
    /// admitted only at a pointer parameter. It holds only where the actual
    /// is structurally an array object or the address of a named object or
    /// function (C11 6.3.2.3p3: such a pointer compares unequal to the null
    /// pointer), never at an arbitrary pointer value. `literal` is then the
    /// single word `["nonnull"]`, which no consumer may compare as a token
    /// vector: a consumer that does not decide the non-null arm withdraws.
    pub nonnull: bool,
}

/// The declared spelling of the non-null arm (card **FQ-35**, §C04.5).
pub const NONNULL_ARGUMENT_WORD: &str = "nonnull";

/// What a declared loop-owner obligation says the operation does to the loop
/// its instance's collectors attach to (card **W47-LOOP-OWNER-CONTRACTS**,
/// §C04.9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LoopOwnerOperation {
    /// Reads loop-owned state (a collector's `running` flag).
    Read,
    /// Mutates the loop's links or a collector's state.
    Mutate,
}

/// `requires resource_loop_owner(p, read|mutate);` (card
/// **W47-LOOP-OWNER-CONTRACTS**, §C04.9): the declaration applies at a call
/// site only where the call's derived thread is exactly the owner of the loop
/// that the instance at `p` attaches its collectors to. No per-unit resource
/// route derives a thread, so there the declaration is never applied; only the
/// thread-entry census route can discharge it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeclaredLoopOwner {
    /// Index into the declaration's parameter list: the input instance.
    pub parameter: usize,
    pub operation: LoopOwnerOperation,
}

/// The loop-owner precondition's name.
pub const LOOP_OWNER_CLAUSE: &str = "resource_loop_owner";

/// What a declared thread-synchronization obligation says the call is (card
/// **W47-CONDVAR-JOIN-PUBLICATION**, §C04.10, gateway rule 10q).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ThreadSyncOperation {
    /// `pthread_cond_wait`: releases and reacquires the named mutex.
    CondWait,
    /// `pthread_cond_timedwait`: as a wait, and may return on a deadline.
    CondTimedWait,
    /// `pthread_cond_signal`.
    CondSignal,
    /// `pthread_cond_init`: only in a quiescent phase.
    CondInit,
    /// `pthread_cond_destroy`: only in a quiescent phase.
    CondDestroy,
    /// `pthread_join`: ends a thread; only a checked zero result joins.
    Join,
}

impl ThreadSyncOperation {
    /// The clause's spelling of the operation.
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::CondWait => "cond_wait",
            Self::CondTimedWait => "cond_timedwait",
            Self::CondSignal => "cond_signal",
            Self::CondInit => "cond_init",
            Self::CondDestroy => "cond_destroy",
            Self::Join => "join",
        }
    }

    /// Whether the clause names a mutex after the condvar.
    #[must_use]
    pub const fn names_mutex(self) -> bool {
        matches!(self, Self::CondWait | Self::CondTimedWait)
    }
}

/// `requires resource_thread_sync(cond, mutex, cond_wait|cond_timedwait);`,
/// `requires resource_thread_sync(cond, cond_signal|cond_init|cond_destroy);`
/// or `requires resource_thread_sync(thread, join);` (card
/// **W47-CONDVAR-JOIN-PUBLICATION**, §C04.10): the declaration applies at a
/// call site only where the census discharges the obligation (a wait in a
/// predicate loop under its mutex, a signal under the paired mutex, an
/// `init`/`destroy` in a quiescent phase, a join whose zero result is
/// checked). No per-unit resource route derives any of that, so there the
/// declaration is never applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeclaredThreadSync {
    /// The condvar (a pointer parameter) or the thread (a scalar one).
    pub parameter: usize,
    /// The mutex a wait releases and reacquires (a pointer parameter).
    pub mutex: Option<usize>,
    pub operation: ThreadSyncOperation,
}

/// The thread-synchronization precondition's name.
pub const THREAD_SYNC_CLAUSE: &str = "resource_thread_sync";

/// Which transition of a strictly paired start/stop lifecycle a declared
/// call is (cards **W47-FLB-LIB-LIFECYCLE** and
/// **W47-FLB-LIB-STRICT-PAIRING**, §C04.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LifecycleOperation {
    /// Starts the context's worker: permitted only from created (a restart is
    /// not derived).
    Start,
    /// Stops it: permitted only after a start that returned 0, once; the
    /// first stop ends what the start began. A later stop, a stop after a
    /// failed start and a stop of a never-started context are caller
    /// violations.
    Stop,
    /// Destroys the context: permitted from created, after a failed start,
    /// or after the stop.
    Destroy,
}

impl LifecycleOperation {
    /// The clause's spelling of the operation.
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Destroy => "destroy",
        }
    }
}

/// `requires resource_lifecycle(ctx, start|stop|destroy);` (card
/// **W47-FLB-LIB-LIFECYCLE**, §C04.11): the call is that transition of the
/// strictly paired lifecycle of the context at `parameter`. The clauses the
/// state machine implies are *specifications to check*: the census holds each
/// caller to the preconditions and checks the body clauses against the
/// declared bodies, applying only those in force. No per-unit resource route
/// derives a context's lifecycle state, so there the declaration is never
/// applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeclaredLifecycle {
    /// Index into the declaration's parameter list: the context pointer.
    pub parameter: usize,
    pub operation: LifecycleOperation,
}

/// The lifecycle obligation's name.
/// Card **R130-CFL-ARENA-EXT** (contract spec §C04.3.7): the result
/// predicate `resource_return_owned_unless(p, n)` -- an owned result when the
/// argument at `p` is NULL, a block the argument keeps otherwise.
pub const OWNED_UNLESS: &str = "resource_return_owned_unless";

pub const LIFECYCLE_CLAUSE: &str = "resource_lifecycle";

/// The declared C ABI projection of one admitted declaration (card
/// **LOADER-ABI**).
///
/// The custody modes on [`ResourceFunctionContract`] are what the analyzer
/// applies; these are the *types* the declaration claims those modes sit on.
/// They are discarded by [`ResourceFunctionContract`] on purpose — nothing in
/// the model reads a type — which is exactly why nothing used to compare them
/// against the analyzed translation unit's own C declaration. A consumer that
/// wants that comparison rederives this from the retained trusted texts, the
/// same way [`variadic_data_tails`] and [`literal_argument_premises`] are
/// rederived, so W4 derivation, W4 validation and certificate rechecking all
/// reproduce it from the bytes they already hold.
///
/// Every spelling here is an entry of [`SCALAR_ABI_TYPES`],
/// [`POINTER_ABI_TYPES`], [`FUNCTION_POINTER_ABI_TYPE`], for a parameter only
/// [`VA_LIST_ABI_TYPE`], or, for `result` only, `unit`: the loader admits no
/// other spelling, so a consumer compares against a closed table.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeclaredAbiSignature {
    /// The declared parameter type spellings, in declaration order.
    pub parameters: Vec<String>,
    /// The declared result type spelling, `unit` included.
    pub result: String,
    /// Whether the declaration carries `resource_variadic_data_tail()`.
    pub variadic_data_tail: bool,
}

/// Everything one admitted declaration carries beyond its custody modes.
struct LoadedDeclaration {
    contract: ResourceFunctionContract,
    variadic_data_tail: bool,
    /// Card CG26-VARIADICS: `resource_variadic_borrowed_tail()` was declared
    /// (it implies `variadic_data_tail`).
    variadic_borrowed_tail: bool,
    /// Card CG21-CALL-EXITS-AND-BOUNDARIES: the declaration carries
    /// `resource_no_return()`.
    no_return: bool,
    /// The declaration carries `resource_non_local_exit()`: no normal return,
    /// control transfers non-locally while the program continues.
    non_local_exit: bool,
    literal_arguments: Vec<DeclaredLiteralArgument>,
    /// Card VERDICT-CONTRACT-DEPENDENCIES: every named premise the
    /// declaration states (`requires resource_premise(NAME, FORMULA);`),
    /// in clause order, followed by its literal-argument premises rendered as
    /// premises. This metadata list decides no verdict; C04.21's scoped
    /// atoms/recognized snapshot clause are separately parsed structured data.
    premises: Vec<DeclaredPremise>,
    hypotheses: qcore_schemas::hypothesis::Graph,
    /// Card W47-LOOP-OWNER-CONTRACTS: the declared loop-owner obligation.
    loop_owner: Option<DeclaredLoopOwner>,
    /// Card W47-CONDVAR-JOIN-PUBLICATION: the declared thread-synchronization
    /// obligation.
    thread_sync: Option<DeclaredThreadSync>,
    /// Card W47-FLB-LIB-LIFECYCLE: the declared lifecycle obligation.
    lifecycle: Option<DeclaredLifecycle>,
    abi: DeclaredAbiSignature,
    /// Card W45-CONTRACT-DEFERRED-REVIEW: every review marker, in clause
    /// order. Nonempty withholds the whole contract.
    review: Vec<ReviewDeferral>,
    /// Card W45-FB-BACKLOG-CUSTODY: the declaration carries
    /// `requires resource_body_checked;` (§C06.3): it is a specification of a
    /// body the audit analyses, applied only where that body establishes it.
    body_checked: bool,
    /// Card W45-CONTRACT-REVISION-MODE: the declaration's revision markers,
    /// validated as a whole; `None` when it carries none (pinned).
    revision: Option<qcore_schemas::contract_revision::DeclaredRevision>,
    /// Card OPENSSL-PROVIDER-PLUGIN: the declaration's library version range
    /// (`requires resource_library_version(...)`), at most one.
    library_version: Option<qcore_schemas::library_version::LibraryVersionBound>,
    /// Card QUIRIN-AUDIT-CONNECT: the declaration's declared contract
    /// dependencies (`requires resource_contract_dependency(...)`, C15.2), in
    /// clause order.
    contract_dependencies: Vec<crate::contract_dependency::WrittenDependency>,
    /// Card W48-QR-C-STRUCT-IMPORT: the declaration carries
    /// `[| quant #c_ffi |]`. It is withheld from the function map.
    ffi: Option<DeclaredFfiFunction>,
    /// Card CG23-RELATIONAL-POSTCONDITIONS: the declaration's return-code
    /// dispositions (§C04.13). When set, `contract` is its first class and the
    /// declaration is installed only as a relational contract.
    relational: Option<qcore_schemas::relational_post::RelationalContract>,
    /// Inline `quant variant { ... };` block (§C04.13.2a). When set, the
    /// declaration is installed only in `quant_variants`, never in `functions`.
    quant_variant: Option<qcore_schemas::quant_variant_contract::QuantVariantContract>,
    /// Card CALLEE-RETENTION-CLASS1: the declaration's retention clauses
    /// (§C04.14). When set, the declaration is installed only as a retaining
    /// contract, never in the function map.
    retaining: Option<qcore_schemas::retained_by::RetainingContract>,
    /// Card R130-CFL-ARENA-EXT (§C04.3.7): the declaration's owned-unless
    /// result. When set, the declaration is installed only in the
    /// owned-unless table, never in the function map.
    owned_unless: Option<qcore_schemas::owned_unless::OwnedUnlessContract>,
    /// Card OUT-PARAM-ON-RETURN-INIT (§C04.13.3): the declaration's
    /// return-correlated writes, in clause order. Installed beside a plain or
    /// relational custody entry only.
    written: Vec<qcore_schemas::relational_post::WrittenOnReturn>,
}

/// The parameter vocabulary: every scalar, every pointer, `fnptr` and
/// `va_list`.
fn parameter_abi_types() -> impl Iterator<Item = &'static str> {
    SCALAR_ABI_TYPES
        .iter()
        .copied()
        .chain(POINTER_ABI_TYPES.iter().copied())
        .chain(std::iter::once(FUNCTION_POINTER_ABI_TYPE))
        .chain(std::iter::once(VA_LIST_ABI_TYPE))
        .chain(std::iter::once(RECORD_ABI_TYPE))
        .chain(std::iter::once(SIMD_VECTOR_ABI_TYPE))
}

/// The result vocabulary: `unit` plus every parameter type except `va_list`,
/// which is a parameter type only.
fn result_abi_types() -> impl Iterator<Item = &'static str> {
    std::iter::once("unit").chain(parameter_abi_types().filter(|ty| *ty != VA_LIST_ABI_TYPE))
}

/// Load all selected modules atomically. No partial environment escapes on error.
pub fn load_resource_contract_files(paths: &[PathBuf]) -> Result<ResourceContracts, String> {
    load_resource_contract_sources(&read_resource_contract_files(paths)?)
}

/// Versioned selection of resource modules; paths are relative to the manifest.
///
/// **Schema 1** selects files: every entry is a path relative to the manifest.
///
/// **Schema 2** (card **CONTRACT-INHERIT-ADOPTION**) adds a required
/// `load_path` (a load-path manifest, relative to this one; see
/// [`crate::load_path_manifest`]) and admits a second kind of entry: a
/// `crate:module` reference, spelled exactly like an `#include` target, which
/// selects a module owned by a crate on that load path and is loaded through
/// [`load_published_resource_contracts`]'s elaboration and v1 agreement gate.
/// An entry is a reference when it contains `:`; a path entry may not. Path
/// entries resolve **identically** to schema 1: the same file, read the same
/// way, retained under the same key. So a schema-2 manifest whose entries are
/// all paths loads exactly the environment its schema-1 twin loads (test
/// `schema_two_path_entries_load_exactly_as_schema_one`). Everything is
/// total-or-reject: a stale or invalid load path, a malformed reference, a
/// module selected twice, or two declarations of one function refuse the
/// whole selection.
pub fn load_resource_contract_manifest(path: &Path) -> Result<ResourceContracts, String> {
    let source = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    load_resource_contract_manifest_text(path, &source)
}

/// [`load_resource_contract_manifest`] over manifest text already in hand
/// (card **W44-QUIRIN-AUDIT-PROVIDERS**): `path` names where the manifest
/// sits, and every relative entry resolves against its parent exactly as if
/// the text had been read from that file. A provider selection is lowered to
/// such a text and loaded here, so it and an equal hand-written manifest are
/// one load, not two implementations of it.
pub fn load_resource_contract_manifest_text(
    path: &Path,
    source: &str,
) -> Result<ResourceContracts, String> {
    load_resource_contract_manifest_text_stamped(
        path,
        source,
        &crate::contract_supersession::Unstamped,
    )
}

/// [`load_resource_contract_manifest`] with pin stamps (card
/// **CONTRACT-SUPERSESSION**).
pub fn load_resource_contract_manifest_stamped(
    path: &Path,
    stamps: &dyn crate::contract_supersession::DeclarationStamps,
) -> Result<ResourceContracts, String> {
    let source = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    load_resource_contract_manifest_text_stamped(path, &source, stamps)
}

/// [`load_resource_contract_manifest_text`] with pin stamps (card
/// **CONTRACT-SUPERSESSION**): the audit passes the stamps of its locks, so a
/// function two selected modules declare is decided by them.
pub fn load_resource_contract_manifest_text_stamped(
    path: &Path,
    source: &str,
    stamps: &dyn crate::contract_supersession::DeclarationStamps,
) -> Result<ResourceContracts, String> {
    load_stamped_manifest(path, source, stamps, None)
}

/// A validated catalog for one batch of view probes. This API only checks
/// selections. Production loads and certificate replay still read from disk.
pub struct ResourceViewProbe {
    path: PathBuf,
    digest: String,
    catalog: crate::load_path_manifest::LoadPathManifest,
}

impl ResourceViewProbe {
    /// # Errors
    /// Refuses an unreadable or invalid catalog.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
            digest: qcore_schemas::sha256_hex(&bytes),
            catalog: crate::load_path_manifest::load_contract_load_path_manifest(path)?,
        })
    }

    #[must_use]
    pub fn catalog(&self) -> &crate::load_path_manifest::LoadPathManifest {
        &self.catalog
    }

    #[must_use]
    pub fn digest(&self) -> &str {
        &self.digest
    }

    /// # Errors
    /// Refuses a selection on another catalog or a loader error.
    pub fn check_selection(
        &self,
        path: &Path,
        source: &str,
        stamps: &dyn crate::contract_supersession::DeclarationStamps,
    ) -> Result<(), String> {
        load_stamped_manifest(path, source, stamps, Some(self)).map(drop)
    }

    /// Check the original file and the expanded inputs before publishing.
    ///
    /// # Errors
    /// Refuses any drift visible on reread, including included contracts.
    pub fn check_current(&self) -> Result<(), String> {
        let current = Self::open(&self.path)?;
        if self.digest != current.digest || self.catalog != current.catalog {
            return Err(format!(
                "{} changed during the view probe",
                self.path.display()
            ));
        }
        Ok(())
    }
}

fn load_stamped_manifest(
    path: &Path,
    source: &str,
    stamps: &dyn crate::contract_supersession::DeclarationStamps,
    probe: Option<&ResourceViewProbe>,
) -> Result<ResourceContracts, String> {
    let manifest = parse_resource_contract_manifest(path, source)?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let mut paths = Vec::new();
    let mut references = Vec::new();
    for entry in &manifest.modules {
        if manifest.schema_version == 2 && entry.contains(':') {
            references.push(
                published_module_reference(entry)
                    .map_err(|e| format!("{}: {e}", path.display()))?,
            );
        } else {
            paths.push(manifest_relative(parent, entry)?);
        }
    }
    let Some(load_path) = manifest.load_path else {
        if probe.is_some() {
            return Err("a view probe requires a load path".into());
        }
        return load_resource_contract_sources_stamped(
            &read_resource_contract_files(&paths)?,
            stamps,
        );
    };
    let load_path = manifest_relative(parent, &load_path)?;
    // Validated even when every entry is a path: a schema-2 manifest names a
    // load path, so a stale one is refused rather than ignored.
    let loaded;
    let load_path = if let Some(probe) = probe {
        if load_path != probe.path {
            return Err("selection names a different load path from the view probe".into());
        }
        probe.catalog()
    } else {
        loaded = crate::load_path_manifest::load_contract_load_path_manifest(&load_path)?;
        &loaded
    };
    if probe.is_none() && load_path.load_path.requires_audit {
        return Err(USER_AUDIT_REQUIRED.into());
    }
    let path_sources = read_resource_contract_files(&paths)?;
    if references.is_empty() {
        return load_resource_contract_sources_stamped(&path_sources, stamps);
    }
    load_selection(&load_path.load_path, path_sources, &references, stamps)
}

/// A resource-contract manifest as [`load_resource_contract_manifest_text`]
/// reads it: schema 1 names no load path, schema 2 names one.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ResourceContractManifest {
    schema_version: u32,
    #[serde(default)]
    load_path: Option<String>,
    modules: Vec<String>,
}

fn parse_resource_contract_manifest(
    path: &Path,
    source: &str,
) -> Result<ResourceContractManifest, String> {
    let manifest: ResourceContractManifest =
        serde_json::from_str(source).map_err(|e| format!("{}: {e}", path.display()))?;
    let supported = match manifest.schema_version {
        1 => manifest.load_path.is_none(),
        2 => manifest.load_path.is_some(),
        _ => false,
    };
    if !supported || manifest.modules.is_empty() {
        return Err(format!(
            "{}: unsupported version or empty module selection",
            path.display()
        ));
    }
    Ok(manifest)
}

/// A manifest entry resolved against the manifest's directory: relative,
/// without traversal.
fn manifest_relative(parent: &Path, entry: &str) -> Result<PathBuf, String> {
    let module = Path::new(entry);
    if entry.is_empty()
        || module
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err("contract module paths must be relative without traversal".to_owned());
    }
    Ok(parent.join(module))
}

/// The load path a resource-contract manifest names, loaded exactly as
/// [`load_resource_contract_manifest_text`] loads it; `None` for a schema-1
/// manifest. Card **CONFIGURED-ROUTE-PLUGIN-BINDINGS**: a route reads the
/// load path's user extension (its checker bindings among them) from here,
/// so a manifest naming a user load path either runs those bindings or is
/// refused, never loaded without them.
///
/// # Errors
///
/// Every error the loader reports for the manifest or its load path.
pub fn resource_contract_manifest_load_path(
    path: &Path,
    source: &str,
) -> Result<Option<crate::load_path_manifest::LoadPathManifest>, String> {
    let manifest = parse_resource_contract_manifest(path, source)?;
    let Some(load_path) = manifest.load_path else {
        return Ok(None);
    };
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let load_path = manifest_relative(parent, &load_path)?;
    Ok(Some(
        crate::load_path_manifest::load_contract_load_path_manifest(&load_path)?,
    ))
}

/// Parse a manifest's `crate:module` entry, with the `#include` target's
/// admitted spelling (card **CONTRACT-INHERIT-ADOPTION**).
fn published_module_reference(entry: &str) -> Result<PublishedModuleRef, String> {
    use qcore_frontend::contract_inclusion::{
        valid_contract_crate_name, valid_contract_module_path,
    };
    match entry.split_once(':') {
        Some((crate_name, module))
            if valid_contract_crate_name(crate_name) && valid_contract_module_path(module) =>
        {
            Ok(PublishedModuleRef::new(crate_name, module))
        }
        _ => Err(format!(
            "`{entry}` is not a `crate:module` reference (a lowercase crate name, `:`, and a \
             relative `[a-z0-9_/-]+.qcore` module path)"
        )),
    }
}

/// Read selected files into the snapshot [`load_resource_contract_files`]
/// loads, keyed by the path as spelled.
fn read_resource_contract_files(paths: &[PathBuf]) -> Result<BTreeMap<String, String>, String> {
    let names = paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    crate::extension_compatibility::reject_alias_collisions(names.iter().map(String::as_str))?;
    let mut sources = BTreeMap::new();
    for path in paths {
        let name = path.to_string_lossy().into_owned();
        let source =
            fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        if sources.insert(name.clone(), source).is_some() {
            return Err(format!("duplicate contract input {name}"));
        }
    }
    Ok(sources)
}

/// Load an immutable source snapshot, also used for certificate replay.
///
/// Card **CONTRACT-SUPERSESSION** (contract spec §C06.6): a function declared
/// by more than one module is no longer refused. With no stamps every such
/// function is withheld as a contract conflict
/// ([`crate::contract_supersession`]); an audit passes the stamps of its
/// locks through [`load_resource_contract_sources_stamped`].
pub fn load_resource_contract_sources(
    sources: &BTreeMap<String, String>,
) -> Result<ResourceContracts, String> {
    load_resource_contract_sources_stamped(sources, &crate::contract_supersession::Unstamped)
}

/// [`load_resource_contract_sources`] with the pin stamps of the selected
/// declarations (card **CONTRACT-SUPERSESSION**). A snapshot in which no
/// function is declared twice loads exactly as before, without reading a
/// stamp. Otherwise the duplicates are decided from `stamps`
/// ([`crate::contract_supersession::supersede_sources`]), the retained
/// sources are the transformed ones, and the environment records every
/// superseded and every conflicted declaration.
pub fn load_resource_contract_sources_stamped(
    sources: &BTreeMap<String, String>,
    stamps: &dyn crate::contract_supersession::DeclarationStamps,
) -> Result<ResourceContracts, String> {
    match load_resource_contract_sources_strict(sources)? {
        Ok(contracts) => Ok(contracts),
        Err(_) => {
            let supersession = crate::contract_supersession::supersede_sources(sources, stamps)?;
            // Every selected module may lose its every declaration (one
            // conflicted function declared alone in each): the environment
            // is then empty but for the record.
            let mut contracts = if supersession.sources.is_empty() {
                ResourceContracts::default()
            } else {
                load_resource_contract_sources_strict(&supersession.sources)?.map_err(
                    |context| format!("{context}: duplicate function contract after supersession"),
                )?
            };
            contracts.set_supersession(supersession.superseded, supersession.conflicts);
            Ok(contracts)
        }
    }
}

/// Load a contract source snapshot, unioning compatible same-named plain
/// custody declarations across distinct modules via
/// [`qcore_schemas::contract::ResourceFunctionContract::try_union`]
/// (paired with `QCore.ContractUnion`).
///
/// * Two declarations for the same function name in **distinct** modules that
///   agree on primary custody (`parameters`, `result`, `parameter_kinds`,
///   `result_kind`) and have compatible orthogonal facets (`written`,
///   `confined_writes`, `failure_uses`, `field_unchanged`,
///   `event_registrations`, `member_slot_outs`, `ptr_nullness_handoffs`,
///   `simd_align_bytes`, `container_effects`, `counted_users`, `link_members`,
///   `link_preconditions`, `interior_limited`) are integrated into a single
///   unified [`ResourceFunctionContract`].
/// * Any disagreement on primary custody mode/kind or contradiction on an
///   orthogonal facet fails closed with an error.
/// * Two declarations for the same function name in the **same** module are
///   still rejected as malformed.
pub fn load_resource_contract_sources_unioned(
    sources: &BTreeMap<String, String>,
) -> Result<ResourceContracts, String> {
    if sources.is_empty() {
        return Err("no resource contract inputs selected".into());
    }
    crate::extension_compatibility::reject_alias_collisions(sources.keys().map(String::as_str))?;
    let mut contracts = ResourceContracts::default();
    let mut pending = BTreeMap::new();
    let mut revisions = BTreeMap::new();
    let mut library_versions = BTreeMap::new();
    let mut contract_dependencies: BTreeMap<String, Vec<_>> = BTreeMap::new();
    let mut written_on_return: BTreeMap<String, Vec<_>> = BTreeMap::new();

    for (path, source) in sources {
        reject_retired_premise_directive(path, source)?;
        reject_unresolved_inclusion(path, source)?;
        let parsed = parse_source_program(source).map_err(|e| format!("{path}: {e}"))?;
        qcore_frontend::source_extension::validate_source_extension(path, parsed.mode)
            .map_err(|error| format!("{path}: {error}"))?;
        if parsed.mode != SourceModuleMode::Contract || parsed.declarations.is_empty() {
            return Err(format!("{path}: expected a nonempty module contract"));
        }
        let aliases = handoff::module_aliases(&parsed).map_err(|e| format!("{path}: {e}"))?;
        let mut seen_in_module = BTreeSet::new();
        for declaration in parsed.declarations {
            let decl = &declaration.value;
            let context = format!("{path}: {} at byte {}", decl.name, declaration.span.start);
            let scope = platform_scope_of(decl);
            if !seen_in_module.insert((decl.name.clone(), scope.canonical())) {
                return Err(format!(
                    "{context}: `{}` is declared twice in one module: duplicate function contract",
                    decl.name
                ));
            }
            if pending.contains_key(&decl.name)
                || contracts.relational().contains_key(&decl.name)
                || contracts.retaining().contains_key(&decl.name)
                || contracts.guarded_retaining().contains_key(&decl.name)
                || contracts
                    .owned_unless_declarations()
                    .contains_key(&decl.name)
            {
                return Err(format!(
                    "{context}: cannot union `{}` with non-plain custody declaration",
                    decl.name
                ));
            }
            let loaded = load_function_in(decl, &aliases).map_err(|e| format!("{context}: {e}"))?;
            if !scope.is_unrestricted() {
                // Card PLATFORM-ONLY-DECLARATION-SCOPE: never an entry of a
                // table every target reads.
                let declaration = platform_declaration(loaded, scope, &context)?;
                let siblings = contracts.platform_functions().get(&decl.name);
                let siblings = siblings.map_or(&[][..], Vec::as_slice);
                let plain = declaration.is_plain() && siblings.iter().all(|v| v.is_plain());
                let beside = contracts.functions().contains_key(&decl.name) || !siblings.is_empty();
                if beside && !plain {
                    return Err(format!(
                        "{context}: cannot union `{}` with non-plain custody declaration",
                        decl.name
                    ));
                }
                let same = declaration.scope.canonical();
                if let Some(sibling) = siblings.iter().find(|v| v.scope.canonical() == same) {
                    if sibling.revision != declaration.revision
                        || sibling.written != declaration.written
                    {
                        return Err(format!(
                            "{context}: cannot union `{}`: its declarations for one platform \
                             differ in revision mode or return-correlated writes",
                            decl.name
                        ));
                    }
                    contracts
                        .union_platform_contract(&decl.name, &same, &declaration.contract)
                        .map_err(|conflict| {
                            format!(
                                "{context}: cannot union function contract `{}`: {conflict}",
                                decl.name
                            )
                        })?;
                    continue;
                }
                if siblings.iter().any(|v| v.scope.overlaps(&same)) {
                    return Err(format!(
                        "{context}: overlapping platform scopes for `{}` cannot union",
                        decl.name
                    ));
                }
                contracts.insert_platform_contract(&decl.name, declaration);
                continue;
            }
            let is_plain = loaded.ffi.is_none()
                && loaded.relational.is_none()
                && loaded.owned_unless.is_none()
                && loaded.retaining.is_none()
                && loaded.review.is_empty();
            if !is_plain
                && (contracts.functions().contains_key(&decl.name)
                    || contracts.platform_functions().contains_key(&decl.name))
                || contracts
                    .platform_functions()
                    .get(&decl.name)
                    .is_some_and(|siblings| siblings.iter().any(|v| !v.is_plain()))
            {
                return Err(format!(
                    "{context}: cannot union `{}` with non-plain custody declaration",
                    decl.name
                ));
            }
            if contracts.functions().contains_key(&decl.name) {
                contracts
                    .union_contract(&decl.name, loaded.contract)
                    .map_err(|conflict| {
                        format!(
                            "{context}: cannot union function contract `{}`: {conflict}",
                            decl.name
                        )
                    })?;
                if !loaded.written.is_empty() {
                    let entry = written_on_return.entry(decl.name.clone()).or_default();
                    for w in loaded.written {
                        if !entry.contains(&w) {
                            entry.push(w);
                        }
                    }
                }
                if !loaded.contract_dependencies.is_empty() {
                    let entry = contract_dependencies.entry(decl.name.clone()).or_default();
                    for written in &loaded.contract_dependencies {
                        let dep = written.of("", &decl.name, path);
                        if !entry.contains(&dep) {
                            entry.push(dep);
                        }
                    }
                }
                continue;
            }
            if let Some(ref revision) = loaded.revision {
                revisions.insert(decl.name.clone(), revision.clone());
            }
            if let Some(ref range) = loaded.library_version {
                library_versions.insert(decl.name.clone(), range.clone());
            }
            if !loaded.contract_dependencies.is_empty() {
                contract_dependencies.insert(
                    decl.name.clone(),
                    loaded
                        .contract_dependencies
                        .iter()
                        .map(|written| written.of("", &decl.name, path))
                        .collect::<Vec<_>>(),
                );
            }
            if loaded.ffi.is_some() {
                // Withheld as in `load_resource_contract_sources_strict`.
            } else if let Some(relational) = loaded.relational {
                contracts.insert_relational(&decl.name, relational);
                if !loaded.written.is_empty() {
                    written_on_return.insert(decl.name.clone(), loaded.written);
                }
            } else if let Some(quant_variant) = loaded.quant_variant {
                contracts.insert_quant_variant(&decl.name, quant_variant);
            } else if let Some(owned_unless) = loaded.owned_unless {
                contracts.insert_owned_unless(&decl.name, owned_unless);
            } else if let Some(retaining) = loaded.retaining {
                contracts.insert_retaining(&decl.name, retaining);
                if !loaded.written.is_empty() {
                    written_on_return.insert(decl.name.clone(), loaded.written);
                }
            } else if loaded.review.is_empty() {
                contracts.insert_contract(&decl.name, loaded.contract);
                if !loaded.written.is_empty() {
                    written_on_return.insert(decl.name.clone(), loaded.written);
                }
            } else {
                pending.insert(
                    decl.name.clone(),
                    PendingHumanReview {
                        trust: ContractTrust::PendingHumanReview,
                        module: path.clone(),
                        contract: loaded.contract,
                        deferrals: loaded.review,
                    },
                );
            }
        }
    }

    for (name, written) in written_on_return {
        contracts.insert_written_on_return(&name, written);
    }
    contracts.set_source_assumptions(sources.clone());
    contracts.set_pending_review(pending);
    contracts.set_declared_revisions(revisions);
    contracts.set_library_versions(library_versions);
    contracts.set_contract_dependencies(contract_dependencies);
    Ok(contracts)
}

/// The loader proper: `Ok(Err(CONTEXT))` when a function is declared twice
/// (the first repeated declaration's context), so the caller decides it.
fn load_resource_contract_sources_strict(
    sources: &BTreeMap<String, String>,
) -> Result<Result<ResourceContracts, String>, String> {
    if sources.is_empty() {
        return Err("no resource contract inputs selected".into());
    }
    crate::extension_compatibility::reject_alias_collisions(sources.keys().map(String::as_str))?;
    let mut contracts = ResourceContracts::default();
    let mut pending = BTreeMap::new();
    // Card W45-CONTRACT-REVISION-MODE: the markers of every declaration that
    // carries one, pending declarations included.
    let mut revisions = BTreeMap::new();
    // Card OPENSSL-PROVIDER-PLUGIN: the library version range of every
    // declaration that states one, pending declarations included.
    let mut library_versions = BTreeMap::new();
    // Card QUIRIN-AUDIT-CONNECT: the declared contract dependencies of every
    // declaration that states one, pending declarations included.
    let mut contract_dependencies: BTreeMap<String, Vec<_>> = BTreeMap::new();
    // Card ONIGMO-REGION-FREE-ARRAYS-ARM: track plain unrestricted
    // literal-argument declarations per function so a second pairwise-disjoint
    // arm in the same module promotes the function into `literal_arms`.
    struct LiteralArmMeta {
        module: String,
        abi: DeclaredAbiSignature,
        revision: Option<qcore_schemas::contract_revision::DeclaredRevision>,
        library_version: Option<qcore_schemas::library_version::LibraryVersionBound>,
        dependencies: Vec<qcore_schemas::connect::DeclaredDependency>,
        arms: Vec<qcore_schemas::contract::LiteralArmContract>,
        raw_premises: Vec<Vec<DeclaredLiteralArgument>>,
    }
    let mut literal_arm_meta: BTreeMap<String, LiteralArmMeta> = BTreeMap::new();
    for (path, source) in sources {
        reject_retired_premise_directive(path, source)?;
        reject_unresolved_inclusion(path, source)?;
        let parsed = parse_source_program(source).map_err(|e| format!("{path}: {e}"))?;
        qcore_frontend::source_extension::validate_source_extension(path, parsed.mode)
            .map_err(|error| format!("{path}: {error}"))?;
        if parsed.mode != SourceModuleMode::Contract || parsed.declarations.is_empty() {
            return Err(format!("{path}: expected a nonempty module contract"));
        }
        if let Some(warning) =
            qcore_frontend::source_extension::legacy_source_warning(path, parsed.mode)
        {
            eprintln!("{warning}");
        }
        // Card SUPPLIED-OWNED-RETURN-CODE-HANDOFF: the module's aliases,
        // module-local, each colliding with no keyword or binder.
        let aliases = handoff::module_aliases(&parsed).map_err(|e| format!("{path}: {e}"))?;
        for declaration in parsed.declarations {
            let decl = &declaration.value;
            let context = format!("{path}: {} at byte {}", decl.name, declaration.span.start);
            let scope = platform_scope_of(decl);
            // Card VERDICT-CONTRACT-DEPENDENCIES: a duplicate check of the
            // loader is not a consultation, so it reads the maps directly.
            if pending.contains_key(&decl.name)
                || contracts.relational().contains_key(&decl.name)
                || contracts.retaining().contains_key(&decl.name)
                || contracts.guarded_retaining().contains_key(&decl.name)
                || contracts
                    .owned_unless_declarations()
                    .contains_key(&decl.name)
            {
                return Ok(Err(context));
            }
            if contracts.functions().contains_key(&decl.name) && scope.is_unrestricted() {
                let loaded =
                    load_function_in(decl, &aliases).map_err(|e| format!("{context}: {e}"))?;
                let Some(meta) = literal_arm_meta.get_mut(&decl.name) else {
                    return Ok(Err(context));
                };
                if !is_compatible_literal_arm(
                    path,
                    &loaded,
                    &meta.module,
                    &meta.abi,
                    &meta.revision,
                    &meta.library_version,
                    &meta.dependencies,
                    &meta.raw_premises,
                ) {
                    return Ok(Err(context));
                }
                meta.raw_premises.push(loaded.literal_arguments.clone());
                meta.arms.push(to_literal_arm_contract(
                    &loaded.literal_arguments,
                    loaded.contract,
                ));
                contracts.insert_literal_arms(&decl.name, meta.arms.clone());
                continue;
            }
            if contracts.literal_arms().contains_key(&decl.name) && scope.is_unrestricted() {
                let loaded =
                    load_function_in(decl, &aliases).map_err(|e| format!("{context}: {e}"))?;
                let Some(meta) = literal_arm_meta.get_mut(&decl.name) else {
                    return Ok(Err(context));
                };
                if !is_compatible_literal_arm(
                    path,
                    &loaded,
                    &meta.module,
                    &meta.abi,
                    &meta.revision,
                    &meta.library_version,
                    &meta.dependencies,
                    &meta.raw_premises,
                ) {
                    return Ok(Err(context));
                }
                meta.raw_premises.push(loaded.literal_arguments.clone());
                meta.arms.push(to_literal_arm_contract(
                    &loaded.literal_arguments,
                    loaded.contract,
                ));
                contracts.insert_literal_arms(&decl.name, meta.arms.clone());
                continue;
            }
            let loaded = load_function_in(decl, &aliases).map_err(|e| format!("{context}: {e}"))?;
            let siblings = contracts.platform_functions().get(&decl.name);
            let siblings = siblings.map_or(&[][..], Vec::as_slice);
            let siblings_plain = siblings.iter().all(|sibling| sibling.is_plain());
            if !scope.is_unrestricted() {
                // Card PLATFORM-ONLY-DECLARATION-SCOPE: a scoped declaration
                // is recorded with its scope whether or not the function has
                // a default one, and stands in no table until a target its
                // scope admits is known. Disjoint scopes coexist in either
                // loading order; overlapping ones are duplicates.
                let declaration = platform_declaration(loaded, scope, &context)?;
                let beside = contracts.functions().contains_key(&decl.name) || !siblings.is_empty();
                if beside && !declaration.written.is_empty() {
                    return Err(sibling_statement_refused(&context));
                }
                if beside && !(declaration.is_plain() && siblings_plain)
                    || siblings
                        .iter()
                        .any(|sibling| sibling.scope.overlaps(&declaration.scope))
                {
                    return Ok(Err(context));
                }
                contracts.insert_platform_contract(&decl.name, declaration);
                continue;
            }
            if !siblings.is_empty() {
                // Card CONTRACT-PIN-PER-PLATFORM: these three tables hold one
                // entry per name and are read whatever the target.
                if loaded.library_version.is_some()
                    || !loaded.contract_dependencies.is_empty()
                    || !loaded.written.is_empty()
                {
                    return Err(sibling_statement_refused(&context));
                }
                let is_plain = loaded.ffi.is_none()
                    && loaded.relational.is_none()
                    && loaded.owned_unless.is_none()
                    && loaded.retaining.is_none()
                    && loaded.review.is_empty();
                if !is_plain || !siblings_plain {
                    return Ok(Err(context));
                }
            }
            if let Some(ref revision) = loaded.revision {
                revisions.insert(decl.name.clone(), revision.clone());
            }
            if let Some(ref range) = loaded.library_version {
                library_versions.insert(decl.name.clone(), range.clone());
            }
            if !loaded.contract_dependencies.is_empty() {
                contract_dependencies.insert(
                    decl.name.clone(),
                    loaded
                        .contract_dependencies
                        .iter()
                        .map(|written| written.of("", &decl.name, path))
                        .collect::<Vec<_>>(),
                );
            }
            // Card W45-CONTRACT-DEFERRED-REVIEW: a declaration carrying a
            // review marker is validated in full above and then withheld. It
            // is never an entry of the function map, so a consumer that knows
            // nothing of the marker sees an uncontracted callee.
            if loaded.ffi.is_some() {
                // Card W48-QR-C-STRUCT-IMPORT: a `#c_ffi` declaration is
                // validated in full above and withheld, like a pending review:
                // it is never an entry of the function map, so every consumer
                // but `source.ffi.v1` (which rederives it through
                // `ffi_declarations`) sees an uncontracted callee.
            } else if let Some(relational) = loaded.relational {
                // Card CG23-RELATIONAL-POSTCONDITIONS: never an entry of the
                // function map; a consumer that knows nothing of return-code
                // dispositions sees an uncontracted callee.
                contracts.insert_relational(&decl.name, relational);
                // Card OUT-PARAM-ON-RETURN-INIT: beside its custody entry.
                contracts.insert_written_on_return(&decl.name, loaded.written);
            } else if let Some(quant_variant) = loaded.quant_variant {
                // §C04.13.2a: never an entry of the function map; unaware
                // consumers see an uncontracted callee.
                contracts.insert_quant_variant(&decl.name, quant_variant);
            } else if let Some(owned_unless) = loaded.owned_unless {
                // Card R130-CFL-ARENA-EXT (§C04.3.7): never an entry of the
                // function map; a consumer that knows nothing of the mode
                // sees an uncontracted callee.
                contracts.insert_owned_unless(&decl.name, owned_unless);
            } else if let Some(retaining) = loaded.retaining {
                // Card CALLEE-RETENTION-CLASS1: never an entry of the function
                // map; a consumer that knows nothing of retention sees an
                // uncontracted callee, so a retained pointer is never read as
                // borrowed and forgotten.
                contracts.insert_retaining(&decl.name, retaining);
                // Card OUT-PARAM-ON-RETURN-INIT: beside its custody entry.
                contracts.insert_written_on_return(&decl.name, loaded.written);
            } else if loaded.review.is_empty() {
                if !loaded.literal_arguments.is_empty()
                    && loaded.written.is_empty()
                    && siblings.is_empty()
                {
                    let deps = loaded
                        .contract_dependencies
                        .iter()
                        .map(|written| written.of("", &decl.name, path))
                        .collect::<Vec<_>>();
                    literal_arm_meta.insert(
                        decl.name.clone(),
                        LiteralArmMeta {
                            module: path.clone(),
                            abi: loaded.abi.clone(),
                            revision: loaded.revision.clone(),
                            library_version: loaded.library_version.clone(),
                            dependencies: deps,
                            arms: vec![to_literal_arm_contract(
                                &loaded.literal_arguments,
                                loaded.contract.clone(),
                            )],
                            raw_premises: vec![loaded.literal_arguments.clone()],
                        },
                    );
                }
                contracts.insert_contract(&decl.name, loaded.contract);
                // Card OUT-PARAM-ON-RETURN-INIT: beside its custody entry.
                contracts.insert_written_on_return(&decl.name, loaded.written);
            } else {
                pending.insert(
                    decl.name.clone(),
                    PendingHumanReview {
                        trust: ContractTrust::PendingHumanReview,
                        module: path.clone(),
                        contract: loaded.contract,
                        deferrals: loaded.review,
                    },
                );
            }
        }
    }
    contracts.set_source_assumptions(sources.clone());
    contracts.set_pending_review(pending);
    contracts.set_declared_revisions(revisions);
    contracts.set_library_versions(library_versions);
    contracts.set_contract_dependencies(contract_dependencies);
    Ok(Ok(contracts))
}

fn sibling_statement_refused(context: &str) -> String {
    format!(
        "{context}: a function with `[[quant #platform ...]]` declarations may state a library \
         version range, a linkage dependency or a return-correlated write only in a default \
         declaration loaded first"
    )
}

/// Card PLATFORM-ONLY-DECLARATION-SCOPE: `loaded`, stated under `scope`, as
/// the platform-scoped declaration the environment records.
///
/// # Errors
///
/// Refuses a declaration stating what is read whatever the target: a library
/// version range, a linkage dependency, a review marker, an owned-unless
/// result or a `#c_ffi` import. Recording one would put it in force where its
/// scope does not apply.
fn platform_declaration(
    loaded: LoadedDeclaration,
    scope: qcore_schemas::contract::PlatformScope,
    context: &str,
) -> Result<qcore_schemas::contract::PlatformScopedContract, String> {
    if loaded.library_version.is_some() || !loaded.contract_dependencies.is_empty() {
        return Err(sibling_statement_refused(context));
    }
    if !loaded.review.is_empty() || loaded.owned_unless.is_some() || loaded.ffi.is_some() {
        return Err(format!(
            "{context}: a `[[quant #platform ...]]` declaration may not carry a review marker, \
             an owned-unless result or a `#c_ffi` marker: their tables hold no platform scope"
        ));
    }
    // The run-wide folds of members, stated results and descriptor cells read
    // the environment before any target is chosen.
    if loaded.retaining.as_ref().is_some_and(|retaining| {
        !retaining.callbacks.is_empty()
            || !retaining.constructed.is_empty()
            || retaining.descriptor_cells != Default::default()
    }) {
        return Err(format!(
            "{context}: a `[[quant #platform ...]]` declaration may not state a callback, a \
             constructed result or a descriptor cell: a run-wide fold reads them without a target"
        ));
    }
    let contract = if let Some(relational) = &loaded.relational {
        (relational.classes.first())
            .map(|class| class.contract.clone())
            .ok_or_else(|| format!("{context}: no return-code class"))?
    } else if let Some(retaining) = &loaded.retaining {
        retaining.contract.clone()
    } else {
        loaded.contract
    };
    let mut declaration =
        qcore_schemas::contract::PlatformScopedContract::plain(scope, contract, loaded.revision);
    declaration.relational = loaded.relational;
    declaration.retaining = loaded.retaining;
    declaration.written = loaded.written;
    Ok(declaration)
}

/// Card **GATEWAY-ANALYSIS-PATH-OPTIMIZATION**: one declared module text as
/// the environment readers below read it: the same rejections, the same
/// parse, the same mode check and every declaration's [`load_function`]
/// result, in source order, up to and including the first declaration that
/// fails to load (a reader stops there).
///
/// Each reader used to re-parse and re-lex every declared module of the
/// environment on every call, and the gateway asks them per CFG build: the
/// measured arbiter spent 43 % of its worker time there. The reading is a
/// pure function of the (path, text) pair -- every step above reads only
/// them -- so it is computed once per pair and shared; each reader's own
/// decisions (which field it collects, its duplicate check) and every error
/// string, in the order a reader meets them, are unchanged.
struct ModuleReading {
    declarations: Vec<DeclarationReading>,
}

/// The `[[quant #platform ...]]` scope a declaration states; unrestricted when
/// it states none. The inventory locks record it (`platform_scope`).
pub fn platform_scope_of(
    decl: &qcore_frontend::frontend::SourceDeclaration,
) -> qcore_schemas::contract::PlatformScope {
    use qcore_frontend::frontend::SourcePlatform;
    use qcore_schemas::contract::{ContractPlatform, PlatformScope};
    PlatformScope {
        platforms: decl
            .platforms
            .iter()
            .map(|p| match p {
                SourcePlatform::Nt => ContractPlatform::Nt,
                SourcePlatform::Linux => ContractPlatform::Linux,
                SourcePlatform::Darwin => ContractPlatform::Darwin,
                SourcePlatform::FreeBsd => ContractPlatform::FreeBsd,
                SourcePlatform::Lp64 => ContractPlatform::Lp64,
                SourcePlatform::Llp64 => ContractPlatform::Llp64,
            })
            .collect(),
        negated: decl.platform_negated,
    }
}

struct DeclarationReading {
    name: String,
    /// `PATH: NAME at byte N`, the prefix of every error about it.
    context: String,
    scope: qcore_schemas::contract::PlatformScope,
    loaded: Result<LoadedDeclaration, String>,
}

/// Readings by path, then by exact text. Bounded: past
/// [`READING_CAPACITY`] texts a reading is computed and not kept.
type ModuleReadings =
    BTreeMap<String, Vec<(String, std::sync::Arc<Result<ModuleReading, String>>)>>;

static MODULE_READINGS: std::sync::Mutex<ModuleReadings> = std::sync::Mutex::new(BTreeMap::new());

const READING_CAPACITY: usize = 4096;

fn read_module(path: &str, source: &str) -> Result<ModuleReading, String> {
    reject_retired_premise_directive(path, source)?;
    reject_unresolved_inclusion(path, source)?;
    let parsed = parse_source_program(source).map_err(|e| format!("{path}: {e}"))?;
    if parsed.mode != SourceModuleMode::Contract || parsed.declarations.is_empty() {
        return Err(format!("{path}: expected a nonempty module contract"));
    }
    let aliases = handoff::module_aliases(&parsed).map_err(|e| format!("{path}: {e}"))?;
    let mut declarations = Vec::new();
    for declaration in parsed.declarations {
        let decl = &declaration.value;
        let scope = platform_scope_of(decl);
        let loaded = load_function_in(decl, &aliases);
        let failed = loaded.is_err();
        declarations.push(DeclarationReading {
            name: decl.name.clone(),
            context: format!("{path}: {} at byte {}", decl.name, declaration.span.start),
            scope,
            loaded,
        });
        if failed {
            break;
        }
    }
    Ok(ModuleReading { declarations })
}

fn module_reading(path: &str, source: &str) -> std::sync::Arc<Result<ModuleReading, String>> {
    let cached = |readings: &ModuleReadings| {
        readings.get(path).and_then(|texts| {
            texts
                .iter()
                .find(|(text, _)| text == source)
                .map(|(_, reading)| std::sync::Arc::clone(reading))
        })
    };
    if let Some(reading) = cached(&MODULE_READINGS.lock().unwrap_or_else(|e| e.into_inner())) {
        return reading;
    }
    let reading = std::sync::Arc::new(read_module(path, source));
    let mut readings = MODULE_READINGS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(raced) = cached(&readings) {
        return raced;
    }
    if readings.values().map(Vec::len).sum::<usize>() < READING_CAPACITY {
        readings
            .entry(path.to_owned())
            .or_default()
            .push((source.to_owned(), std::sync::Arc::clone(&reading)));
    }
    reading
}

/// Card PLATFORM-ONLY-DECLARATION-SCOPE: declared module texts and the target
/// they are read under. An environment brings the target it is specialised to,
/// and one that has none reads no platform-scoped declaration. Texts alone are
/// read whole: that is an inventory of what they declare, whatever the target,
/// and no statement of what is in force.
#[derive(Clone, Copy, Debug)]
pub struct DeclaredSources<'a> {
    sources: &'a BTreeMap<String, String>,
    reading: Reading<'a>,
}

#[derive(Clone, Copy, Debug)]
enum Reading<'a> {
    Inventory,
    InForce(Option<&'a str>),
}

impl<'a> From<&'a BTreeMap<String, String>> for DeclaredSources<'a> {
    fn from(sources: &'a BTreeMap<String, String>) -> Self {
        Self {
            sources,
            reading: Reading::Inventory,
        }
    }
}

impl<'a> From<&'a ResourceContracts> for DeclaredSources<'a> {
    fn from(contracts: &'a ResourceContracts) -> Self {
        Self {
            sources: contracts.source_assumptions(),
            reading: Reading::InForce(contracts.active_target()),
        }
    }
}

/// The platform scopes `sources` state, by function. A module that does not
/// read states none here: every reader refuses it.
fn platform_scopes(
    sources: &BTreeMap<String, String>,
) -> BTreeMap<String, Vec<qcore_schemas::contract::PlatformScope>> {
    let mut scopes = BTreeMap::<String, Vec<_>>::new();
    for (path, source) in sources {
        if let Ok(reading) = module_reading(path, source).as_ref() {
            for declaration in &reading.declarations {
                if !declaration.scope.is_unrestricted() {
                    scopes
                        .entry(declaration.name.clone())
                        .or_default()
                        .push(declaration.scope.clone());
                }
            }
        }
    }
    scopes
}

/// Whether the declaration of `name` stated under `scope` is the one that
/// applies under `target`: the unique scoped one matching it, else the
/// default; none where several match or the target is unknown. Without a
/// target a scoped declaration applies nowhere.
fn applies(
    scopes: &BTreeMap<String, Vec<qcore_schemas::contract::PlatformScope>>,
    name: &str,
    scope: &qcore_schemas::contract::PlatformScope,
    target: Option<&str>,
) -> bool {
    let Some(siblings) = scopes.get(name) else {
        return true;
    };
    let Some(triple) = target else {
        return scope.is_unrestricted();
    };
    if triple == ResourceContracts::UNKNOWN_TARGET {
        return false;
    }
    match siblings
        .iter()
        .filter(|sibling| sibling.matches_target_triple(triple))
        .count()
    {
        0 => scope.is_unrestricted(),
        1 => !scope.is_unrestricted() && scope.matches_target_triple(triple),
        _ => false,
    }
}

/// Visit every declaration of `sources` as the readers below did: module by
/// module in path order, a module's rejection first, then each declaration
/// in source order, a load failure ending the walk with `CONTEXT: ERROR`.
/// `visit` gets the name, the context and the loaded declaration, and may end
/// the walk with its own error.
///
/// Card PLATFORM-ONLY-DECLARATION-SCOPE: for an environment only the
/// declaration of a name that applies under its target is visited, as
/// [`ResourceContracts::specialize_for_target`] selects it. Without a target a
/// platform-scoped declaration applies nowhere. Every module is still read
/// whole, so a rejected one refuses as before.
fn each_loaded_declaration(
    DeclaredSources { sources, reading }: DeclaredSources<'_>,
    mut visit: impl FnMut(&str, &str, &LoadedDeclaration) -> Result<(), String>,
) -> Result<(), String> {
    let scopes = platform_scopes(sources);
    for (path, source) in sources {
        let module = module_reading(path, source);
        let module = module.as_ref().as_ref().map_err(Clone::clone)?;
        for declaration in &module.declarations {
            let loaded = declaration
                .loaded
                .as_ref()
                .map_err(|e| format!("{}: {e}", declaration.context))?;
            let visited = match reading {
                Reading::Inventory => true,
                Reading::InForce(target) => {
                    applies(&scopes, &declaration.name, &declaration.scope, target)
                }
            };
            if visited {
                visit(&declaration.name, &declaration.context, loaded)?;
            }
        }
    }
    Ok(())
}

/// The names declaring a `resource_variadic_data_tail()` in `sources`.
///
/// Derived from the same trusted texts [`load_resource_contract_sources`]
/// reads, and total-or-reject in the same way: a source set this loader would
/// reject yields an error here too, never a partial set.
pub fn variadic_data_tails<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeSet<String>, String> {
    let mut tails = BTreeSet::new();
    each_loaded_declaration(sources.into(), |name, _, loaded| {
        if loaded.variadic_data_tail {
            tails.insert(name.to_owned());
        }
        Ok(())
    })?;
    Ok(tails)
}

/// The names declaring a `resource_variadic_borrowed_tail()` in `sources`
/// (card **CG26-VARIADICS**): a subset of [`variadic_data_tails`], derived and
/// total-or-reject in the same way.
pub fn variadic_borrowed_tails<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeSet<String>, String> {
    let mut tails = BTreeSet::new();
    each_loaded_declaration(sources.into(), |name, _, loaded| {
        if loaded.variadic_borrowed_tail {
            tails.insert(name.to_owned());
        }
        Ok(())
    })?;
    Ok(tails)
}

/// The names declaring a `resource_no_return()` in `sources` (card
/// CG21-CALL-EXITS-AND-BOUNDARIES).
///
/// Derived from the same trusted texts [`load_resource_contract_sources`]
/// reads, and total-or-reject in the same way as [`variadic_data_tails`].
pub fn no_return_callees<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeSet<String>, String> {
    let mut callees = BTreeSet::new();
    each_loaded_declaration(sources.into(), |name, _, loaded| {
        if loaded.no_return {
            callees.insert(name.to_owned());
        }
        Ok(())
    })?;
    Ok(callees)
}

/// The names declaring a `resource_non_local_exit()` in `sources`.
///
/// Derived from the same trusted texts [`load_resource_contract_sources`]
/// reads, and total-or-reject in the same way as [`no_return_callees`].
pub fn non_local_exit_callees<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeSet<String>, String> {
    let mut callees = BTreeSet::new();
    each_loaded_declaration(sources.into(), |name, _, loaded| {
        if loaded.non_local_exit {
            callees.insert(name.to_owned());
        }
        Ok(())
    })?;
    Ok(callees)
}

/// The declared C ABI projections in `sources`, keyed by function name (card
/// **LOADER-ABI**).
///
/// Derived from the same trusted texts [`load_resource_contract_sources`]
/// reads, and total-or-reject in the same way: a source set this loader would
/// reject yields an error here too, never a partial map. A consumer must
/// therefore treat an error as a refusal of every comparison, never as an
/// empty map — an empty map compares nothing, which is the fail-open
/// direction.
pub fn declared_abi_signatures(
    sources: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, DeclaredAbiSignature>, String> {
    // Card PLATFORM-ONLY-DECLARATION-SCOPE: an inventory of the texts, not of
    // what is in force: every function is listed, by its default declaration
    // or, where it has none, its first platform-scoped one.
    let mut signatures = declared_abi_signatures_for_target(sources, None)?;
    for (path, source) in sources {
        if let Ok(module) = module_reading(path, source).as_ref() {
            for declaration in &module.declarations {
                if let Ok(loaded) = &declaration.loaded {
                    signatures
                        .entry(declaration.name.clone())
                        .or_insert_with(|| loaded.abi.clone());
                }
            }
        }
    }
    Ok(signatures)
}

/// Target-aware variant of [`declared_abi_signatures`]: the declared ABI
/// signature of the declaration that applies under `target` (as
/// [`ResourceContracts::specialize_for_target`] selects it); without a target
/// a platform-scoped declaration states none. Overlapping scopes and two
/// default declarations still fail closed as duplicates.
pub fn declared_abi_signatures_for_target(
    sources: &BTreeMap<String, String>,
    target: Option<&str>,
) -> Result<BTreeMap<String, DeclaredAbiSignature>, String> {
    let scopes = platform_scopes(sources);
    let mut seen = DeclaredScopes::default();
    let mut signatures: BTreeMap<String, DeclaredAbiSignature> = BTreeMap::new();
    let mut arm_records: BTreeMap<
        String,
        (
            String,
            DeclaredAbiSignature,
            Vec<Vec<DeclaredLiteralArgument>>,
        ),
    > = BTreeMap::new();
    for (path, source) in sources {
        let reading = module_reading(path, source);
        let reading = reading.as_ref().as_ref().map_err(Clone::clone)?;
        for declaration in &reading.declarations {
            let loaded = declaration
                .loaded
                .as_ref()
                .map_err(|e| format!("{}: {e}", declaration.context))?;
            let (name, scope) = (&declaration.name, &declaration.scope);
            if scope.is_unrestricted()
                && !loaded.literal_arguments.is_empty()
                && let Some((mod_path, prev_abi, prev_arms)) = arm_records.get_mut(name)
                && mod_path == path
                && *prev_abi == loaded.abi
                && prev_arms
                    .iter()
                    .all(|other| literal_premises_disjoint(other, &loaded.literal_arguments))
            {
                prev_arms.push(loaded.literal_arguments.clone());
                continue;
            }
            if !seen.admit(name, scope) {
                return Err(format!(
                    "{}: duplicate function contract",
                    declaration.context
                ));
            }
            if scope.is_unrestricted() && !loaded.literal_arguments.is_empty() {
                arm_records.insert(
                    name.clone(),
                    (
                        path.clone(),
                        loaded.abi.clone(),
                        vec![loaded.literal_arguments.clone()],
                    ),
                );
            }
            if applies(&scopes, name, scope, target) {
                signatures.insert(name.clone(), loaded.abi.clone());
            }
        }
    }
    Ok(signatures)
}

/// Every declared ABI signature in `sources`, keyed by its
/// [`qcore_schemas::contract::DeclarationKey`] (function name plus platform
/// scope).
///
/// Used by `quirin-audit pin` (card `PIN-RECORDS-ABI-DISAGREEING-DECLARATION`)
/// to compare each pinned declaration — including platform-scoped overrides —
/// against the C prototype(s) at the reviewed revision.
///
/// # Errors
///
/// Returns an error if any retained module cannot be parsed or declares
/// duplicate/overlapping platform scopes for the same function.
pub fn declared_abi_signatures_by_key(
    sources: &BTreeMap<String, String>,
) -> Result<BTreeMap<qcore_schemas::contract::DeclarationKey, DeclaredAbiSignature>, String> {
    let mut seen = DeclaredScopes::default();
    let mut signatures = BTreeMap::new();
    let mut arm_records: BTreeMap<
        String,
        (
            String,
            DeclaredAbiSignature,
            Vec<Vec<DeclaredLiteralArgument>>,
        ),
    > = BTreeMap::new();
    for (path, source) in sources {
        let reading = module_reading(path, source);
        let reading = reading.as_ref().as_ref().map_err(Clone::clone)?;
        for declaration in &reading.declarations {
            let loaded = declaration
                .loaded
                .as_ref()
                .map_err(|e| format!("{}: {e}", declaration.context))?;
            let (name, scope) = (&declaration.name, &declaration.scope);
            if scope.is_unrestricted()
                && !loaded.literal_arguments.is_empty()
                && let Some((mod_path, prev_abi, prev_arms)) = arm_records.get_mut(name)
                && mod_path == path
                && *prev_abi == loaded.abi
                && prev_arms
                    .iter()
                    .all(|other| literal_premises_disjoint(other, &loaded.literal_arguments))
            {
                prev_arms.push(loaded.literal_arguments.clone());
                continue;
            }
            if !seen.admit(name, scope) {
                return Err(format!(
                    "{}: duplicate function contract",
                    declaration.context
                ));
            }
            if scope.is_unrestricted() && !loaded.literal_arguments.is_empty() {
                arm_records.insert(
                    name.clone(),
                    (
                        path.clone(),
                        loaded.abi.clone(),
                        vec![loaded.literal_arguments.clone()],
                    ),
                );
            }
            signatures.insert(
                qcore_schemas::contract::DeclarationKey {
                    function: name.clone(),
                    scope: scope.clone(),
                },
                loaded.abi.clone(),
            );
        }
    }
    Ok(signatures)
}

/// The declarations met so far, by name: one default at most, and scoped ones
/// no target admits two of.
#[derive(Default)]
struct DeclaredScopes(BTreeMap<String, Vec<qcore_schemas::contract::PlatformScope>>);

impl DeclaredScopes {
    /// Record `name` under `scope`; `false` when it repeats a declaration.
    fn admit(&mut self, name: &str, scope: &qcore_schemas::contract::PlatformScope) -> bool {
        let known = self.0.entry(name.to_owned()).or_default();
        let repeats =
            known.iter().any(
                |other| match (other.is_unrestricted(), scope.is_unrestricted()) {
                    (true, true) => true,
                    (false, false) => other.overlaps(scope),
                    _ => false,
                },
            );
        known.push(scope.clone());
        !repeats
    }
}

/// The declared C ABI projections of an environment, rederived from its
/// **retained trusted sources**.
///
/// An environment with no declared sources — an inferred W4 summary, a
/// provider proposal, a directly constructed table — declares no signatures,
/// so nothing is compared. That is the honest reading: this loader claims no
/// declared type it cannot read, and an inferred summary never had one.
pub fn declared_abi_signatures_of(
    contracts: &ResourceContracts,
) -> Result<BTreeMap<String, DeclaredAbiSignature>, String> {
    declared_abi_signatures_of_cached(contracts).map(|abis| (*abis).clone())
}

/// Cached variant of [`declared_abi_signatures_of`] returning a shared `Arc`
/// to avoid re-lexing and re-parsing the entire `.qv` contract corpus on every
/// call-site ABI check. Bounded thread-local cache keyed by exact source map
/// equality and active target triple (100% collision-free, zero semantic change).
pub fn declared_abi_signatures_of_cached(
    contracts: &ResourceContracts,
) -> Result<std::sync::Arc<BTreeMap<String, DeclaredAbiSignature>>, String> {
    use std::cell::RefCell;
    use std::sync::Arc;

    type CacheEntry = (
        BTreeMap<String, String>,
        Option<String>,
        Arc<BTreeMap<String, DeclaredAbiSignature>>,
    );

    thread_local! {
        static ABI_CACHE: RefCell<Vec<CacheEntry>> = const { RefCell::new(Vec::new()) };
    }

    let sources = contracts.source_assumptions();
    if sources.is_empty() {
        return Ok(Arc::new(BTreeMap::new()));
    }
    let active_target = contracts.active_target();
    if let Some(hit) = ABI_CACHE.with(|cache| {
        let cache = cache.borrow();
        cache
            .iter()
            .find(|(cached_sources, cached_target, _)| {
                cached_sources == sources && cached_target.as_deref() == active_target
            })
            .map(|(_, _, abis)| Arc::clone(abis))
    }) {
        return Ok(hit);
    }
    let parsed = Arc::new(declared_abi_signatures_for_target(sources, active_target)?);
    ABI_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= 4 {
            cache.remove(0);
        }
        cache.push((
            sources.clone(),
            active_target.map(str::to_owned),
            Arc::clone(&parsed),
        ));
    });
    Ok(parsed)
}

/// Two literal-argument premise sets are pairwise disjoint when some parameter
/// carries conflicting premises in `a` and `b`: either distinct canonical
/// decimal literals, or `0` against `nonnull` on a pointer parameter.
pub(crate) fn literal_premises_disjoint(
    a: &[DeclaredLiteralArgument],
    b: &[DeclaredLiteralArgument],
) -> bool {
    a.iter().any(|pa| {
        b.iter().any(|pb| {
            pa.parameter == pb.parameter
                && if !pa.nonnull && !pb.nonnull {
                    pa.literal != pb.literal
                } else if pa.nonnull && !pb.nonnull {
                    pa.pointer && pb.literal == ["0"]
                } else if !pa.nonnull && pb.nonnull {
                    pb.pointer && pa.literal == ["0"]
                } else {
                    false
                }
        })
    })
}

fn to_literal_arm_contract(
    premises: &[DeclaredLiteralArgument],
    contract: ResourceFunctionContract,
) -> qcore_schemas::contract::LiteralArmContract {
    qcore_schemas::contract::LiteralArmContract {
        premises: premises
            .iter()
            .map(|p| qcore_schemas::contract::LiteralArmPremise {
                parameter: p.parameter,
                literal: p.literal.clone(),
                pointer: p.pointer,
                nonnull: p.nonnull,
            })
            .collect(),
        contract,
    }
}

#[allow(clippy::too_many_arguments)]
fn is_compatible_literal_arm(
    path: &str,
    loaded: &LoadedDeclaration,
    first_module: &str,
    first_abi: &DeclaredAbiSignature,
    first_revision: &Option<qcore_schemas::contract_revision::DeclaredRevision>,
    first_library_version: &Option<qcore_schemas::library_version::LibraryVersionBound>,
    first_dependencies: &[qcore_schemas::connect::DeclaredDependency],
    existing_premises: &[Vec<DeclaredLiteralArgument>],
) -> bool {
    if path != first_module
        || loaded.literal_arguments.is_empty()
        || loaded.ffi.is_some()
        || loaded.relational.is_some()
        || loaded.quant_variant.is_some()
        || loaded.owned_unless.is_some()
        || loaded.retaining.is_some()
        || !loaded.review.is_empty()
        || !loaded.written.is_empty()
        || loaded.abi != *first_abi
        || loaded.revision != *first_revision
        || loaded.library_version != *first_library_version
    {
        return false;
    }
    let deps = loaded
        .contract_dependencies
        .iter()
        .map(|written| written.of("", "", path))
        .collect::<Vec<_>>();
    let first_deps = first_dependencies
        .iter()
        .map(|d| {
            let mut copy = d.clone();
            copy.dependent.clear();
            copy
        })
        .collect::<Vec<_>>();
    if deps != first_deps {
        return false;
    }
    existing_premises
        .iter()
        .all(|other| literal_premises_disjoint(other, &loaded.literal_arguments))
}

/// All literal-argument premise arms declared in `sources`, keyed by function
/// name (card **ONIGMO-REGION-FREE-ARRAYS-ARM**, §C04.5).
///
/// Single-arm functions map to a 1-element `Vec`; multi-arm functions declared
/// in one module with pairwise-disjoint premises map to all their arms in
/// declaration order. Overlapping arms or cross-module duplicates fail closed.
pub fn literal_argument_premise_arms<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeMap<String, Vec<Vec<DeclaredLiteralArgument>>>, String> {
    let mut arms: BTreeMap<String, (String, Vec<Vec<DeclaredLiteralArgument>>)> = BTreeMap::new();
    each_loaded_declaration(sources.into(), |name, context, loaded| {
        if !loaded.literal_arguments.is_empty() {
            let module = context.rsplit_once(": ").map(|(m, _)| m).unwrap_or("");
            if let Some((prev_module, prev_arms)) = arms.get_mut(name) {
                if prev_module == module
                    && prev_arms
                        .iter()
                        .all(|other| literal_premises_disjoint(other, &loaded.literal_arguments))
                {
                    prev_arms.push(loaded.literal_arguments.clone());
                } else {
                    return Err(format!("{context}: duplicate function contract"));
                }
            } else {
                arms.insert(
                    name.to_owned(),
                    (module.to_owned(), vec![loaded.literal_arguments.clone()]),
                );
            }
        }
        Ok(())
    })?;
    Ok(arms
        .into_iter()
        .map(|(name, (_, list))| (name, list))
        .collect())
}

/// The literal-argument premise arms of an environment, rederived from its
/// **retained trusted sources**.
pub fn declared_literal_argument_premise_arms(
    contracts: &ResourceContracts,
) -> Result<BTreeMap<String, Vec<Vec<DeclaredLiteralArgument>>>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeMap::new());
    }
    literal_argument_premise_arms(contracts)
}

/// The literal-argument premises `sources` declares, keyed by function name
/// (card HASH-CLAUSE).
///
/// Derived from the same trusted texts [`load_resource_contract_sources`] reads
/// and total-or-reject in the same way: a source set this loader would reject
/// yields an error here too, never a partial set. A function with no premise is
/// absent from the map, which is *unrestricted* — so a consumer must treat an
/// error as a refusal rather than as an empty map. Multi-arm functions are
/// omitted here and read through [`literal_argument_premise_arms`].
pub fn literal_argument_premises<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeMap<String, Vec<DeclaredLiteralArgument>>, String> {
    let arms = literal_argument_premise_arms(sources)?;
    Ok(arms
        .into_iter()
        .filter_map(|(name, mut list)| {
            if list.len() == 1 {
                Some((name, list.remove(0)))
            } else {
                None
            }
        })
        .collect())
}

/// The literal-argument premises of an environment, rederived from its
/// **retained trusted sources**.
///
/// An environment with no declared sources declares no premises. That is the
/// honest reading — the loader claims no restriction it cannot read — and it is
/// why a consumer that acts on premises must refuse, not proceed, when
/// rederivation over sources that mention the clause fails.
pub fn declared_literal_argument_premises(
    contracts: &ResourceContracts,
) -> Result<BTreeMap<String, Vec<DeclaredLiteralArgument>>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeMap::new());
    }
    literal_argument_premises(contracts)
}

/// The declarations of `sources` that carry `requires resource_body_checked;`
/// (card W45-FB-BACKLOG-CUSTODY, §C06.3), keyed by function name.
///
/// Derived from the same trusted texts [`load_resource_contract_sources`]
/// reads and total-or-reject in the same way. A consumer must treat an error
/// as a refusal of every declaration it cannot classify, never as an empty
/// set: an empty set would trust a specification as a declaration, which is
/// the fail-open direction.
pub fn checked_specifications<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeSet<String>, String> {
    let mut checked = BTreeSet::new();
    each_loaded_declaration(sources.into(), |name, _, loaded| {
        if loaded.body_checked {
            checked.insert(name.to_owned());
        }
        Ok(())
    })?;
    Ok(checked)
}

/// The checked specifications of an environment, rederived from its
/// **retained trusted sources**. An environment with no declared sources has
/// none: an inferred summary is never a specification.
pub fn declared_checked_specifications(
    contracts: &ResourceContracts,
) -> Result<BTreeSet<String>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeSet::new());
    }
    checked_specifications(contracts)
}

/// The variadic data tails of an environment, rederived from its **retained
/// trusted sources**.
///
/// An environment with no declared sources — an inferred W4 summary, a provider
/// proposal, a directly constructed table — has no tails, which is the
/// fail-closed direction: the tail is a declaration, never an inference.
pub fn declared_variadic_data_tails(
    contracts: &ResourceContracts,
) -> Result<BTreeSet<String>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeSet::new());
    }
    variadic_data_tails(contracts)
}

/// The borrowed variadic tails of an environment (card **CG26-VARIADICS**),
/// rederived from its retained trusted sources exactly as
/// [`declared_variadic_data_tails`]; none without declared sources.
pub fn declared_variadic_borrowed_tails(
    contracts: &ResourceContracts,
) -> Result<BTreeSet<String>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeSet::new());
    }
    variadic_borrowed_tails(contracts)
}

/// The no-return callees of an environment, rederived from its **retained
/// trusted sources** (card CG21-CALL-EXITS-AND-BOUNDARIES). An environment
/// with no declared sources has none: the exit is a declaration, never an
/// inference.
pub fn declared_no_return_callees(
    contracts: &ResourceContracts,
) -> Result<BTreeSet<String>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeSet::new());
    }
    no_return_callees(contracts)
}

/// The non-local-exit callees of an environment, rederived from its **retained
/// trusted sources**. An environment with no declared sources has none.
pub fn declared_non_local_exit_callees(
    contracts: &ResourceContracts,
) -> Result<BTreeSet<String>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeSet::new());
    }
    non_local_exit_callees(contracts)
}

/// Recheck a declarative environment against its declared trusted sources
/// without consulting mutable files. Lives here rather than on
/// `ResourceContracts` because the recheck needs the front-end parser, which
/// the schema crate must not depend on.
///
/// Card CONTRACT-INHERIT: an environment that carries inclusion evidence is
/// also rechecked by **replaying** every elaboration from the retained texts
/// alone — no load path, no file — and requiring the replay to reproduce the
/// retained elaborated source byte for byte, the recorded chains, and the
/// consumer agreement between every inherited declaration and its parent.
/// Evidence for a module the environment does not retain is refused.
pub fn check_source_assumptions(contracts: &ResourceContracts) -> Result<(), String> {
    contracts.validate_lifetime_partition()?;
    // Card CONTRACT-SUPERSESSION: a function withheld as a contract conflict
    // is in no table; a superseded function's declaration in force is the
    // retained text's (the reload below).
    for name in contracts.contract_conflict().keys() {
        if contracts.functions().contains_key(name)
            || contracts.relational().contains_key(name)
            || contracts.retaining().contains_key(name)
            || contracts.guarded_retaining().contains_key(name)
            || contracts.pending_review().contains_key(name)
            || contracts.pin_mismatch().contains_key(name)
            || contracts.superseded().contains_key(name)
        {
            return Err(format!(
                "`{name}` is both withheld as a contract conflict and declared"
            ));
        }
    }
    for name in contracts.pin_mismatch().keys() {
        if contracts.functions().contains_key(name)
            || contracts.relational().contains_key(name)
            || contracts.retaining().contains_key(name)
            || contracts.guarded_retaining().contains_key(name)
            || contracts.literal_arms().contains_key(name)
        {
            return Err(format!(
                "`{name}` is both in force and withheld for a pin mismatch"
            ));
        }
    }
    for name in contracts.evaluated_pins() {
        let explicitly_pinned = contracts
            .declared_revisions()
            .get(name)
            .is_some_and(|d| d.mode == qcore_schemas::contract_revision::RevisionMode::Pinned);
        if !explicitly_pinned || contracts.pin_mismatch().contains_key(name) {
            return Err(format!(
                "`{name}` is marked pin-evaluated without an active pinned revision declaration"
            ));
        }
    }
    if !contracts.inferred_lifetimes().is_empty() {
        return Err("inferred lifetime effects require independent same-unit derivation, not contract input assumptions".into());
    }
    if !contracts.source_assumptions().is_empty() {
        let loaded = load_resource_contract_sources(contracts.source_assumptions())?;
        // A target-specialised environment is the reload specialised to the
        // same target; its overrides are the declared ones either way.
        let loaded = match contracts.active_target() {
            Some(triple) => loaded.specialize_for_target(triple),
            None => loaded,
        };
        if loaded.functions() != &crate::contract_revision::in_force_before_pins(contracts)?
            || loaded.platform_functions() != &declared_platform_functions(contracts)?
            || loaded.pending_review() != contracts.pending_review()
            || loaded.declared_revisions() != contracts.declared_revisions()
            || loaded.library_versions() != contracts.library_versions()
            || loaded.contract_dependencies() != contracts.contract_dependencies()
            || loaded.relational() != &declared_relational(contracts)
            || loaded.retaining() != &declared_retaining(contracts, false)
            || loaded.guarded_retaining() != &declared_retaining(contracts, true)
            || loaded.declared_guarded() != contracts.declared_guarded()
            || loaded.literal_arms() != contracts.literal_arms()
        {
            return Err("resource contracts differ from their declared source assumptions".into());
        }
    }
    for (key, evidence) in contracts.inclusion_evidence() {
        let Some(elaborated_source) = contracts.source_assumptions().get(key) else {
            return Err(ContractInclusionError {
                code: InclusionCode::Qi016,
                module: key.clone(),
                message: "inclusion evidence for a module the environment does not retain".into(),
            }
            .into());
        };
        let elaborated = replay_evidence(key, evidence, elaborated_source)?;
        inherited_declarations_agree(&elaborated)?;
    }
    registrations_are_bound(contracts)?;
    Ok(())
}

/// Card CONTRACT-PIN-PER-PLATFORM: the platform-scoped declarations as their
/// texts load them, the withheld ones included. A hold only takes a variant
/// out of force, so its record must carry the variant's own contract.
fn declared_platform_functions(
    contracts: &ResourceContracts,
) -> Result<BTreeMap<String, Vec<qcore_schemas::contract::PlatformScopedContract>>, String> {
    let mut declared = contracts.platform_functions().clone();
    for (name, variants) in &mut declared {
        for variant in variants {
            if let Some(withheld) = variant.withheld.take()
                && (withheld.contract != variant.contract
                    || withheld.relational != variant.relational
                    || withheld.retaining != variant.retaining)
            {
                return Err(format!(
                    "`{name}` is withheld for a platform with a contract it does not declare"
                ));
            }
        }
    }
    Ok(declared)
}

/// Card **R130-INSTANCE-TRAIT** (§C04.23.5, `QT012`): on a route that
/// checks its source assumptions, a registration is admitted exactly on the
/// declarations a custody-trait binding of the inclusion evidence names. The
/// registration clauses are the elaborated form of `quant #via`; written by
/// hand they bypass the trait's item checks, so they refuse.
fn registrations_are_bound(contracts: &ResourceContracts) -> Result<(), String> {
    let bound: BTreeSet<&String> = contracts
        .inclusion_evidence()
        .values()
        .flat_map(|evidence| evidence.trait_bindings.keys())
        .collect();
    let registered: BTreeSet<&String> = contracts
        .retaining()
        .iter()
        .chain(contracts.guarded_retaining().iter())
        .filter(|(_, declaration)| declaration.registration.is_some())
        .map(|(name, _)| name)
        .collect();
    let refuse = |name: &str, message: &str| -> String {
        ContractInclusionError {
            code: InclusionCode::Trait(crate::contract_trait::TraitCode::Qt012),
            module: name.to_owned(),
            message: message.to_owned(),
        }
        .into()
    };
    if let Some(name) = registered.difference(&bound).next() {
        return Err(refuse(
            name,
            "a registration clause stands only where `quant #via TRAIT;` elaborated it",
        ));
    }
    // The converse (a binding whose declaration is not in the retaining
    // tables) is not refused: a pin mismatch or a supersession withholds a
    // bound declaration at a revision, which withholds its registration too.
    Ok(())
}

/// Card CG23-RELATIONAL-POSTCONDITIONS: the declared return-code
/// dispositions of an environment as their texts load them — an inferred one
/// is not a declaration, and a withdrawal is the audit's finding about a body,
/// not part of the text.
fn declared_relational(
    contracts: &ResourceContracts,
) -> BTreeMap<String, qcore_schemas::relational_post::RelationalContract> {
    contracts
        .relational()
        .iter()
        .filter(|(_, contract)| {
            contract.origin == qcore_schemas::relational_post::RelationalOrigin::Declared
        })
        .map(|(name, contract)| {
            let mut contract = contract.clone();
            contract.withdrawn = None;
            (name.clone(), contract)
        })
        // Card CALLEE-RETENTION-CLASS1: a disposition withheld for its pin is
        // still declared.
        .chain(
            contracts
                .pin_mismatch()
                .iter()
                .filter_map(|(name, withheld)| {
                    withheld
                        .relational
                        .clone()
                        .map(|relational| (name.clone(), relational))
                }),
        )
        .collect()
}

/// Card CALLEE-RETENTION-CLASS1: the declared retaining contracts, those
/// withheld for their pin included.
fn declared_retaining(
    contracts: &ResourceContracts,
    guarded: bool,
) -> BTreeMap<String, qcore_schemas::retained_by::RetainingContract> {
    contracts
        .retaining()
        .iter()
        .chain(contracts.guarded_retaining())
        .filter(|(_, contract)| contract.is_condition_bearing() == guarded)
        .map(|(name, contract)| (name.clone(), contract.clone()))
        .chain(
            contracts
                .pin_mismatch()
                .iter()
                .filter_map(|(name, withheld)| {
                    withheld
                        .retaining
                        .clone()
                        .filter(|retaining| retaining.is_condition_bearing() == guarded)
                        .map(|retaining| (name.clone(), retaining))
                }),
        )
        .collect()
}

/// The published provenance of an environment's inherited contracts (card
/// **CONTRACT-INHERIT**), for a report's assumptions block: each selected
/// module's identity, its text as written, every included module's identity
/// and text, and each inheritance chain. `None` for an environment that used
/// no inclusion, so a report without it is unchanged.
#[must_use]
pub fn inclusion_provenance(contracts: &ResourceContracts) -> Option<serde_json::Value> {
    if contracts.inclusion_evidence().is_empty() {
        return None;
    }
    Some(serde_json::json!({
        "trust": "inherited contracts are declared assumptions of the same strength as hand-written ones; each chain records where the assumption was written, not evidence that it holds",
        "modules": contracts.inclusion_evidence(),
    }))
}

/// A module selected from a published load path, by crate and logical path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PublishedModuleRef {
    pub crate_name: String,
    pub module: String,
}

impl PublishedModuleRef {
    #[must_use]
    pub fn new(crate_name: impl Into<String>, module: impl Into<String>) -> Self {
        Self {
            crate_name: crate_name.into(),
            module: module.into(),
        }
    }
}

/// Load resource-v1 contracts from modules selected on a published load path
/// (card **CONTRACT-INHERIT**).
///
/// Each selected module is elaborated — its `#include` directives resolved
/// under the publication rule, every `contract inherit PARENT;` replaced by
/// the parent's clauses under the positional renaming — and the elaborated
/// texts are loaded by the unchanged total-or-reject v1 loader, keyed
/// `crate:module`. Only the selected modules' declarations enter the
/// environment; an included module contributes parents, not functions.
///
/// Then, for every inherited declaration, the elaborated child and its
/// immediate parent are both loaded as v1 declarations and must be **equal**:
/// custody modes, result mode, literal-argument premises, variadic tail and
/// ABI projection (`QI012` otherwise). That is the check that the renaming
/// means the same thing to this consumer, which reads some positions
/// structurally rather than by parameter lookup. Equality makes every
/// inherited contract exactly as strong as its parent: never weaker.
///
/// The environment carries [`ContractInclusionEvidence`] for every selected
/// module that used inclusion, and is rechecked by
/// [`check_source_assumptions`] before it is returned.
pub fn load_published_resource_contracts(
    load_path: &ContractLoadPath,
    selection: &[PublishedModuleRef],
) -> Result<ResourceContracts, String> {
    load_resource_contract_selection(load_path, BTreeMap::new(), selection)
}

/// Load a mixed selection (card **CONTRACT-INHERIT-ADOPTION**): modules
/// already read from files, retained under their path keys exactly as
/// [`load_resource_contract_sources`] retains them, together with modules
/// selected on a published load path, elaborated and gated exactly as
/// [`load_published_resource_contracts`] does and retained under their
/// `crate:module` keys. One total-or-reject load over the union: a key
/// selected twice, or a function declared twice across the two kinds, refuses
/// the whole selection.
pub fn load_resource_contract_selection(
    load_path: &ContractLoadPath,
    path_sources: BTreeMap<String, String>,
    selection: &[PublishedModuleRef],
) -> Result<ResourceContracts, String> {
    load_resource_contract_selection_stamped(
        load_path,
        path_sources,
        selection,
        &crate::contract_supersession::Unstamped,
    )
}

/// [`load_resource_contract_selection`] with pin stamps (card
/// **CONTRACT-SUPERSESSION**). A supersession that would cut a declaration
/// out of a module elaborated through inclusion refuses the whole selection:
/// the module's inclusion evidence replays the elaborated text byte for byte,
/// and a cut text would no longer replay.
pub fn load_resource_contract_selection_stamped(
    load_path: &ContractLoadPath,
    path_sources: BTreeMap<String, String>,
    selection: &[PublishedModuleRef],
    stamps: &dyn crate::contract_supersession::DeclarationStamps,
) -> Result<ResourceContracts, String> {
    if load_path.requires_audit {
        return Err(USER_AUDIT_REQUIRED.into());
    }
    load_selection(load_path, path_sources, selection, stamps)
}

const USER_AUDIT_REQUIRED: &str = "checker-bindings-not-run: user load paths require an audit consumer for collision checks and checker verdicts";

/// Recover an extending selection without allowing a raw path to bypass
/// ownership and override checks.
///
/// # Errors
/// Every entry must be a qualified reference in a schema-2 manifest.
pub fn user_module_references(
    path: &Path,
    source: &str,
) -> Result<Vec<PublishedModuleRef>, String> {
    let manifest = parse_resource_contract_manifest(path, source)?;
    if manifest.schema_version != 2 {
        return Err("a user selection requires a schema-2 manifest".into());
    }
    manifest
        .modules
        .iter()
        .map(|entry| published_module_reference(entry))
        .collect()
}

/// Explicit audit adapter. The caller must check collisions on the named
/// selection and run all bindings in `expected` before publishing a verdict.
/// The ordinary manifest and selection loaders refuse this catalog.
///
/// # Errors
/// Refuses stale or missing obligations and any invalid selection.
pub fn load_user_selection_for_audit(
    catalog: &crate::load_path_manifest::LoadPathManifest,
    expected: &crate::load_path_manifest::LoadPathExtension,
    selection: &[PublishedModuleRef],
    stamps: &dyn crate::contract_supersession::DeclarationStamps,
) -> Result<ResourceContracts, String> {
    if catalog.extension.as_ref() != Some(expected) {
        return Err("user catalog changed after resolving its checker obligations".into());
    }
    load_selection(&catalog.load_path, BTreeMap::new(), selection, stamps)
}

fn load_selection(
    load_path: &ContractLoadPath,
    path_sources: BTreeMap<String, String>,
    selection: &[PublishedModuleRef],
    stamps: &dyn crate::contract_supersession::DeclarationStamps,
) -> Result<ResourceContracts, String> {
    if selection.is_empty() && path_sources.is_empty() {
        return Err("no resource contract inputs selected".into());
    }
    let resolver = LoadPathResolver(load_path);
    let mut elaborator = Elaborator::new(&resolver);
    let mut sources = path_sources;
    let mut evidence = BTreeMap::new();
    let mut elaborated_modules = Vec::new();
    for reference in selection {
        let (identity, text) = load_path.owned_module(&reference.crate_name, &reference.module)?;
        let key = module_key(&identity);
        let elaborated = elaborator.elaborate(identity, &text)?;
        if sources
            .insert(key.clone(), elaborated.text.clone())
            .is_some()
        {
            return Err(format!("duplicate contract input {key}"));
        }
        if elaborated.uses_inclusion {
            evidence.insert(key, elaborated.evidence());
        }
        elaborated_modules.push(elaborated);
    }
    // Agreement first, so a renaming the v1 reading cannot accept is reported
    // as the inheritance refusal it is rather than as an anonymous v1 error.
    for elaborated in &elaborated_modules {
        inherited_declarations_agree(elaborated)?;
    }
    let mut contracts = load_resource_contract_sources_stamped(&sources, stamps)?;
    if let Some(key) = evidence
        .keys()
        .find(|key| contracts.source_assumptions().get(*key) != sources.get(*key))
    {
        return Err(format!(
            "{key}: a superseded or conflicting declaration lies in a module elaborated \
             through inclusion, whose evidence would no longer replay"
        ));
    }
    contracts.set_inclusion_evidence(evidence);
    check_source_assumptions(&contracts)?;
    Ok(contracts)
}

/// The v1 consumer's agreement check for every inherited declaration of one
/// elaborated module: the loaded child equals the loaded immediate parent.
fn inherited_declarations_agree(elaborated: &Elaborated) -> Result<(), String> {
    for child_name in elaborated.chains.keys() {
        let refuse = |message: String| -> String {
            ContractInclusionError {
                code: InclusionCode::Qi012,
                module: module_key(&elaborated.identity),
                message,
            }
            .into()
        };
        let child = elaborated
            .declaration(child_name)
            .ok_or_else(|| refuse(format!("`{child_name}` is missing after elaboration")))?;
        let parent = elaborated
            .parent_declaration(child_name)
            .ok_or_else(|| refuse(format!("the parent of `{child_name}` is missing")))?;
        let child_loaded = load_function(child)
            .map_err(|e| refuse(format!("`{child_name}` does not load as resource v1: {e}")))?;
        let parent_loaded = load_function(parent).map_err(|e| {
            refuse(format!(
                "the parent `{}` of `{child_name}` does not load as resource v1: {e}",
                parent.name
            ))
        })?;
        if child_loaded.contract != parent_loaded.contract
            || child_loaded.variadic_data_tail != parent_loaded.variadic_data_tail
            || child_loaded.variadic_borrowed_tail != parent_loaded.variadic_borrowed_tail
            || child_loaded.no_return != parent_loaded.no_return
            || child_loaded.non_local_exit != parent_loaded.non_local_exit
            || child_loaded.literal_arguments != parent_loaded.literal_arguments
            // A literal-argument premise is compared above by parameter
            // index; its rendering names the child's own parameter.
            || declared_premises_of(&child_loaded) != declared_premises_of(&parent_loaded)
            || child_loaded.hypotheses.atoms.iter().filter(|(id,_)| !id.starts_with("legacy_")).collect::<Vec<_>>() != parent_loaded.hypotheses.atoms.iter().filter(|(id,_)| !id.starts_with("legacy_")).collect::<Vec<_>>()
            || child_loaded.hypotheses.refinements != parent_loaded.hypotheses.refinements
            || child_loaded.loop_owner != parent_loaded.loop_owner
            || child_loaded.thread_sync != parent_loaded.thread_sync
            || child_loaded.lifecycle != parent_loaded.lifecycle
            || child_loaded.abi != parent_loaded.abi
            || !review_inherited(
                &child_loaded.review,
                &parent_loaded.review,
                elaborated.own_review_markers.get(child_name),
            )
            || child_loaded.body_checked != parent_loaded.body_checked
            || child_loaded.relational != parent_loaded.relational
            || child_loaded.retaining != parent_loaded.retaining
        {
            return Err(refuse(format!(
                "`{child_name}` would not mean what its parent `{}` means under the resource-v1 \
                 reading: the renamed contract loads differently",
                parent.name
            )));
        }
    }
    Ok(())
}

/// Card VERDICT-CONTRACT-DEPENDENCIES: a declaration's named premises
/// (C04.18), without the literal-argument premises rendered beside them.
fn declared_premises_of(loaded: &LoadedDeclaration) -> Vec<&DeclaredPremise> {
    loaded
        .premises
        .iter()
        .filter(|premise| premise.origin == PremiseOrigin::Declared)
        .collect()
}

fn token_kinds(source: &str) -> Result<Vec<TokenKind>, String> {
    Ok(lex(source)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|token| token.kind)
        .filter(|kind| *kind != TokenKind::Eof)
        .collect())
}

/// Card **CG21-CALL-EXITS-AND-BOUNDARIES** (gateway rule 11o): C names no
/// resource v1 declaration may carry, with the reason. Each is either a
/// Clang extension form whose spelling looks like a call but which Clang
/// parses as another AST node (an ordinary function contract is never applied
/// to a non-call node), or a C/POSIX facility whose exit no v1 mode states: a
/// second return (`setjmp`) or a non-local exit (`longjmp`,
/// `pthread_exit`). Declaring one would give the call the continuation of an
/// ordinary call and hide the edge or the abandoned frame. The C gateway
/// names its refusal of an undeclared call with the same reason.
pub const UNDECLARABLE_C_NAMES: &[(&str, &str)] = &[
    (
        "__builtin_choose_expr",
        "the Clang extension node ChooseExpr",
    ),
    (
        "__builtin_bit_cast",
        "the Clang extension node BuiltinBitCastExpr",
    ),
    (
        "__builtin_offsetof",
        "the Clang extension node OffsetOfExpr",
    ),
    (
        "__builtin_types_compatible_p",
        "the Clang extension node TypeTraitExpr",
    ),
    (
        "__builtin_convertvector",
        "the Clang extension node ConvertVectorExpr",
    ),
    (
        "__builtin_shufflevector",
        "the Clang extension node ShuffleVectorExpr",
    ),
    ("__builtin_FILE", "the Clang extension node SourceLocExpr"),
    (
        "__builtin_FUNCTION",
        "the Clang extension node SourceLocExpr",
    ),
    ("__builtin_LINE", "the Clang extension node SourceLocExpr"),
    ("__builtin_COLUMN", "the Clang extension node SourceLocExpr"),
    ("setjmp", "a returns-twice call"),
    ("_setjmp", "a returns-twice call"),
    ("__setjmp", "a returns-twice call"),
    ("sigsetjmp", "a returns-twice call"),
    ("__sigsetjmp", "a returns-twice call"),
    ("savectx", "a returns-twice call"),
    ("vfork", "a returns-twice call"),
    ("getcontext", "a returns-twice call"),
    ("longjmp", "a non-local exit"),
    ("_longjmp", "a non-local exit"),
    ("siglongjmp", "a non-local exit"),
    ("__longjmp_chk", "a non-local exit"),
    ("setcontext", "a non-local exit"),
    ("swapcontext", "a non-local exit"),
    ("pthread_exit", "a non-local exit"),
    ("thrd_exit", "a non-local exit"),
];

/// The reason `name` may carry no resource v1 declaration, if it is one of
/// [`UNDECLARABLE_C_NAMES`].
pub fn undeclarable_c_name(name: &str) -> Option<&'static str> {
    UNDECLARABLE_C_NAMES
        .iter()
        .find(|(listed, _)| *listed == name)
        .map(|(_, reason)| *reason)
}

fn load_function(decl: &SourceDeclaration) -> Result<LoadedDeclaration, String> {
    load_function_in(decl, &BTreeMap::new())
}

/// [`load_function`] with the module's aliases (card
/// SUPPLIED-OWNED-RETURN-CODE-HANDOFF): a hand-off guard's `#NAME` resolves
/// against them; without them (an inheritance comparison) it rejects.
fn load_function_in(
    decl: &SourceDeclaration,
    aliases: &BTreeMap<String, String>,
) -> Result<LoadedDeclaration, String> {
    if decl.kind != DeclarationKind::ExternFunction {
        return Err("resource modules accept only extern functions".into());
    }
    // Card CG21-CALL-EXITS-AND-BOUNDARIES: no declaration for a name whose
    // exit or node no v1 mode states.
    if let Some(reason) = undeclarable_c_name(&decl.name) {
        return Err(format!(
            "`{}` is {reason}, which no resource v1 declaration states",
            decl.name
        ));
    }
    // Card W48-QR-C-STRUCT-IMPORT: a marked declaration is read by its own,
    // narrower vocabulary, and only a marked one may name a C struct.
    if decl.c_ffi.is_some() {
        return load_ffi_function(decl);
    }
    let lifetime = crate::local_condition::read(decl)?;
    if !lifetime.bindings.is_empty()
        || !lifetime.registered.is_empty()
        || !lifetime.blocks.is_empty()
        || !lifetime.cells.is_empty()
    {
        if decl.parameters.iter().any(|p| p.usage.is_some()) {
            return Err(
                "local-condition-signature: usage annotations are not a resource-v1 ABI".into(),
            );
        }
        let base = crate::local_condition::without_local(decl, None)?;
        let mut loaded = load_function_in(&base, aliases)?;
        if loaded.relational.is_some()
            || loaded.ffi.is_some()
            || matches!(loaded.contract.result, ResourceReturnMode::Removed { .. })
        {
            return Err(
                "local-condition-contract: incompatible conditional ABI or return disposition"
                    .into(),
            );
        }
        for block in &lifetime.blocks {
            for clause in &block.clauses {
                if let qcore_schemas::loop_lifetime::LocalClause::Prerequisite(text) = clause {
                    // Existing obligation readers remain the authority for inner
                    // syntax. This validation grants no premise to the caller.
                    let checked = crate::local_condition::without_local(decl, Some(text))?;
                    load_function_in(&checked, aliases)?;
                }
            }
        }
        let mut retaining = loaded.retaining.take().unwrap_or_else(|| {
            qcore_schemas::retained_by::RetainingContract::custody_only(loaded.contract.clone())
        });
        retaining.lifetime = Some(lifetime);
        loaded.retaining = Some(retaining);
        return Ok(loaded);
    }
    let clauses = &decl
        .function_contract
        .as_ref()
        .ok_or("missing resource contract")?
        .clauses;
    // Reconstruct the entire declaration, allowing only plain C ABI types and
    // the exact parsed contract block. No ignored signature/tail syntax.
    // `unit` is a result type only, and usage annotations belong to the
    // language-level lifecycle vocabulary, not to this projection.
    let mut parameter_types = Vec::with_capacity(decl.parameters.len());
    for parameter in &decl.parameters {
        let tokens = token_kinds(&parameter.type_source)?;
        let matched =
            parameter_abi_types().find(|ty| token_kinds(ty).ok().as_ref() == Some(&tokens));
        let Some(matched) = matched.filter(|_| parameter.usage.is_none()) else {
            // Card W48-QR-C-STRUCT-IMPORT: an unmarked declaration naming a C
            // struct is refused by name — the struct table is the marked
            // vocabulary's alone (user decision 4).
            if tokens
                .iter()
                .any(|kind| matches!(kind, TokenKind::StringLiteral(_)))
            {
                return Err(
                    "a C struct type is admitted only on a declaration marked `[| quant #c_ffi |]`"
                        .into(),
                );
            }
            return Err("unsupported parameter type or usage annotation".into());
        };
        // Card LOADER-ABI: the canonical table spelling, not the module's own
        // text, so a consumer comparing against a C declaration compares one
        // closed vocabulary rather than incidental whitespace.
        parameter_types.push(matched.to_owned());
    }
    let parameter_text = decl
        .parameters
        .iter()
        .map(|p| format!("{}: {}", p.name.value, p.type_source))
        .collect::<Vec<_>>()
        .join(", ");
    let clause_text = clauses
        .iter()
        .map(|c| {
            let prefix = match &c.value.kind {
                SourceContractClauseKind::Requires => "requires",
                SourceContractClauseKind::Ensures(SourceContractExitSelector::Normal) => {
                    "ensures normal"
                }
                // Card OP-CONSTRUCTOR-DECLARATIONS (§C04.19.4): a result
                // state, read below; every other `quant` form still rejects.
                SourceContractClauseKind::QuantLive => "quant live",
                SourceContractClauseKind::QuantProposition => "quant proposition",
                // Card CONNECT-ADOPT-DECLARED-DEPENDENCIES: a link.
                SourceContractClauseKind::QuantLink => crate::contract_dependency::LINK_INTRODUCER,
                SourceContractClauseKind::QuantViewOf => "quant #view_of",
                SourceContractClauseKind::QuantAlign => "quant #align",
                SourceContractClauseKind::QuantViaRelation => "quant #via",
                SourceContractClauseKind::QuantVariantBlock => "quant variant",
                SourceContractClauseKind::QuantParallel
                | SourceContractClauseKind::QuantBounds
                | SourceContractClauseKind::QuantDependsOn => "quant",
                _ => return Err("unsupported error, any-exit, or quantitative clause"),
            };
            Ok(format!("{prefix} {};", c.value.expression_source))
        })
        .collect::<Result<Vec<_>, _>>()?
        .join(" ");
    // A `premises { ... };` or `link { ... };` block groups clauses; the
    // reconstruction compares the clauses it holds, in place.
    let written_tokens = crate::contract_dependency::without_linkage_blocks(&decl.tokens);
    let return_type = result_abi_types()
        .find(|ty| {
            let expected = format!(
                "extern fn {}({parameter_text}) -> {ty} contract {{ {clause_text} }};",
                decl.name
            );
            token_kinds(&expected).ok().as_ref() == Some(&written_tokens)
        })
        .ok_or("unsupported signature, effects, or declaration suffix")?;

    let mut marker = false;
    let mut body_checked = false;
    let mut variadic_data_tail = false;
    let mut variadic_borrowed_tail = false;
    // Card CG21-CALL-EXITS-AND-BOUNDARIES.
    let mut no_return = false;
    let mut non_local_exit = false;
    let mut literal_arguments: Vec<DeclaredLiteralArgument> = Vec::new();
    // Card VERDICT-CONTRACT-DEPENDENCIES: the named premises, in clause order.
    let mut premises: Vec<DeclaredPremise> = Vec::new();
    // Validate the whole graph before accepting any of its clauses.
    let graph_premises = decl
        .function_contract
        .iter()
        .flat_map(|c| &c.clauses)
        .map(|c| premise_clause(&c.value.expression_source))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    let graph = crate::hypothesis::declaration(decl, &graph_premises)?;
    if !graph.requirements.is_empty() {
        return Err("formal entry obligations have no interpreted source valuation; no summary is installed".into());
    }

    crate::premise_flow::declaration(decl, &graph)?;
    crate::contract_lifecycle::declaration(decl, &graph)?;
    crate::guarded_decomposition::declaration(decl, &graph)?;
    let mut loop_owner: Option<DeclaredLoopOwner> = None;
    let mut thread_sync: Option<DeclaredThreadSync> = None;
    let mut lifecycle: Option<DeclaredLifecycle> = None;
    let mut parameters = vec![None; decl.parameters.len()];
    let mut result = None;
    // Card W43-DESCRIPTOR-RESOURCE-TRACKING: which validity vocabulary each
    // position's nullability word was spelled in, and each declared kind.
    let mut parameter_words: Vec<Option<ValidityWord>> = vec![None; decl.parameters.len()];
    let mut result_word: Option<ValidityWord> = None;
    let mut parameter_kinds: Vec<Option<ResourceKind>> = vec![None; decl.parameters.len()];
    let mut result_kind: Option<ResourceKind> = None;
    // Card CG25-IN-PLACE-REGEX-REGERROR-FAILURE-EDGE (§C04.6.1): the kind each
    // `resource_kind_failure_use(p, KIND)` states, checked against the
    // position's own kind and mode once every mode is read.
    let mut failure_uses: Vec<Option<ResourceKind>> = vec![None; decl.parameters.len()];
    let mut confined_writes: BTreeSet<usize> = BTreeSet::new();
    // Card REALLOC-CO-ACTUAL-TOLERANT-CALLEES (rule 109):
    // `resource_realloc_reads_before_free(p)`.
    let mut realloc_reads_before_free: BTreeSet<usize> = BTreeSet::new();
    // Card OUT-PARAM-UNCONDITIONAL-WRITERS (§C04.2): `resource_written(p)`.
    let mut written_slots: BTreeSet<usize> = BTreeSet::new();
    let mut interior_limited: Vec<qcore_schemas::contract::InteriorLimitedEffect> = Vec::new();
    let mut member_slot_outs: Vec<qcore_schemas::contract::MemberSlotOutEffect> = Vec::new();
    let mut field_unchanged: Vec<qcore_schemas::contract::FieldUnchangedEffect> = Vec::new();
    let mut ptr_nullness_handoffs: Vec<qcore_schemas::contract::PtrNullnessHandoffEffect> =
        Vec::new();
    let mut event_registrations: Vec<qcore_schemas::contract::EventRegistrationEffect> = Vec::new();
    let mut callback_return_outs: Vec<qcore_schemas::contract::CallbackReturnOutEffect> =
        Vec::new();
    let mut conditional_releases: Vec<qcore_schemas::contract::ConditionalReleaseEffect> =
        Vec::new();
    let mut struct_field_arena_return: Option<
        qcore_schemas::contract::StructFieldArenaReturnEffect,
    > = None;
    let mut multi_parent_borrow: Option<qcore_schemas::contract::MultiParentBorrowEffect> = None;
    let mut errno_write_set: Option<qcore_schemas::contract::ErrnoWriteSet> = None;
    let mut callback_member_raw: Vec<String> = Vec::new();
    let mut return_out_raw: Vec<String> = Vec::new();
    let mut names = BTreeMap::new();
    for (index, parameter) in decl.parameters.iter().enumerate() {
        if names.insert(parameter.name.value.as_str(), index).is_some() {
            return Err("duplicate parameter name".into());
        }
    }
    let index = |name: &str| {
        names
            .get(name)
            .copied()
            .ok_or_else(|| format!("unknown parameter {name}"))
    };
    let mut review: Vec<ReviewDeferral> = Vec::new();
    let mut revision: Vec<qcore_schemas::contract_revision::RevisionMarker> = Vec::new();
    let mut library_version: Option<qcore_schemas::library_version::LibraryVersionBound> = None;
    let mut contract_dependencies: Vec<crate::contract_dependency::WrittenDependency> = Vec::new();
    let mut collected = counted_users::Collected::default();
    // Card CG23-RELATIONAL-POSTCONDITIONS: every `resource_on_return` clause,
    // in clause order.
    let mut conditional: Vec<(qcore_schemas::relational_post::ReturnRelation, String)> = Vec::new();
    // Inline `quant variant { ... };` block (§C04.13.2a), at most one per
    // declaration.
    let mut quant_variant_block: Option<
        qcore_frontend::quant_variant_block::ParsedQuantVariantBlock,
    > = None;
    // Card OUT-PARAM-ON-RETURN-INIT (§C04.13.3) and
    // RETURN-CORRELATED-WRITE-BYTE-COUNT: every return-correlated write,
    // `resource_on_return(OP, VALUE, resource_written(p))` or
    // `resource_on_return(OP, VALUE, resource_written(buf, count))`, in clause
    // order; validated once every mode is read.
    let mut written_clauses: Vec<(
        qcore_schemas::relational_post::ReturnRelation,
        String,
        Option<String>,
    )> = Vec::new();
    // Card CALLEE-RETENTION-CLASS1: every `resource_retained_by(p, h)` and
    // `resource_holder_reset(h)`, as written, in clause order.
    let mut retentions: Vec<(String, String, bool, Option<retained_by::WrittenGuard>)> = Vec::new();
    let mut resets: Vec<String> = Vec::new();
    // Card SLOT-MOVE-AND-INTERIOR-BORROW: every `resource_slot_moved(s, n)` and
    // `resource_out_derived(s, p, n)`, as written, in clause order.
    let mut slot_clauses: Vec<slot_move::WrittenSlot> = Vec::new();
    // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: the slot a
    // `resource_return_slot_pointee(s)` result names, as written.
    let mut slot_result: Option<String> = None;
    // Card R130-CFL-ARENA-EXT (§C04.3.7): the selecting parameter of a
    // `resource_return_owned_unless(p, n)` result, validated below once the
    // whole declaration is read.
    let mut owned_unless: Option<usize> = None;
    // Card REFCOUNT-RESOURCE-KIND: every `resource_reference_kept(p)` and
    // `resource_reference_dropped(p)`, as written, in clause order.
    let mut reference_clauses: Vec<reference_count::WrittenReference> = Vec::new();
    // Card CG22-CALLBACK-REGISTRY-CONTRACT: every callback clause, as
    // written, in clause order.
    let mut callback_clauses: Vec<callback::WrittenCallback> = Vec::new();
    // Card CG22-OP-CALLBACKS-AND-SERVED-QUEUES: the discriminant and the arm
    // clauses, as written, in clause order.
    let mut discriminants: Vec<arm_release::WrittenDiscriminant> = Vec::new();
    let mut arm_clauses: Vec<arm_release::WrittenArm> = Vec::new();
    // Card OP-CONSTRUCTOR-DECLARATIONS: the result-state clauses, as written,
    // in clause order (both levels of rule 14e's shorthand).
    let mut constructed_clauses: Vec<constructed_state::Written> = Vec::new();
    // Card SUPPLIED-OWNED-RETURN-CODE-HANDOFF: the hand-off clauses, as
    // written, their constants canonical.
    let mut handoff_clauses: Vec<handoff::Written> = Vec::new();
    // Card OP-CALLBACK-MEMBER-PATH-RELEASE: the member-path states, as
    // written, their guards' constants canonical.
    let mut member_path_clauses: Vec<member_path::Written> = Vec::new();
    // Card RULE50-CONSUMER-COMPOSITION (gateway rule 51): the helper named
    // for a stale path, as written.
    let mut member_helper_clauses: Vec<member_path::WrittenHelper> = Vec::new();
    // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION (§C04.14): holder-path
    // retentions and removals of one registration, as written.
    let mut path_retentions: Vec<retained_by::WrittenPath> = Vec::new();
    let mut removals: Vec<(String, String)> = Vec::new();
    // Card R130-INSTANCE-TRAIT (§C04.23.4): the registration clauses, as
    // written, in clause order.
    let mut registrations: Vec<[String; 4]> = Vec::new();
    let mut registered_slots: Vec<(String, String)> = Vec::new();
    // Card O00-CHUNK-BACKEND-CONSTRUCTORS (§C04.34, rule 126): every
    // `resource_result_published(P, TAG.FIELD, CLOSER, ...)`, as written.
    let mut published_clauses: Vec<published_result::Written> = Vec::new();
    // Card MK-EVENT-DESCRIPTOR-QUANT (§C04.6.2, rule 38): the descriptor
    // cell clauses (both levels), the guarded releases and the removal
    // guards, as written.
    let mut cell_clauses: Vec<descriptor_cell::Written> = Vec::new();
    let mut cell_releases: Vec<(String, descriptor_cell::WrittenEquality)> = Vec::new();
    let mut removal_guards: Vec<descriptor_cell::WrittenEquality> = Vec::new();
    let mut linkage_markers = 0_usize;
    let mut simd_align_bytes: Option<u32> = None;
    for clause in clauses {
        if clause.value.kind == SourceContractClauseKind::QuantProposition {
            // The whole graph was type checked above; this is an explicit
            // hypothesis representation, never an interpreted C effect.
            continue;
        }
        // Card CONNECT-ADOPT-DECLARED-DEPENDENCIES: a `linkage_contract_v1`
        // link (C15.2), recorded per declaration; it adds no obligation.
        if clause.value.kind == SourceContractClauseKind::QuantLink {
            contract_dependencies.push(crate::contract_dependency::link_target(
                &clause.value.expression_source,
            )?);
            continue;
        }
        if clause.value.kind == SourceContractClauseKind::QuantViewOf {
            // Declarative contract view-linkage (`quant #view_of dir/module.qv;`),
            // verified by `contract_views` and `quirin-audit views`; adds no
            // runtime custody obligation.
            continue;
        }
        if clause.value.kind == SourceContractClauseKind::QuantParallel
            || clause.value.kind == SourceContractClauseKind::QuantBounds
            || clause.value.kind == SourceContractClauseKind::QuantDependsOn
        {
            // Declarative parallel-race (`quant #parallel`), array-bounds
            // refinement (`quant #bounds`), or cross-function dependency
            // (`quant #depends_on`) clause, verified by its dedicated contract
            // loader; adds no single-threaded resource custody obligation.
            continue;
        }
        if clause.value.kind == SourceContractClauseKind::QuantAlign {
            let align = clause
                .value
                .expression_source
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|n| *n > 0 && n.is_power_of_two())
                .ok_or_else(|| {
                    "quant #align requires a positive power-of-two byte alignment".to_owned()
                })?;
            if simd_align_bytes.is_some() {
                return Err("duplicate `quant #align` clause in the same contract".into());
            }
            simd_align_bytes = Some(align);
            continue;
        }
        if clause.value.kind == SourceContractClauseKind::QuantViaRelation {
            // Card R131-CONST-REFINES-MUT: a prelude relation's enabling
            // (`quant #via RefinesView;`, C04.23.6), read only by
            // `contract_views`; it adds no custody obligation.
            continue;
        }
        if clause.value.kind == SourceContractClauseKind::QuantVariantBlock {
            if quant_variant_block.is_some() {
                return Err("duplicate `quant variant { ... };` block in the same contract".into());
            }
            let parsed = qcore_frontend::quant_variant_block::parse_quant_variant_block_source(
                &format!("quant variant {};", clause.value.expression_source),
            )?;
            quant_variant_block = Some(parsed);
            continue;
        }
        if clause.value.kind == SourceContractClauseKind::QuantLive {
            if descriptor_cell::is_guarded_removal(&clause.value.expression_source) {
                let (holder, retained, guard) =
                    descriptor_cell::guarded_removal_clause(&clause.value.expression_source)?;
                removals.push((holder, retained));
                removal_guards.push(guard);
            } else if descriptor_cell::is_cell_clause(&clause.value.expression_source) {
                cell_clauses.push(descriptor_cell::quant_cell_clause(
                    &clause.value.expression_source,
                )?);
            } else if retained_by::is_removal(&clause.value.expression_source) {
                removals.push(retained_by::removal_clause(
                    &clause.value.expression_source,
                )?);
            } else if member_path::is_member_path(&clause.value.expression_source) {
                member_path_clauses.push(member_path::quant_live_clause(
                    &clause.value.expression_source,
                    aliases,
                )?);
            } else if handoff::binds_a_formal(&clause.value.expression_source) {
                handoff_clauses.push(handoff::quant_live_clause(
                    &clause.value.expression_source,
                    aliases,
                )?);
            } else {
                constructed_clauses.extend(constructed_state::quant_live_clause(
                    &clause.value.expression_source,
                )?);
            }
            continue;
        }
        let requires = clause.value.kind == SourceContractClauseKind::Requires;
        // Card OPENSSL-PROVIDER-PLUGIN: a library version range (§C06.2), at
        // most one per declaration.
        if let Some(range) = crate::library_version::library_version_clause(
            requires,
            &clause.value.expression_source,
        )? {
            if library_version.replace(range).is_some() {
                return Err("a declaration states at most one library version range".into());
            }
            continue;
        }
        // Card CONNECT-ADOPT-DECLARED-DEPENDENCIES (`linkage_contract_v1`,
        // C15.2): the marker, a requirement that adds no obligation. The
        // links are read above; the written form of QUIRIN-AUDIT-CONNECT is
        // retired (QL005).
        crate::contract_dependency::refuse_retired(&clause.value.expression_source)?;
        if crate::contract_dependency::is_marker(requires, &clause.value.expression_source) {
            linkage_markers += 1;
            continue;
        }
        // Card W45-CONTRACT-REVISION-MODE: a revision marker, contract-level (a
        // requirement) or clause-level (wrapping one `ensures normal` clause,
        // which is then read exactly as if written bare).
        let revision_read =
            crate::contract_revision::revision_marker(requires, &clause.value.expression_source)?;
        let written: &str = match &revision_read {
            None => &clause.value.expression_source,
            Some(crate::contract_revision::RevisionMarkerRead::Contract(mode)) => {
                revision.push(qcore_schemas::contract_revision::RevisionMarker {
                    scope: qcore_schemas::contract_revision::RevisionScope::Contract,
                    mode: *mode,
                });
                continue;
            }
            Some(crate::contract_revision::RevisionMarkerRead::Clause { inner, mode }) => {
                revision.push(qcore_schemas::contract_revision::RevisionMarker {
                    scope: qcore_schemas::contract_revision::RevisionScope::Clause {
                        clause: format!("ensures normal {inner}"),
                    },
                    mode: *mode,
                });
                inner
            }
        };
        // Card W45-CONTRACT-DEFERRED-REVIEW: a review marker, contract-level
        // (a requirement) or clause-level (wrapping one `ensures normal`
        // clause, which is then read exactly as if written bare).
        let unwrapped = review_marker(requires, written)?;
        if let Some(ReviewMarker::Clause { inner, .. }) = &unwrapped
            && crate::contract_revision::starts_with_revision_marker(inner)
        {
            return Err(format!(
                "unsupported review marker `{written}`: a marker cannot wrap another marker"
            ));
        }
        let expression: &str = match &unwrapped {
            None => written,
            Some(ReviewMarker::Contract(deferral)) => {
                if !review.is_empty() {
                    return Err(DUPLICATE_REVIEW_MARKER.into());
                }
                review.push(deferral.clone());
                continue;
            }
            Some(ReviewMarker::Clause { inner, deferral }) => {
                if review
                    .iter()
                    .any(|earlier| earlier.scope == ReviewScope::Contract)
                {
                    return Err(DUPLICATE_REVIEW_MARKER.into());
                }
                review.push(deferral.clone());
                inner
            }
        };
        if clause.value.kind == SourceContractClauseKind::Requires {
            if token_kinds(expression)? == token_kinds("resource_contract_v1")? {
                if marker {
                    return Err(format!(
                        "unsupported or duplicate requirement `{expression}`"
                    ));
                }
                marker = true;
                continue;
            }
            // Card W45-FB-BACKLOG-CUSTODY: the checked-specification marker, a
            // contract-level requirement with no argument, at most once.
            if token_kinds(expression)? == token_kinds(BODY_CHECKED_MARKER)? {
                if body_checked {
                    return Err(format!("duplicate requirement `{expression}`"));
                }
                body_checked = true;
                continue;
            }
            // Card W47-LOOP-OWNER-CONTRACTS: the loop-owner obligation, at
            // most once, naming a pointer parameter.
            if let Some((parameter, operation)) = loop_owner_clause(expression)? {
                if loop_owner.is_some() {
                    return Err(format!("duplicate requirement `{expression}`"));
                }
                let parameter = index(&parameter)?;
                if !POINTER_ABI_TYPES.contains(&parameter_types[parameter].as_str()) {
                    return Err(format!(
                        "a loop-owner obligation names an instance pointer, not `{}`",
                        decl.parameters[parameter].name.value
                    ));
                }
                loop_owner = Some(DeclaredLoopOwner {
                    parameter,
                    operation,
                });
                continue;
            }
            // Card W47-CONDVAR-JOIN-PUBLICATION: the thread-synchronization
            // obligation, at most once; a condvar and a mutex are pointer
            // parameters, a joined thread a scalar one.
            if let Some((objects, operation)) = thread_sync_clause(expression)? {
                if thread_sync.is_some() {
                    return Err(format!("duplicate requirement `{expression}`"));
                }
                thread_sync = Some(thread_sync_declaration(
                    decl,
                    &parameter_types,
                    &objects,
                    operation,
                    |name| index(name),
                )?);
                continue;
            }
            // Card W47-FLB-LIB-LIFECYCLE: the lifecycle obligation, at most
            // once, naming the context pointer.
            if let Some((parameter, operation)) = lifecycle_clause(expression)? {
                if lifecycle.is_some() {
                    return Err(format!("duplicate requirement `{expression}`"));
                }
                let parameter = index(&parameter)?;
                if parameter_types[parameter] != "ptr<mut, u8>" {
                    return Err(format!(
                        "a lifecycle obligation names a context pointer, not `{}`",
                        decl.parameters[parameter].name.value
                    ));
                }
                lifecycle = Some(DeclaredLifecycle {
                    parameter,
                    operation,
                });
                continue;
            }
            // Card LERI-HELD-FORMAL-LINK-OBLIGATION (§C04.8, gateway rule 91
            // (5)): an entry link precondition, at most once per parameter;
            // validated below with the container clauses.
            if token_kinds(expression)?.first()
                == Some(&TokenKind::Word(counted_users::LINKS_VALID.to_owned()))
            {
                let words = predicate_call(expression)?;
                let words = words.iter().map(String::as_str).collect::<Vec<_>>();
                counted_users::record_link_precondition(
                    &mut collected,
                    &words,
                    expression,
                    &index,
                )?;
                continue;
            }
            // Card CG22-OP-CALLBACKS-AND-SERVED-QUEUES (§C04.19.2): the
            // discriminant of a type-switched release; validated below with
            // its arms.
            if let Some(written) = arm_release::discriminant_clause(expression)? {
                discriminants.push(written);
                continue;
            }
            // Card VERDICT-CONTRACT-DEPENDENCIES: a named premise, at most
            // once per name. It narrows nothing and widens nothing: it names
            // an assumption the declaration rests on, for the report.
            if crate::hypothesis::is_clause(expression)
                || crate::premise_flow::is_clause(expression)
                || crate::contract_lifecycle::is_clause(expression)
                || crate::guarded_decomposition::is_source_clause(expression)
            {
                continue;
            }
            if let Some(premise) = premise_clause(expression)? {
                if premises
                    .iter()
                    .any(|declared: &DeclaredPremise| declared.name == premise.name)
                {
                    return Err(format!(
                        "duplicate premise `{}`: a declaration names each premise once",
                        premise.name
                    ));
                }
                premises.push(premise);
                continue;
            }
            // Card HASH-CLAUSE. The only other admitted precondition: the
            // declaration applies at a call site only if the actual at the
            // named parameter is exactly the named literal. Anything else is
            // still an unsupported requirement, so the whole module rejects.
            let (parameter, literal) = literal_argument_clause(expression)?;
            let parameter = index(&parameter)?;
            if literal_arguments
                .iter()
                .any(|declared| declared.parameter == parameter)
            {
                return Err(format!(
                    "duplicate literal-argument premise for {}",
                    decl.parameters[parameter].name.value
                ));
            }
            let pointer = matches!(
                token_kinds(&decl.parameters[parameter].type_source)?.first(),
                Some(TokenKind::Word(word)) if word == "ptr" || word == "fnptr"
            );
            // Card FQ-35 (§C04.5): the non-null arm names a pointer
            // parameter, and only an object pointer: a function pointer
            // actual is a designator this arm does not read.
            let nonnull = literal == [NONNULL_ARGUMENT_WORD];
            if nonnull
                && !matches!(
                    token_kinds(&decl.parameters[parameter].type_source)?.first(),
                    Some(TokenKind::Word(word)) if word == "ptr"
                )
            {
                return Err(format!(
                    "the non-null literal-argument premise names a `ptr` parameter, not {}",
                    decl.parameters[parameter].name.value
                ));
            }
            literal_arguments.push(DeclaredLiteralArgument {
                parameter,
                literal,
                pointer,
                nonnull,
            });
            continue;
        }
        // Card MK-EVENT-DESCRIPTOR-QUANT (§C04.6.2, rule 38): a release
        // guarded by a member equality, and the member-cell words of the lower
        // level, read before every other guarded or dotted clause.
        if let Some(release) = descriptor_cell::guarded_release(expression)? {
            cell_releases.push(release);
            continue;
        }
        if let Some(written) = descriptor_cell::lower_clause(expression)? {
            cell_clauses.push(written);
            continue;
        }
        // Card CG22-OP-CALLBACKS-AND-SERVED-QUEUES (§C04.19.2): an arm
        // clause, guarded by `when FIELD == VALUE` or `otherwise`, read before
        // the retention guard (which refuses every other guarded clause).
        if let Some(written) = arm_release::arm_clause(expression)? {
            arm_clauses.push(written);
            continue;
        }
        // Card OP-CONSTRUCTOR-DECLARATIONS (§C04.19.4): the discriminant set
        // at construction and a member registration, whose dotted member the
        // identifier-only predicate reader does not read.
        if let Some(written) = constructed_state::ensures_clause(expression)? {
            constructed_clauses.push(written);
            continue;
        }
        // Card CG22-OP-CALLBACKS-AND-SERVED-QUEUES (§C04.19.3): a member
        // invocation, whose dotted member the identifier-only predicate reader
        // does not read.
        // Card RULE50-CONSUMER-COMPOSITION (gateway rule 51, §C04.19.6): the
        // helper that takes a stale path's object, whose dotted path the
        // identifier-only predicate reader does not read.
        if let Some(written) = member_path::helper_clause(expression)? {
            member_helper_clauses.push(written);
            continue;
        }
        // Card O00-CHUNK-BACKEND-CONSTRUCTORS (§C04.34): a published result,
        // whose dotted member the identifier-only reader does not read.
        if let Some(written) = published_result::clause(expression)? {
            published_clauses.push(written);
            continue;
        }
        if let Some(written) = callback::member_clause(expression)? {
            if written.keyword == callback::MEMBER_INVOKED && written.by_id.is_none() {
                callback_member_raw.push(expression.to_owned());
            }
            callback_clauses.push(written);
            continue;
        }
        // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION (§C04.14, rule 12t):
        // a retention whose holder is a path below a formal.
        if let Some(written) = retained_by::path_clause(expression)? {
            path_retentions.push(written);
            continue;
        }
        // Card W43-ABI-ENUM-AND-CONST-PP (§C04.14.1, rule 12w): a guarded
        // clause, `CLAUSE when X OP K`. Only a retention takes a guard; any
        // other guarded clause, and any other use of `when`, rejects.
        if let Some((guarded, guard)) = retained_by::split_guard(expression)? {
            match predicate_call(guarded)?.as_slice() {
                [name, p, h] if name == retained_by::RETAINED_BY => {
                    retentions.push((p.clone(), h.clone(), false, Some(guard)));
                    continue;
                }
                [name, p, h, qualifier]
                    if name == retained_by::RETAINED_BY && qualifier == "nullable" =>
                {
                    retentions.push((p.clone(), h.clone(), true, Some(guard)));
                    continue;
                }
                _ => {
                    return Err(format!(
                        "a guard stands only on `{}`: `{expression}`",
                        retained_by::RETAINED_BY
                    ));
                }
            }
        }
        // Card OUT-PARAM-ON-RETURN-INIT (§C04.13.3): a return-correlated
        // write is no custody disposition, so it is read before one.
        if let Some(written) = relational::written_clause(expression)? {
            written_clauses.push(written);
            continue;
        }
        // Card CG23-RELATIONAL-POSTCONDITIONS: a return-code disposition
        // (§C04.13), read before the identifier-only predicate reader.
        if let Some(disposition) = relational::clause(expression)? {
            if disposition
                .1
                .trim_start()
                .starts_with(crate::callback_return_out::OUT_PARAM_PREDICATE)
            {
                return_out_raw.push(expression.to_owned());
            }
            conditional.push(disposition);
            continue;
        }
        // Card W45-FB-RETRY-LIFETIME: the counted-user and container clauses
        // (§C04.7, §C04.8). The exit clause carries a value, so it is read
        // before the identifier-only predicate reader.
        if let Some(clause) = counted_users::parse(None, expression)? {
            counted_users::record(&mut collected, clause, &index)?;
            continue;
        }
        if let Some(written) = slot_move::parse_raw(expression)? {
            slot_clauses.push(written);
            continue;
        }
        // Card S3 (Rule 11rb, §C04.27, `QCore.FieldInvarianceAcrossCall`):
        // `resource_field_unchanged(p, field.path)` carries a dotted field
        // path, so it is read before the identifier-only `predicate_call`.
        if expression
            .trim_start()
            .strip_prefix(crate::field_invariance::PREDICATE_NAME)
            .is_some_and(|rest| rest.trim_start().starts_with('('))
        {
            let param_names: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.name.value.as_str())
                .collect();
            let param_types: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.type_source.as_str())
                .collect();
            let parsed = crate::field_invariance::parse_field_invariance_clause(
                expression,
                &param_names,
                &param_types,
            )
            .map_err(|err| err.to_string())?;
            if field_unchanged.iter().any(|existing| {
                existing.param_index == parsed.param_index
                    && existing.field_path == parsed.field_path
            }) {
                return Err(format!(
                    "duplicate `{}` for parameter `{}` field `{}`",
                    crate::field_invariance::PREDICATE_NAME,
                    param_names[parsed.param_index],
                    parsed.dotted_path()
                ));
            }
            field_unchanged.push(qcore_schemas::contract::FieldUnchangedEffect {
                param_index: parsed.param_index,
                field_path: parsed.field_path,
            });
            continue;
        }
        // Card U11 / Z1 (§C04.24.2 / §C04.32, `QCore.StructFieldArenaReturn`):
        // `resource_return_arena_or_owned(param.field, nullable|nonnull)`
        // carries a dotted `param.field` path, so it is read before the
        // identifier-only `predicate_call`. Bare `param` (without `.`) falls
        // through to Card U3 (§C04.24) below.
        if let Some(after_pred) = expression
            .trim_start()
            .strip_prefix(crate::struct_field_arena::PREDICATE_NAME)
            && let Some(after_open) = after_pred.trim_start().strip_prefix('(')
            && after_open
                .split(',')
                .next()
                .is_some_and(|first_arg| first_arg.contains('.'))
        {
            let param_names: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.name.value.as_str())
                .collect();
            let param_types: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.type_source.as_str())
                .collect();
            let parsed = crate::struct_field_arena::parse_struct_field_arena_clause(
                expression,
                &param_names,
                &param_types,
            )
            .map_err(|err| err.to_string())?;
            if result.replace(ResourceReturnMode::None).is_some() {
                return Err("duplicate result mode".into());
            }
            result_word = Some(ValidityWord::Pointer);
            struct_field_arena_return =
                Some(qcore_schemas::contract::StructFieldArenaReturnEffect {
                    base_param: parsed.base_param,
                    field_name: parsed.field_name,
                    nullable: parsed.nullable,
                });
            continue;
        }
        // Card U13 / AA1 (§C04.15.2 / §C04.33, `QCore.MultiParentBorrow`):
        // `resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`.
        if let Some(after_pred) = expression
            .trim_start()
            .strip_prefix(crate::multi_parent_borrow::PREDICATE_NAME)
            && after_pred.trim_start().starts_with('(')
        {
            let param_names: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.name.value.as_str())
                .collect();
            let param_types: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.type_source.as_str())
                .collect();
            let parsed = crate::multi_parent_borrow::parse_multi_parent_borrow_clause(
                expression,
                &param_names,
                &param_types,
            )
            .map_err(|err| err.to_string())?;
            if result.replace(ResourceReturnMode::None).is_some() {
                return Err("duplicate result mode".into());
            }
            result_word = Some(ValidityWord::Pointer);
            multi_parent_borrow = Some(qcore_schemas::contract::MultiParentBorrowEffect {
                parent_params: parsed.parent_params,
                nullable: parsed.nullable,
            });
            continue;
        }
        // Card CUSTODY-BREAKAGE-ERRNO-WRITE-SET (gateway rule 5h):
        // `resource_errno_no_store()`, `resource_errno_no_store_on_success()`,
        // or `resource_errno_may_store(K1, ...)`. Read before `predicate_call`
        // because `resource_errno_may_store` carries decimal integer literals.
        if crate::errno_write_set::is_errno_write_set_clause(expression) {
            let parsed = crate::errno_write_set::parse_errno_write_set_clause(expression)?;
            if errno_write_set.replace(parsed).is_some() {
                return Err("duplicate or conflicting errno write-set clause".into());
            }
            continue;
        }
        // Card U15 / Y1 (§C04.25.2 / §C04.31, `QCore.ConditionalRelease`):
        // `resource_released_on_return(p, eq|ne|ge|gt|le|lt, val, nullable|nonnull)`
        // carries a signed integer threshold literal, so it is read before the
        // identifier-only `predicate_call`.
        if expression
            .trim_start()
            .strip_prefix(crate::conditional_release::PREDICATE_NAME)
            .is_some_and(|rest| rest.trim_start().starts_with('('))
        {
            let param_names: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.name.value.as_str())
                .collect();
            let param_types: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.type_source.as_str())
                .collect();
            let return_type = decl
                .result_type
                .as_ref()
                .map_or("", |result| result.source.as_str());
            let parsed = crate::conditional_release::parse_conditional_release_clause(
                expression,
                &param_names,
                &param_types,
                return_type,
            )
            .map_err(|err| err.to_string())?;
            if conditional_releases
                .iter()
                .any(|existing| existing.param_index == parsed.param_index)
            {
                return Err(format!(
                    "duplicate `{}` for parameter `{}`",
                    crate::conditional_release::PREDICATE_NAME,
                    param_names[parsed.param_index]
                ));
            }
            let op = match parsed.op {
                crate::conditional_release::CmpOp::Eq => {
                    qcore_schemas::relational_post::RelationOp::Eq
                }
                crate::conditional_release::CmpOp::Ne => {
                    qcore_schemas::relational_post::RelationOp::Ne
                }
                crate::conditional_release::CmpOp::Ge => {
                    qcore_schemas::relational_post::RelationOp::Ge
                }
                crate::conditional_release::CmpOp::Gt => {
                    qcore_schemas::relational_post::RelationOp::Gt
                }
                crate::conditional_release::CmpOp::Le => {
                    qcore_schemas::relational_post::RelationOp::Le
                }
                crate::conditional_release::CmpOp::Lt => {
                    qcore_schemas::relational_post::RelationOp::Lt
                }
            };
            conditional_releases.push(qcore_schemas::contract::ConditionalReleaseEffect {
                param_index: parsed.param_index,
                return_relation: qcore_schemas::relational_post::ReturnRelation::new(
                    op,
                    parsed.threshold,
                ),
                nullable: matches!(
                    parsed.nullability,
                    crate::conditional_release::Nullability::Nullable
                ),
            });
            continue;
        }
        let words = predicate_call(expression)?;
        let words = words.iter().map(String::as_str).collect::<Vec<_>>();
        if let Some(clause) = counted_users::parse(Some(&words), expression)? {
            counted_users::record(&mut collected, clause, &index)?;
            continue;
        }
        // Card CALLEE-RETENTION-CLASS1 (§C04.14): the retention clauses, read
        // before the three-word parameter predicates; validated below once
        // every mode is read.
        match words.as_slice() {
            [retained_by::RETAINED_BY, p, h] => {
                retentions.push(((*p).to_owned(), (*h).to_owned(), false, None));
                continue;
            }
            [retained_by::RETAINED_BY, p, h, "nullable"] => {
                retentions.push(((*p).to_owned(), (*h).to_owned(), true, None));
                continue;
            }
            [retained_by::HOLDER_RESET, h] => {
                resets.push((*h).to_owned());
                continue;
            }
            // Card R130-INSTANCE-TRAIT (§C04.23.4): validated below once every
            // retaining clause is read.
            [registration::REGISTERED, t, o, l, d] => {
                registrations.push([
                    (*t).to_owned(),
                    (*o).to_owned(),
                    (*l).to_owned(),
                    (*d).to_owned(),
                ]);
                continue;
            }
            [registration::REGISTERED_SLOT, p, f] => {
                registered_slots.push(((*p).to_owned(), (*f).to_owned()));
                continue;
            }
            _ => {}
        }
        // Card SLOT-MOVE-AND-INTERIOR-BORROW (§C04.15, §C04.16): the slot
        // clauses, read before the parameter predicates; validated below once
        // every mode is read.
        if let Some(written) = slot_move::clause(&words) {
            slot_clauses.push(written);
            continue;
        }
        // Card REFCOUNT-RESOURCE-KIND (§C04.17): the reference clauses, read
        // before the parameter predicates; validated below once every mode is
        // read.
        if let Some(written) = reference_count::clause(&words) {
            reference_clauses.push(written);
            continue;
        }
        // Card CG22-CALLBACK-REGISTRY-CONTRACT (§C04.19): the callback
        // clauses, read before the parameter predicates; validated below once
        // every mode is read.
        if let Some(written) = callback::clause(&words) {
            callback_clauses.push(written);
            continue;
        }
        // The variadic data tail is a *whole-declaration* fact, not a parameter
        // or result mode: it says what the arguments the declaration does not
        // name carry. It takes no argument (a tail has no index to point at)
        // and, like every other clause, may occur at most once.
        // Card OUT-PARAM-UNCONDITIONAL-WRITERS (§C04.2): the callee stores a
        // complete plain value through `p` on every normal return. Checked
        // against the position's mode and type once every mode is read.
        if let ["resource_written", p] = words.as_slice() {
            let param_index = index(p)?;
            if !written_slots.insert(param_index) {
                return Err(format!("duplicate `resource_written` for parameter `{p}`"));
            }
            continue;
        }
        if let ["resource_confined_writes", p] = words.as_slice() {
            let param_index = index(p)?;
            if !confined_writes.insert(param_index) {
                return Err(format!(
                    "duplicate `resource_confined_writes` for parameter `{p}`"
                ));
            }
            continue;
        }
        // Card REALLOC-CO-ACTUAL-TOLERANT-CALLEES (rule 109): the callee reads
        // or tolerates `p` before freeing the reallocated object (or `p` is a
        // pre-call scalar value). Checked against the result and parameter
        // modes once every mode is read.
        if let ["resource_realloc_reads_before_free", p] = words.as_slice() {
            let param_index = index(p)?;
            if !realloc_reads_before_free.insert(param_index) {
                return Err(format!(
                    "duplicate `resource_realloc_reads_before_free` for parameter `{p}`"
                ));
            }
            continue;
        }
        if let [
            keyword @ ("resource_interior_limited_init"
            | "resource_interior_limited_owned"
            | "resource_interior_limited_released"),
            p,
            member,
        ] = words.as_slice()
        {
            let param_index = index(p)?;
            let is_ident = !member.is_empty()
                && member.bytes().enumerate().all(|(i, b)| {
                    b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit())
                });
            if !is_ident {
                return Err(format!(
                    "`{keyword}` requires a C member identifier, not `{member}`"
                ));
            }
            let effect = match *keyword {
                "resource_interior_limited_init" => {
                    qcore_schemas::contract::InteriorLimitedEffect::Init {
                        parameter: param_index,
                        member: (*member).to_owned(),
                    }
                }
                "resource_interior_limited_owned" => {
                    qcore_schemas::contract::InteriorLimitedEffect::Owned {
                        parameter: param_index,
                        member: (*member).to_owned(),
                    }
                }
                _ => qcore_schemas::contract::InteriorLimitedEffect::Released {
                    parameter: param_index,
                    member: (*member).to_owned(),
                },
            };
            if interior_limited.contains(&effect) {
                return Err(format!(
                    "duplicate `{keyword}` for parameter `{p}` member `{member}`"
                ));
            }
            interior_limited.push(effect);
            continue;
        }
        // Card U5 (§C04.26, `QCore.MemberSlotOutParam`):
        // `resource_member_out(p, field, nullable|nonnull)` declares that the
        // callee writes a fresh owned allocation into `p->field`, transferring
        // custody to `p`.
        if words.first().copied() == Some(crate::member_slot_out::PREDICATE_NAME) {
            let param_names: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.name.value.as_str())
                .collect();
            let param_types: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.type_source.as_str())
                .collect();
            let parsed = crate::member_slot_out::parse_member_slot_out_clause(
                expression,
                &param_names,
                &param_types,
            )
            .map_err(|err| err.to_string())?;
            if member_slot_outs.iter().any(|existing| {
                existing.parameter == parsed.parameter && existing.field == parsed.field
            }) {
                return Err(format!(
                    "duplicate `{}` for parameter `{}` field `{}`",
                    crate::member_slot_out::PREDICATE_NAME,
                    param_names[parsed.parameter],
                    parsed.field
                ));
            }
            member_slot_outs.push(qcore_schemas::contract::MemberSlotOutEffect {
                parameter: parsed.parameter,
                field: parsed.field,
                nullable: parsed.nullable,
            });
            continue;
        }
        // Card U12 (§C04.14.3 / §C04.28, `QCore.PtrNullnessHandoff`):
        // `resource_consumed_on_nonnull_result(p, nullable|nonnull)` declares
        // that `p` is consumed iff the pointer return value is non-null, and
        // remains caller-owned when the return value is `NULL`.
        if words.first().copied() == Some(crate::ptr_nullness_handoff::PREDICATE_NAME) {
            let param_names: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.name.value.as_str())
                .collect();
            let param_types: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.type_source.as_str())
                .collect();
            let return_type = decl
                .result_type
                .as_ref()
                .map_or("", |result| result.source.as_str());
            let parsed = crate::ptr_nullness_handoff::parse_ptr_nullness_handoff_clause(
                expression,
                &param_names,
                &param_types,
                return_type,
            )
            .map_err(|err| err.to_string())?;
            if ptr_nullness_handoffs
                .iter()
                .any(|existing| existing.param_index == parsed.param_index)
            {
                return Err(format!(
                    "duplicate `{}` for parameter `{}`",
                    crate::ptr_nullness_handoff::PREDICATE_NAME,
                    param_names[parsed.param_index]
                ));
            }
            ptr_nullness_handoffs.push(qcore_schemas::contract::PtrNullnessHandoffEffect {
                param_index: parsed.param_index,
                nullable: matches!(
                    parsed.nullability,
                    crate::ptr_nullness_handoff::Nullability::Nullable
                ),
            });
            continue;
        }
        // Card V1 (§C04.29, `QCore.EventLoopConcurrency`):
        // `resource_event_registered(evl, owner)` and
        // `resource_event_unregistered(evl, owner)` declare event-loop
        // registration custody transitions for `owner` on event loop `evl`.
        if matches!(
            words.first().copied(),
            Some(
                crate::event_loop_concurrency::PREDICATE_EVENT_REGISTERED
                    | crate::event_loop_concurrency::PREDICATE_EVENT_UNREGISTERED
            )
        ) {
            let param_names: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.name.value.as_str())
                .collect();
            let param_types: Vec<&str> = decl
                .parameters
                .iter()
                .map(|p| p.type_source.as_str())
                .collect();
            let parsed = crate::event_loop_concurrency::parse_event_loop_concurrency_clause(
                expression,
                &param_names,
                &param_types,
            )
            .map_err(|err| err.to_string())?;
            let effect = match parsed {
                crate::event_loop_concurrency::EventLoopConcurrencyClause::EventRegistered {
                    evl_param,
                    owner_param,
                    ..
                } => qcore_schemas::contract::EventRegistrationEffect {
                    loop_param: evl_param,
                    owner_param,
                    op: qcore_schemas::contract::EventRegistrationOp::Register,
                },
                crate::event_loop_concurrency::EventLoopConcurrencyClause::EventUnregistered {
                    evl_param,
                    owner_param,
                    ..
                } => qcore_schemas::contract::EventRegistrationEffect {
                    loop_param: evl_param,
                    owner_param,
                    op: qcore_schemas::contract::EventRegistrationOp::Unregister,
                },
                crate::event_loop_concurrency::EventLoopConcurrencyClause::ChannelSync {
                    ..
                } => {
                    return Err(
                        "unexpected `concurrency_channel_sync` in event-registration parser".into(),
                    );
                }
            };
            if event_registrations.iter().any(|existing| {
                existing.loop_param == effect.loop_param
                    && existing.owner_param == effect.owner_param
            }) {
                return Err(format!(
                    "duplicate event-loop registration clause for (`{}`, `{}`)",
                    param_names[effect.loop_param], param_names[effect.owner_param]
                ));
            }
            event_registrations.push(effect);
            continue;
        }
        if words.as_slice() == ["resource_variadic_data_tail"] {
            if variadic_data_tail {
                return Err("duplicate variadic data tail".into());
            }
            variadic_data_tail = true;
            continue;
        }
        // Card CG26-VARIADICS: the borrowed tail states that every trailing
        // argument is `Borrowed` (no custody taken, no pointer retained), so a
        // consumer may read a tracked identity there as a borrow. It is the
        // data tail strengthened, never beside it: one spelling per meaning.
        if words.as_slice() == ["resource_variadic_borrowed_tail"] {
            if variadic_data_tail {
                return Err("duplicate variadic data tail".into());
            }
            variadic_data_tail = true;
            variadic_borrowed_tail = true;
            continue;
        }
        // Card CG21-CALL-EXITS-AND-BOUNDARIES: the no-return exit, a
        // whole-declaration fact like the tail; its premises are checked once
        // every mode is read, below.
        if words.as_slice() == ["resource_no_return"] {
            if no_return {
                return Err("duplicate no-return exit".into());
            }
            if non_local_exit {
                return Err(
                    "resource_no_return() and resource_non_local_exit() are mutually exclusive"
                        .into(),
                );
            }
            no_return = true;
            continue;
        }
        if words.as_slice() == ["resource_non_local_exit"] {
            if non_local_exit {
                return Err("duplicate non-local exit".into());
            }
            if no_return {
                return Err(
                    "resource_no_return() and resource_non_local_exit() are mutually exclusive"
                        .into(),
                );
            }
            non_local_exit = true;
            continue;
        }
        // Card W43-DESCRIPTOR-RESOURCE-TRACKING: the two kind clauses. Heap is
        // spelled by the absence of a clause, so `heap` itself is refused: one
        // spelling per meaning.
        match words.as_slice() {
            ["resource_kind", p, kind] => {
                let kind = declared_kind(kind)?;
                if parameter_kinds[index(p)?].replace(kind).is_some() {
                    return Err(format!("duplicate kind for {p}"));
                }
                continue;
            }
            [in_place::FAILURE_USE, p, kind] => {
                let kind = declared_kind(kind)?;
                if failure_uses[index(p)?].replace(kind).is_some() {
                    return Err(format!("duplicate failure use for {p}"));
                }
                continue;
            }
            ["resource_return_kind", kind] => {
                let kind = declared_result_kind(kind)?;
                if result_kind.replace(kind).is_some() {
                    return Err("duplicate result kind".into());
                }
                continue;
            }
            _ => {}
        }
        let return_mode = match words.as_slice() {
            ["resource_return_none"] => Some((ResourceReturnMode::None, None)),
            // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS (§C04.3.6): the slot's
            // pointee after the call, or NULL. The custody contract's result
            // owns nothing (`None`); the slot clause carries the relation and
            // is validated with it below.
            [slot_move::RETURN_SLOT_POINTEE, slot] => {
                slot_result = Some((*slot).to_owned());
                Some((ResourceReturnMode::None, None))
            }
            ["resource_return_owned", null] => {
                let (nullable, word) = validity(null)?;
                Some((ResourceReturnMode::Owned { nullable }, Some(word)))
            }
            // Card R130-CFL-ARENA-EXT (§C04.3.7): the heap arm's reading is
            // `Owned`; the selecting parameter rides beside it and moves the
            // declaration out of the function map.
            [OWNED_UNLESS, parameter, null] => {
                let (nullable, word) = validity(null)?;
                owned_unless = Some(index(parameter)?);
                Some((ResourceReturnMode::Owned { nullable }, Some(word)))
            }
            // Card U3 (§C04.24): arena-conditional return custody
            // (`resource_return_arena_or_owned(arena, nullable|nonnull)`).
            [crate::arena_conditional::PREDICATE_NAME, ..] => {
                let param_names: Vec<&str> = decl
                    .parameters
                    .iter()
                    .map(|p| p.name.value.as_str())
                    .collect();
                let param_types: Vec<&str> = decl
                    .parameters
                    .iter()
                    .map(|p| p.type_source.as_str())
                    .collect();
                let parsed = crate::arena_conditional::parse_arena_conditional_clause(
                    expression,
                    &param_names,
                    &param_types,
                )
                .map_err(|err| err.to_string())?;
                Some((
                    ResourceReturnMode::ArenaOrOwned {
                        arena_param: parsed.arena_param,
                        nullable: parsed.nullable,
                    },
                    Some(ValidityWord::Pointer),
                ))
            }
            ["resource_return_removed", parameter, null] => {
                let (nullable, word) = validity(null)?;
                Some((
                    ResourceReturnMode::Removed {
                        parameter: index(parameter)?,
                        nullable,
                    },
                    Some(word),
                ))
            }
            ["resource_return_reallocated", parameter, null] => {
                let (nullable, word) = validity(null)?;
                Some((
                    ResourceReturnMode::Reallocated {
                        parameter: index(parameter)?,
                        nullable,
                    },
                    Some(word),
                ))
            }
            // Card W43-LIBC-RESULT-ALIAS. `const_dropped` is decided below,
            // from the declared types, once the whole signature is known.
            // Card SLOT-MOVE-AND-INTERIOR-BORROW (§C04.3.4): the borrowed
            // result of class 8 is the same mode at the `Borrowed` extent.
            [
                name @ ("resource_return_alias"
                | "resource_return_interior"
                | slot_move::RETURN_BORROWED_FROM),
                parameter,
                null,
            ] => {
                let (nullable, word) = validity(null)?;
                Some((
                    ResourceReturnMode::Derived {
                        parameter: index(parameter)?,
                        extent: match *name {
                            "resource_return_alias" => DerivedExtent::Exact,
                            "resource_return_interior" => DerivedExtent::Interior,
                            _ => DerivedExtent::Borrowed,
                        },
                        nullable,
                        const_dropped: false,
                    },
                    Some(word),
                ))
            }
            _ => None,
        };
        if let Some((mode, word)) = return_mode {
            if result.replace(mode).is_some() {
                return Err("duplicate result mode".into());
            }
            result_word = word;
            continue;
        }
        let (parameter, mode, word) = match words.as_slice() {
            ["resource_borrowed", _] | [_, _, _] => plain_parameter_predicate(&words, expression)?,
            [
                name @ ("resource_stored" | "resource_removed"),
                p,
                owner,
                null,
            ] => {
                let owner_parameter = index(owner)?;
                let (nullable, word) = validity(null)?;
                (
                    *p,
                    if *name == "resource_stored" {
                        ResourceParameterMode::Stored {
                            owner_parameter,
                            nullable,
                        }
                    } else {
                        ResourceParameterMode::Removed {
                            owner_parameter,
                            nullable,
                        }
                    },
                    Some(word),
                )
            }
            _ => return Err(format!("unsupported predicate `{expression}`")),
        };
        let position = index(parameter)?;
        if parameters[position].replace(mode).is_some() {
            return Err(format!("duplicate mode for {parameter}"));
        }
        parameter_words[position] = word;
    }
    if !marker {
        return Err("missing resource_contract_v1 requirement".into());
    }
    let result = result.ok_or("missing result mode")?;
    let quant_variant = if let Some(parsed_qv) = quant_variant_block {
        use crate::quant_variant_loader::{
            DeclContext, LoweredVariantFragment, ParamSig, VariantArmInput, VariantFragmentInput,
            lower_quant_variant_block,
        };
        use qcore_frontend::quant_variant_block::ParsedQuantVariantFragment;
        use qcore_schemas::quant_variant_contract::{
            QuantVariantArm, QuantVariantContract, QuantVariantFragment,
        };

        if !review.is_empty() {
            return Err("quant variant block cannot be combined with a review marker".into());
        }
        if result != ResourceReturnMode::None {
            return Err("quant variant block requires `resource_return_none()`".into());
        }
        let ctx = DeclContext {
            fn_name: decl.name.clone(),
            return_is_signed_int: matches!(return_type, "i32" | "i64"),
            params: decl
                .parameters
                .iter()
                .zip(parameter_types.iter())
                .map(|(p, ty)| ParamSig {
                    name: p.name.value.clone(),
                    is_mut_ptr: ty.starts_with("ptr<mut, "),
                    is_out_ptr_slot: matches!(
                        ty.as_str(),
                        "ptr<mut, ptr<mut, u8>>" | "ptr<mut, ptr<const, u8>>"
                    ),
                })
                .collect(),
            has_no_return: no_return || non_local_exit,
            has_existing_relational: !conditional.is_empty(),
        };
        let arm_inputs: Vec<VariantArmInput> = parsed_qv
            .arms
            .into_iter()
            .map(|arm| VariantArmInput {
                relation: arm.relation,
                fragment: match arm.fragment {
                    ParsedQuantVariantFragment::None => VariantFragmentInput::None,
                    ParsedQuantVariantFragment::Custody(p) => VariantFragmentInput::Custody(p),
                    ParsedQuantVariantFragment::Out { param, nullable } => {
                        VariantFragmentInput::Out { param, nullable }
                    }
                    ParsedQuantVariantFragment::Written(p) => VariantFragmentInput::Written(p),
                },
            })
            .collect();
        let lowered = lower_quant_variant_block(&ctx, &arm_inputs)?;
        if let Some(subject_idx) = lowered.subject_param {
            match parameters[subject_idx] {
                None => parameters[subject_idx] = Some(ResourceParameterMode::Borrowed),
                Some(ResourceParameterMode::Borrowed) => {}
                Some(_) => {
                    return Err(
                        "quant variant subject parameter may not declare a conflicting custody mode"
                            .into(),
                    );
                }
            }
        }
        let qv_contract = QuantVariantContract {
            subject_param: lowered.subject_param,
            arms: lowered
                .arms
                .into_iter()
                .map(|arm| QuantVariantArm {
                    relation: arm.relation,
                    fragment: match arm.fragment {
                        LoweredVariantFragment::None => QuantVariantFragment::None,
                        LoweredVariantFragment::Custody { param_index } => {
                            QuantVariantFragment::Custody { param: param_index }
                        }
                        LoweredVariantFragment::Out {
                            param_index,
                            nullable,
                        } => QuantVariantFragment::Out {
                            param: param_index,
                            nullable,
                        },
                        LoweredVariantFragment::Written { param_index } => {
                            QuantVariantFragment::Written { param: param_index }
                        }
                    },
                })
                .collect(),
            base_contract: lowered.base_contract,
        };
        qv_contract.validate_partition()?;
        Some(qv_contract)
    } else {
        None
    };
    // Card MK-EVENT-DESCRIPTOR-QUANT (§C04.6.2, rule 38): a slot cell's lower
    // level (its kind and its two return-code dispositions), a slot binder's
    // kind, and a guarded release's kind are the cell's, not a position's:
    // they move into the cell clauses, and the formal's custody mode is
    // `resource_borrowed` (the route applies the cell's effect).
    {
        let slots = descriptor_cell::slot_binders(&cell_clauses);
        for (position, parameter) in decl.parameters.iter().enumerate() {
            let name = parameter.name.value.as_str();
            let Some(kind) = parameter_kinds[position] else {
                continue;
            };
            if cell_releases.iter().any(|(released, _)| released == name) {
                if kind != ResourceKind::Descriptor || parameters[position].is_some() {
                    return Err(format!(
                        "quant-live-cell-equality: a guarded release of `{name}` states its kind \
                         `descriptor` and no other mode"
                    ));
                }
                parameter_kinds[position] = None;
                parameters[position] = Some(ResourceParameterMode::Borrowed);
                continue;
            }
            if slots.iter().any(|slot| slot == name) {
                cell_clauses.push(descriptor_cell::Written::Kind {
                    binder: name.to_owned(),
                    place: descriptor_cell::WrittenPlace::Pointee,
                    kind,
                    text: format!("resource_kind({name}, {kind:?})"),
                });
                parameter_kinds[position] = None;
                continue;
            }
            if parameter_types[position] != "ptr<mut, u8>" || parameters[position].is_some() {
                continue;
            }
            let mut dispositions = Vec::new();
            for (at, (relation, inner)) in conditional.iter().enumerate() {
                let words = predicate_call(inner)?;
                if words.get(1).map(String::as_str) == Some(name) {
                    dispositions.push((at, *relation, inner.clone()));
                }
            }
            if let Some(written) = descriptor_cell::slot_lower_level(name, kind, &dispositions) {
                for (at, ..) in dispositions.iter().rev() {
                    conditional.remove(*at);
                }
                cell_clauses.extend(written);
                parameter_kinds[position] = None;
                parameters[position] = Some(ResourceParameterMode::Borrowed);
            }
        }
        for (released, _) in &cell_releases {
            let position = index(released)?;
            if parameters[position].is_none() {
                return Err(format!(
                    "quant-live-cell-equality: a guarded release of `{released}` states its kind \
                     `descriptor`"
                ));
            }
        }
    }
    // Card FQ-34 (OPENSSL-DESCRIPTOR-RETENTION, §C04.14, rule 12t): the kind
    // of a retained `i32` borrowed position is the retention's, not the
    // position's: a borrowed position carries no obligation, so the kind
    // moves into the retention (`Retention::descriptor`), and the custody
    // contract keeps the plain borrowed `i32` every other consumer reads. A
    // kind on any other borrowed position still rejects (`check_kinds`).
    let mut retained_descriptors = BTreeSet::new();
    for (retained, _, _, _) in &retentions {
        let Some(&position) = names.get(retained.as_str()) else {
            continue;
        };
        if parameter_kinds[position] == Some(ResourceKind::Descriptor)
            && parameters[position] == Some(ResourceParameterMode::Borrowed)
            && parameter_types[position] == "i32"
        {
            parameter_kinds[position] = None;
            retained_descriptors.insert(retained.clone());
        }
    }
    // Card OUT-PARAM-ON-RETURN-INIT (§C04.13.3): a return-correlated write
    // names a mutable pointer whose one unconditional mode is
    // `resource_borrowed`, at most once, over a signed integer result read
    // by `resource_return_none()`. It states initialization, never custody.
    let mut written = Vec::with_capacity(written_clauses.len());
    for (relation, name, count_name) in &written_clauses {
        let position = index(name)?;
        if !parameter_types[position].starts_with("ptr<mut,") {
            return Err(format!(
                "a return-correlated write names a mutable pointer, not `{name}`"
            ));
        }
        if parameters[position] != Some(ResourceParameterMode::Borrowed)
            || parameter_kinds[position].is_some()
        {
            return Err(format!(
                "a return-correlated write stands only on an unconditional, unkinded \
                 `resource_borrowed({name})`"
            ));
        }
        let signed_ok = relational::SIGNED_RESULTS.contains(&return_type);
        let unsigned_ok =
            relational::UNSIGNED_RESULTS.contains(&return_type) && relation.constant >= 0;
        if result != ResourceReturnMode::None || (!signed_ok && !unsigned_ok) {
            return Err(
                "a return-correlated write requires `resource_return_none()` over a signed \
                 integer result (or an unsigned integer result with a non-negative constant)"
                    .into(),
            );
        }
        let byte_count_parameter = if let Some(count_name) = count_name {
            let count_position = index(count_name)?;
            if count_position == position {
                return Err(format!(
                    "a counted return-correlated write requires a distinct count parameter, \
                     not `{count_name}`"
                ));
            }
            let count_type = parameter_types[count_position].as_str();
            if !relational::SIGNED_RESULTS.contains(&count_type)
                && !relational::UNSIGNED_RESULTS.contains(&count_type)
            {
                return Err(format!(
                    "a counted return-correlated write requires an integer count parameter, \
                     not `{count_name}` ({count_type})"
                ));
            }
            if parameters[count_position] != Some(ResourceParameterMode::Borrowed)
                || parameter_kinds[count_position].is_some()
            {
                return Err(format!(
                    "a counted return-correlated write requires an unconditional, unkinded \
                     `resource_borrowed({count_name})`"
                ));
            }
            Some(count_position)
        } else {
            None
        };
        if written
            .iter()
            .any(|w: &qcore_schemas::relational_post::WrittenOnReturn| w.parameter == position)
        {
            return Err(format!("duplicate return-correlated write of `{name}`"));
        }
        // FQ15 integration (OUT-PARAM-ON-RETURN-INIT with
        // OUT-PARAM-UNCONDITIONAL-WRITERS): an unconditional
        // `ensures normal resource_written(p)` (§C04.2) already states the
        // write on every normal return, so a return-correlated write of the
        // same parameter is either redundant or a contradictory reading of
        // the callee's body. One parameter takes one of the two forms.
        if written_slots.contains(&position) {
            return Err(format!(
                "`{name}` is written both unconditionally (`resource_written`) and on a \
                 return class (`resource_on_return(…, resource_written({name}))`): state one"
            ));
        }
        written.push(qcore_schemas::relational_post::WrittenOnReturn {
            parameter: position,
            relation: *relation,
            byte_count_parameter,
        });
    }
    // Card U14 / X2 (§C04.19.5 / §C04.30, `QCore.CallbackReturnOut`):
    // When a declaration pairs `resource_callback_member_invoked(holder, TAG.FIELD, ...)`
    // with `resource_on_return(op, k, resource_out(out_buf, nullable|nonnull))`
    // (and no other relational or callback clauses), validate the pair via
    // `callback_return_out::validate_callback_return_out` and attach it as a
    // `CallbackReturnOutEffect` on `ResourceFunctionContract`.
    if !callback_member_raw.is_empty()
        && !return_out_raw.is_empty()
        && callback_clauses.len() == callback_member_raw.len()
        && conditional.len() == return_out_raw.len()
    {
        if callback_member_raw.len() != 1 {
            return Err("`CallbackReturnOut` (§C04.30) requires exactly one \
                 `resource_callback_member_invoked` clause"
                .into());
        }
        if !relational::SIGNED_RESULTS.contains(&return_type) {
            return Err(
                "`CallbackReturnOut` (§C04.30) requires a signed integer return type".into(),
            );
        }
        let param_names: Vec<&str> = decl
            .parameters
            .iter()
            .map(|p| p.name.value.as_str())
            .collect();
        let param_types: Vec<&str> = decl
            .parameters
            .iter()
            .map(|p| p.type_source.as_str())
            .collect();
        let cb_raw = &callback_member_raw[0];
        for ret_raw in &return_out_raw {
            let parsed = crate::callback_return_out::validate_callback_return_out(
                cb_raw,
                ret_raw,
                &param_names,
                &param_types,
            )
            .map_err(|err| err.to_string())?;
            if callback_return_outs
                .iter()
                .any(|existing| existing.out_param == parsed.on_return_out.out_param)
            {
                return Err(format!(
                    "duplicate `CallbackReturnOut` (§C04.30) for out parameter `{}`",
                    parsed.on_return_out.out_name
                ));
            }
            let op = match parsed.on_return_out.op {
                crate::callback_return_out::ReturnOp::Eq => {
                    qcore_schemas::relational_post::RelationOp::Eq
                }
                crate::callback_return_out::ReturnOp::Ne => {
                    qcore_schemas::relational_post::RelationOp::Ne
                }
                crate::callback_return_out::ReturnOp::Lt => {
                    qcore_schemas::relational_post::RelationOp::Lt
                }
                crate::callback_return_out::ReturnOp::Le => {
                    qcore_schemas::relational_post::RelationOp::Le
                }
                crate::callback_return_out::ReturnOp::Gt => {
                    qcore_schemas::relational_post::RelationOp::Gt
                }
                crate::callback_return_out::ReturnOp::Ge => {
                    qcore_schemas::relational_post::RelationOp::Ge
                }
            };
            callback_return_outs.push(qcore_schemas::contract::CallbackReturnOutEffect {
                holder_param: parsed.callback.holder_param,
                struct_tag: parsed.callback.struct_tag,
                field_name: parsed.callback.field_name,
                return_relation: qcore_schemas::relational_post::ReturnRelation::new(
                    op,
                    parsed.on_return_out.threshold,
                ),
                out_param: parsed.on_return_out.out_param,
                nullable: parsed.on_return_out.nullable,
            });
        }
        callback_clauses.clear();
        conditional.clear();
    }
    // Card CG23-RELATIONAL-POSTCONDITIONS: one parameter vector per exit
    // class, each finished by the same checks as a plain declaration.
    let relational_classes = if conditional.is_empty() {
        None
    } else {
        if !review.is_empty()
            || body_checked
            || variadic_data_tail
            || !literal_arguments.is_empty()
            || loop_owner.is_some()
            || thread_sync.is_some()
            || lifecycle.is_some()
            || !collected.is_empty()
        {
            return Err(
                "a return-code disposition stands only beside plain parameter and result \
                 predicates and kinds"
                    .into(),
            );
        }
        // Card CG25-RESOURCE-KINDS composes: an in-place initialiser's status
        // is already its kind's own witness (rule 11v), so a disposition never
        // stands beside an in-place kind, which would read one status twice.
        if parameter_kinds
            .iter()
            .flatten()
            .any(|kind| kind.is_in_place())
        {
            return Err(
                "a return-code disposition does not stand beside an in-place kind, whose \
                 initialiser status is its own witness (rule 11v)"
                    .into(),
            );
        }
        let signed_ok = relational::SIGNED_RESULTS.contains(&return_type);
        let unsigned_ok = relational::UNSIGNED_RESULTS.contains(&return_type)
            && conditional.iter().all(|(rel, _)| {
                // `lt 0` holds for no unsigned result: a class no return is in
                // would still be selected by a caller's `f() <= -1`, which C
                // compares as unsigned.
                rel.constant >= 0
                    && *rel
                        != qcore_schemas::relational_post::ReturnRelation::new(
                            qcore_schemas::relational_post::RelationOp::Lt,
                            0,
                        )
            });
        if result != ResourceReturnMode::None || (!signed_ok && !unsigned_ok) {
            return Err(
                "a return-code disposition requires `resource_return_none()` over a signed \
                 integer result (or an unsigned integer result with non-negative constants \
                 and no `lt 0` class)"
                    .into(),
            );
        }
        let mut relations: Vec<qcore_schemas::relational_post::ReturnRelation> = Vec::new();
        for (relation, _) in &conditional {
            if !relations.contains(relation) {
                relations.push(*relation);
            }
        }
        let mut classes = Vec::with_capacity(relations.len());
        for relation in &relations {
            let mut modes = parameters.clone();
            let mut words = parameter_words.clone();
            for (_, inner) in conditional.iter().filter(|(r, _)| r == relation) {
                let predicate = predicate_call(inner)?;
                let predicate = predicate.iter().map(String::as_str).collect::<Vec<_>>();
                let (parameter, mode, word) = plain_parameter_predicate(&predicate, inner)?;
                let position = index(parameter)?;
                if parameters[position].is_some() {
                    return Err(format!(
                        "{parameter} has an unconditional mode and a return-code disposition"
                    ));
                }
                if modes[position].replace(mode).is_some() {
                    return Err(format!(
                        "duplicate mode for {parameter} in one return-code class"
                    ));
                }
                words[position] = word;
            }
            let modes = modes
                .into_iter()
                .collect::<Option<Vec<_>>>()
                .ok_or("a return-code class leaves a parameter without a mode")?;
            classes.push((*relation, modes, words));
        }
        for position in (0..parameters.len()).filter(|position| parameters[*position].is_none()) {
            let requirements = classes
                .iter()
                .map(|(_, modes, _)| relational::entry_requirement(modes[position]))
                .collect::<Vec<_>>();
            if requirements.iter().any(Option::is_none)
                || requirements.windows(2).any(|pair| pair[0] != pair[1])
            {
                return Err(format!(
                    "the return-code classes disagree on what {} requires at entry",
                    decl.parameters[position].name.value
                ));
            }
        }
        Some(classes)
    };
    let classes = match relational_classes {
        Some(classes) => classes,
        None => vec![(
            qcore_schemas::relational_post::ReturnRelation::new(
                qcore_schemas::relational_post::RelationOp::Ne,
                0,
            ),
            parameters
                .into_iter()
                .collect::<Option<Vec<_>>>()
                .ok_or("missing parameter mode")?,
            parameter_words.clone(),
        )],
    };
    let is_relational = !conditional.is_empty();
    if is_relational {
        for (position, kind) in parameter_kinds.iter().enumerate() {
            if kind.is_some()
                && classes.iter().all(|(_, params, _)| {
                    matches!(params[position], ResourceParameterMode::Borrowed)
                })
            {
                return Err("a kind names a custody-bearing parameter, not a borrowed one".into());
            }
        }
    }
    let mut finished = Vec::with_capacity(classes.len());
    for (relation, parameters, parameter_words) in classes {
        let mut result = result;
        let class_parameter_kinds: Vec<Option<ResourceKind>> = if is_relational {
            parameter_kinds
                .iter()
                .enumerate()
                .map(|(position, kind)| {
                    if matches!(parameters[position], ResourceParameterMode::Borrowed) {
                        None
                    } else {
                        *kind
                    }
                })
                .collect()
        } else {
            parameter_kinds.clone()
        };
        // Card W43-DESCRIPTOR-RESOURCE-TRACKING: where a kind may stand, and which
        // validity words and ABI types it takes. Checked before the pointer-only
        // rules below, to which an integer-carried kind is the one exception.
        let kinds = check_kinds(
            &KindPositions {
                parameters: &parameters,
                parameter_types: &parameter_types,
                parameter_words: &parameter_words,
                parameter_kinds: &class_parameter_kinds,
            },
            result,
            return_type,
            result_word,
            result_kind,
        )?;
        // Card CURRENT-CONTEXT-NEW-TRIAGE (D3): a by-value in-place position
        // (`pthread_key_delete(key)`) is custody on a `u32`, checked by
        // `in_place::check_parameter` above.
        let integer_parameter = |i: usize| {
            kinds.parameter_kind(i).is_integer() || kinds.parameter_kind(i).finalised_by_value()
        };
        if return_type == RECORD_ABI_TYPE
            && (result != ResourceReturnMode::None || result_kind.is_some())
        {
            return Err("a by-value record result admits only `resource_return_none()`".into());
        }
        if result != ResourceReturnMode::None
            && !return_type.starts_with("ptr<")
            && !kinds.result_kind.is_integer()
        {
            return Err("owned result requires a pointer return type".into());
        }
        // Card W43-LIBC-RESULT-ALIAS. A derived result names a borrowed base of
        // depth one and is itself a pointer of depth one: the base passes no
        // custody through the call, so the relation is the only thing the result
        // carries, and a pointer-to-pointer or function pointer has no object for
        // it to point into.
        if let ResourceReturnMode::Derived {
            parameter,
            extent,
            ref mut const_dropped,
            ..
        } = result
        {
            const DEPTH_ONE: [&str; 2] = ["ptr<mut, u8>", "ptr<const, u8>"];
            if parameters[parameter] != ResourceParameterMode::Borrowed {
                return Err("a derived result requires a borrowed base parameter".into());
            }
            // Card SLOT-MOVE-AND-INTERIOR-BORROW (§C04.3.4): a borrowed result
            // may also be a pointer to the parent's array of child pointers.
            let results: &[&str] = if extent == DerivedExtent::Borrowed {
                &slot_move::BORROWED_RESULTS
            } else {
                &DEPTH_ONE
            };
            if !DEPTH_ONE.contains(&parameter_types[parameter].as_str())
                || !results.contains(&return_type)
            {
                return Err("a derived result requires a depth-one pointer base and result".into());
            }
            *const_dropped = parameter_types[parameter] == "ptr<const, u8>"
                && return_type.starts_with("ptr<mut,");
        }
        if let ResourceReturnMode::ArenaOrOwned { arena_param, .. } = result {
            if parameters[arena_param] != ResourceParameterMode::Borrowed {
                return Err(
                    "`resource_return_arena_or_owned` requires a borrowed arena parameter".into(),
                );
            }
            if !return_type.starts_with("ptr<") {
                return Err(
                    "`resource_return_arena_or_owned` requires a pointer return type".into(),
                );
            }
        }
        if let ResourceReturnMode::Removed {
            parameter,
            nullable,
        } = result
        {
            let ResourceParameterMode::Removed {
                owner_parameter,
                nullable: input_nullable,
            } = parameters[parameter]
            else {
                return Err("a removed result requires the same removed parameter".into());
            };
            if !kinds.parameter_kind(owner_parameter).is_heap()
                || !kinds.parameter_kind(parameter).is_heap()
                || !collected.is_empty()
                || input_nullable != nullable
                || parameters[owner_parameter] != (ResourceParameterMode::Owned { nullable: false })
                || parameter_types[parameter] != "ptr<mut, u8>"
                || parameter_types[owner_parameter] != "ptr<mut, u8>"
                || return_type != "ptr<mut, u8>"
                || parameters.iter().enumerate().any(|(i, mode)| {
                    i != parameter
                        && i != owner_parameter
                        && *mode != ResourceParameterMode::Borrowed
                })
            {
                return Err("a removed result requires matching nullability, mutable depth-one pointers, a distinct nonnull owned parent and no other custody effects".into());
            }
        }
        for (i, mode) in parameters.iter().enumerate() {
            let ty = token_kinds(&decl.parameters[i].type_source)?;
            if *mode != ResourceParameterMode::Borrowed
                && !matches!(ty.first(), Some(TokenKind::Word(word)) if word == "ptr")
                && !integer_parameter(i)
            {
                return Err("custody mode requires a pointer parameter".into());
            }
            // Card CG25-RESOURCE-KINDS: an in-place kind's out position names the
            // object it initialises (`regex_t *`), not a slot a pointer is written
            // to; `check_kinds` already required `ptr<mut, u8>` there.
            if matches!(mode, ResourceParameterMode::Out { .. })
                && !kinds.parameter_kind(i).is_in_place()
                && ty != token_kinds("ptr<mut, ptr<mut, u8>>")?
            {
                return Err("out mode requires a pointer-to-pointer parameter".into());
            }
            if let ResourceParameterMode::Stored {
                owner_parameter, ..
            }
            | ResourceParameterMode::Removed {
                owner_parameter, ..
            } = mode
                && (*owner_parameter == i
                    || !matches!(
                        parameters[*owner_parameter],
                        ResourceParameterMode::Owned { .. }
                    ))
            {
                return Err("aggregate owner must be a distinct owned parameter".into());
            }
        }
        if let ResourceReturnMode::Reallocated { parameter, .. } = result
            && !matches!(parameters[parameter], ResourceParameterMode::Owned { .. })
        {
            return Err("reallocation requires an owned input parameter".into());
        }
        counted_users::validate(&collected, &parameters, &parameter_types, return_type)?;
        // Card CG21-CALL-EXITS-AND-BOUNDARIES: a no-return declaration states
        // preconditions only for a process-terminating exit. It returns no
        // custody and takes no custody, so only `unit` with
        // `resource_return_none()` and borrowed parameters is admitted.
        if no_return
            && (return_type != "unit"
                || result != ResourceReturnMode::None
                || parameters
                    .iter()
                    .any(|mode| *mode != ResourceParameterMode::Borrowed)
                || !collected.is_empty()
                || loop_owner.is_some()
                || thread_sync.is_some()
                || lifecycle.is_some())
        {
            return Err(
                "a no-return declaration returns `unit` with `resource_return_none()` and borrows every parameter"
                    .into(),
            );
        }
        // A non-local exit declaration (`longjmp`, `luaL_error`, etc.) has no
        // normal return and may resume an enclosing frame, abandoning live
        // caller resources. C APIs may declare a dummy scalar return type for
        // `return fn(...);` idioms, so `unit` or a scalar C return type with
        // `resource_return_none()` and borrowed parameters is admitted.
        let non_local_exit_scalar_ok = matches!(
            return_type,
            "unit"
                | "bool"
                | "i8"
                | "i16"
                | "i32"
                | "i64"
                | "isize"
                | "u8"
                | "u16"
                | "u32"
                | "u64"
                | "usize"
        );
        if non_local_exit
            && (!non_local_exit_scalar_ok
                || result != ResourceReturnMode::None
                || parameters
                    .iter()
                    .any(|mode| *mode != ResourceParameterMode::Borrowed)
                || !collected.is_empty()
                || loop_owner.is_some()
                || thread_sync.is_some()
                || lifecycle.is_some())
        {
            return Err(
                "a non-local-exit declaration returns `unit` or a scalar with `resource_return_none()` and borrows every parameter"
                    .into(),
            );
        }
        // Card OUT-PARAM-UNCONDITIONAL-WRITERS (§C04.2): an unconditional
        // plain write stands only on a borrowed, kindless, mutable pointer of
        // a declaration that returns normally and has one exit class.
        for &idx in &written_slots {
            if is_relational || no_return || non_local_exit {
                return Err(
                    "`resource_written` states a write on every normal return: it stands only in a plain declaration that returns"
                        .into(),
                );
            }
            if !matches!(parameters.get(idx), Some(ResourceParameterMode::Borrowed))
                || !kinds.parameter_kind(idx).is_heap()
            {
                return Err(
                    "`resource_written` requires a `resource_borrowed` parameter without a kind"
                        .into(),
                );
            }
            if !parameter_types
                .get(idx)
                .is_some_and(|ty| ty.starts_with("ptr<mut, "))
            {
                return Err("`resource_written` requires a `ptr<mut, ...>` parameter".into());
            }
        }
        for &idx in &confined_writes {
            if !matches!(parameters.get(idx), Some(ResourceParameterMode::Borrowed)) {
                return Err(
                    "`resource_confined_writes` requires a `resource_borrowed` parameter".into(),
                );
            }
        }
        if !realloc_reads_before_free.is_empty() {
            let ResourceReturnMode::Reallocated {
                parameter: realloc_param,
                ..
            } = result
            else {
                return Err(
                    "`resource_realloc_reads_before_free` requires a `resource_return_reallocated` result"
                        .into(),
                );
            };
            for &idx in &realloc_reads_before_free {
                if idx == realloc_param {
                    return Err(
                        "`resource_realloc_reads_before_free` cannot name the reallocated parameter itself"
                            .into(),
                    );
                }
                if !matches!(parameters.get(idx), Some(ResourceParameterMode::Borrowed)) {
                    return Err(
                        "`resource_realloc_reads_before_free` requires a `resource_borrowed` parameter"
                            .into(),
                    );
                }
            }
        }
        for effect in &interior_limited {
            let idx = effect.parameter();
            if !matches!(parameters.get(idx), Some(ResourceParameterMode::Borrowed)) {
                return Err(
                    "`resource_interior_limited_*` requires a `resource_borrowed` parameter".into(),
                );
            }
            if !parameter_types
                .get(idx)
                .is_some_and(|ty| ty.starts_with("ptr<"))
            {
                return Err("`resource_interior_limited_*` requires a pointer parameter".into());
            }
        }
        for effect in &member_slot_outs {
            let idx = effect.parameter;
            if !matches!(parameters.get(idx), Some(ResourceParameterMode::Borrowed)) {
                return Err(
                    "`resource_member_out` requires a `resource_borrowed` parameter".into(),
                );
            }
            if !kinds.parameter_kind(idx).is_heap() {
                return Err("`resource_member_out` is heap only".into());
            }
        }
        for effect in &field_unchanged {
            let idx = effect.param_index;
            if !matches!(parameters.get(idx), Some(ResourceParameterMode::Borrowed)) {
                return Err(
                    "`resource_field_unchanged` requires a `resource_borrowed` parameter".into(),
                );
            }
        }
        for effect in &ptr_nullness_handoffs {
            let idx = effect.param_index;
            if !matches!(parameters.get(idx), Some(ResourceParameterMode::Borrowed)) {
                return Err(
                    "`resource_consumed_on_nonnull_result` requires a `resource_borrowed` parameter"
                        .into(),
                );
            }
            if !kinds.parameter_kind(idx).is_heap() {
                return Err("`resource_consumed_on_nonnull_result` is heap only".into());
            }
        }
        for effect in &event_registrations {
            if !matches!(
                parameters.get(effect.loop_param),
                Some(ResourceParameterMode::Borrowed)
            ) {
                return Err(
                    "`resource_event_registered` / `resource_event_unregistered` requires a `resource_borrowed` loop parameter"
                        .into(),
                );
            }
            if !matches!(
                parameters.get(effect.owner_param),
                Some(ResourceParameterMode::Borrowed)
            ) {
                return Err(
                    "`resource_event_registered` / `resource_event_unregistered` requires a `resource_borrowed` owner parameter"
                        .into(),
                );
            }
        }
        for effect in &callback_return_outs {
            if !matches!(
                parameters.get(effect.holder_param),
                Some(ResourceParameterMode::Borrowed)
            ) {
                return Err(
                    "`CallbackReturnOut` (§C04.30) requires a `resource_borrowed` holder parameter"
                        .into(),
                );
            }
            if !matches!(
                parameters.get(effect.out_param),
                Some(ResourceParameterMode::Borrowed)
            ) {
                return Err(
                    "`CallbackReturnOut` (§C04.30) requires a `resource_borrowed` out parameter"
                        .into(),
                );
            }
            if !kinds.parameter_kind(effect.out_param).is_heap() {
                return Err("`CallbackReturnOut` (§C04.30) out parameter is heap only".into());
            }
            if result != ResourceReturnMode::None {
                return Err(
                    "`CallbackReturnOut` (§C04.30) requires `resource_return_none()`".into(),
                );
            }
        }
        for effect in &conditional_releases {
            let idx = effect.param_index;
            if !matches!(parameters.get(idx), Some(ResourceParameterMode::Borrowed)) {
                return Err(
                    "`resource_released_on_return` requires a `resource_borrowed` parameter".into(),
                );
            }
            if !kinds.parameter_kind(idx).is_heap() {
                return Err("`resource_released_on_return` is heap only".into());
            }
            if result != ResourceReturnMode::None {
                return Err(
                    "`resource_released_on_return` requires `resource_return_none()`".into(),
                );
            }
        }
        if let Some(effect) = &struct_field_arena_return {
            if !matches!(
                parameters.get(effect.base_param),
                Some(ResourceParameterMode::Borrowed)
            ) {
                return Err(
                    "`resource_return_arena_or_owned` (§C04.32) requires a borrowed base parameter"
                        .into(),
                );
            }
            if !return_type.starts_with("ptr<") {
                return Err(
                    "`resource_return_arena_or_owned` (§C04.32) requires a pointer return type"
                        .into(),
                );
            }
        }
        if let Some(effect) = &multi_parent_borrow {
            for &parent_idx in &effect.parent_params {
                if !matches!(
                    parameters.get(parent_idx),
                    Some(ResourceParameterMode::Borrowed)
                ) {
                    return Err(
                        "`resource_return_borrowed_from_any` (§C04.33) requires borrowed parent parameters"
                            .into(),
                    );
                }
            }
            if !return_type.starts_with("ptr<") {
                return Err(
                    "`resource_return_borrowed_from_any` (§C04.33) requires a pointer return type"
                        .into(),
                );
            }
        }
        let failure_uses =
            in_place::check_failure_uses(&kinds, &parameters, &parameter_types, &failure_uses)?;
        let mut contract = ResourceFunctionContract::new(parameters, result);
        contract.failure_uses = failure_uses;
        contract.parameter_kinds = kinds.parameter_kinds;
        contract.result_kind = kinds.result_kind;
        contract.container_effects = collected.container_effects.clone();
        contract.counted_users = collected.users.clone();
        contract.link_members = collected.link_members.clone();
        contract.link_preconditions = collected.link_preconditions.clone();
        contract.confined_writes = confined_writes.clone();
        contract.written = written_slots.clone();
        contract.interior_limited = interior_limited.clone();
        contract.simd_align_bytes = simd_align_bytes;
        contract.member_slot_outs = member_slot_outs.clone();
        contract.field_unchanged = field_unchanged.clone();
        contract.ptr_nullness_handoffs = ptr_nullness_handoffs.clone();
        contract.event_registrations = event_registrations.clone();
        contract.callback_return_outs = callback_return_outs.clone();
        contract.conditional_releases = conditional_releases.clone();
        contract.struct_field_arena_return = struct_field_arena_return.clone();
        contract.multi_parent_borrow = multi_parent_borrow.clone();
        contract.errno_write_set = errno_write_set.clone();
        contract.realloc_reads_before_free = realloc_reads_before_free.clone();
        finished.push(qcore_schemas::relational_post::ExitClass { relation, contract });
    }
    let relational = if is_relational {
        let relational = qcore_schemas::relational_post::RelationalContract {
            origin: qcore_schemas::relational_post::RelationalOrigin::Declared,
            classes: finished.clone(),
            withdrawn: None,
        };
        if !relational.disjoint() {
            return Err("the return-code classes overlap".into());
        }
        if !relational.total() {
            return Err("the return-code classes do not cover every returned value".into());
        }
        if relational.join().is_some() {
            return Err(
                "every return-code class states the same contract: write it as a plain \
                 declaration"
                    .into(),
            );
        }
        Some(relational)
    } else {
        None
    };
    let contract = finished
        .into_iter()
        .next()
        .map(|class| class.contract)
        .ok_or("missing parameter mode")?;
    // Card RULE50-CONSUMER-COMPOSITION (gateway rule 51): a helper clause
    // names a stated path; alone it states nothing and rejects.
    if !member_helper_clauses.is_empty() && member_path_clauses.is_empty() {
        return Err(format!(
            "member-helper-path: `{}` names a path no member-path state states",
            member_helper_clauses[0].text
        ));
    }
    // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS (§C04.3.6): a slot pointee result
    // names a moved slot of the same declaration.
    if let Some(slot) = &slot_result
        && !slot_clauses
            .iter()
            .any(|clause| matches!(clause, slot_move::WrittenSlot::Moved { slot: moved, .. } if moved == slot))
    {
        return Err(format!(
            "a slot pointee result names a slot the same declaration moves, not `{slot}`"
        ));
    }
    // Card CALLEE-RETENTION-CLASS1 (§C04.14).
    let retaining = if retentions.is_empty()
        && resets.is_empty()
        && path_retentions.is_empty()
        && removals.is_empty()
        && slot_clauses.is_empty()
        && reference_clauses.is_empty()
        && callback_clauses.is_empty()
        && discriminants.is_empty()
        && arm_clauses.is_empty()
        && constructed_clauses.is_empty()
        && handoff_clauses.is_empty()
        && member_path_clauses.is_empty()
        && cell_clauses.is_empty()
        && cell_releases.is_empty()
        && removal_guards.is_empty()
        && registrations.is_empty()
        && registered_slots.is_empty()
        && published_clauses.is_empty()
    {
        None
    } else {
        // Card LIST-ENTRY-RELEASE-IDENTITY (gateway rule 43, §C04.8's element
        // destroyer): a declaration whose only retaining clauses are rule 30's
        // member-path states may also state the element destroyer's unlink of
        // the object it releases. The call is classified under its custody
        // contract, so rule 34 orders the unlink before the release exactly as
        // for a plain destroyer; every other container clause still rejects.
        let member_path_destroyer = retentions.is_empty()
            && resets.is_empty()
            && path_retentions.is_empty()
            && removals.is_empty()
            && slot_clauses.is_empty()
            && reference_clauses.is_empty()
            && callback_clauses.is_empty()
            && discriminants.is_empty()
            && arm_clauses.is_empty()
            && constructed_clauses.is_empty()
            && handoff_clauses.is_empty()
            && cell_clauses.is_empty()
            && cell_releases.is_empty()
            && removal_guards.is_empty()
            && collected.link_preconditions.is_empty()
            && collected.container_effects.iter().all(|(index, effect)| {
                *effect == qcore_schemas::contract::ContainerEffect::Unpublished
                    && matches!(
                        contract.parameters.get(*index),
                        Some(ResourceParameterMode::Released { .. })
                    )
            });
        // Card OPENSSL-PEM-CALLBACK-ARM (gateway rule 57, §C04.5): a
        // literal-argument premise stands beside callback clauses that are
        // the declaration's only retaining clauses; which callback clauses
        // is decided once they are read below (a synchronous invocation
        // only). Every other retaining clause beside a premise rejects.
        let callbacks_only = !callback_clauses.is_empty()
            && retentions.is_empty()
            && resets.is_empty()
            && path_retentions.is_empty()
            && removals.is_empty()
            && slot_clauses.is_empty()
            && reference_clauses.is_empty()
            && discriminants.is_empty()
            && arm_clauses.is_empty()
            && constructed_clauses.is_empty()
            && handoff_clauses.is_empty()
            && member_path_clauses.is_empty()
            && cell_clauses.is_empty()
            && cell_releases.is_empty()
            && removal_guards.is_empty()
            && collected.container_effects.is_empty()
            && collected.link_preconditions.is_empty();
        // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS (§C04.15): a borrowed variadic
        // tail stands beside slot moves that are the declaration's only
        // retaining clauses; the plain data tail, and a tail beside any other
        // retaining clause, still reject.
        let slot_moves_only = !slot_clauses.is_empty()
            && slot_clauses
                .iter()
                .all(|clause| matches!(clause, slot_move::WrittenSlot::Moved { .. }))
            && retentions.is_empty()
            && resets.is_empty()
            && path_retentions.is_empty()
            && removals.is_empty()
            && reference_clauses.is_empty()
            && callback_clauses.is_empty()
            && discriminants.is_empty()
            && arm_clauses.is_empty()
            && constructed_clauses.is_empty()
            && handoff_clauses.is_empty()
            && member_path_clauses.is_empty()
            && cell_clauses.is_empty()
            && cell_releases.is_empty()
            && removal_guards.is_empty()
            && collected.container_effects.is_empty()
            && collected.link_preconditions.is_empty();
        if is_relational
            || !review.is_empty()
            || body_checked
            || (variadic_data_tail && !(variadic_borrowed_tail && slot_moves_only))
            || no_return
            || non_local_exit
            || (!literal_arguments.is_empty() && !callbacks_only)
            || loop_owner.is_some()
            || thread_sync.is_some()
            || lifecycle.is_some()
            || !collected.users.is_empty()
            || !collected.link_preconditions.is_empty()
            || (!collected.container_effects.is_empty() && !member_path_destroyer)
        {
            return Err(
                "a retention clause stands only beside plain parameter and result predicates"
                    .into(),
            );
        }
        let mut declared = retained_by::declaration(
            &retentions,
            &resets,
            &contract,
            &parameter_types,
            &parameter_kinds,
            &names,
            &retained_descriptors,
        )?;
        // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION (§C04.14, rule 12t).
        let (path_declared, removals_declared) = retained_by::paths_and_removals(
            &path_retentions,
            &removals,
            &declared,
            &contract,
            &parameter_types,
            &parameter_kinds,
            &names,
        )?;
        declared.path_retentions = path_declared;
        declared.removals = removals_declared;
        if !declared.removals.is_empty()
            && let Some(name) = [retained_by::HOLDS, "absent"]
                .into_iter()
                .find(|name| names.contains_key(*name))
        {
            return Err(format!(
                "`#{name}` is reserved in a `#` form: rename the parameter `{name}`"
            ));
        }
        // Card SLOT-MOVE-AND-INTERIOR-BORROW (§C04.15, §C04.16).
        let (slot_moves, derived_outs) = slot_move::declaration(
            &slot_clauses,
            slot_result.as_deref(),
            return_type,
            &contract,
            &parameter_types,
            &parameter_kinds,
            &names,
        )?;
        if (!declared.path_retentions.is_empty() || !declared.removals.is_empty())
            && (!slot_moves.is_empty() || !derived_outs.is_empty())
        {
            return Err(
                "a holder path or a removal stands only beside retentions and plain predicates"
                    .into(),
            );
        }
        if let Some(retention) = declared.retentions.iter().find(|retention| {
            slot_moves
                .iter()
                .any(|moved| moved.slot == retention.retained)
                || derived_outs
                    .iter()
                    .any(|out| out.slot == retention.retained)
        }) {
            return Err(format!(
                "a slot is not also a retained pointer (parameter {})",
                retention.retained
            ));
        }
        declared.slot_moves = slot_moves;
        declared.derived_outs = derived_outs;
        // Card REFCOUNT-RESOURCE-KIND (§C04.17).
        let references = reference_count::declaration(
            &reference_clauses,
            &contract,
            &parameter_types,
            &parameter_kinds,
            &names,
        )?;
        if let Some(reference) = references.iter().find(|reference| {
            declared
                .retentions
                .iter()
                .any(|retention| retention.retained == reference.parameter)
                || declared
                    .slot_moves
                    .iter()
                    .any(|moved| moved.slot == reference.parameter)
                || declared
                    .derived_outs
                    .iter()
                    .any(|out| out.slot == reference.parameter || out.base == reference.parameter)
        }) {
            return Err(format!(
                "a referenced object is not also retained or a slot (parameter {})",
                reference.parameter
            ));
        }
        declared.references = references;
        // Card CG22-CALLBACK-REGISTRY-CONTRACT (§C04.19): callback clauses
        // stand beside retentions and plain predicates, never beside a slot
        // or a reference clause, and an element is never also retained.
        let callbacks = callback::declaration(
            &callback_clauses,
            &contract,
            &parameter_types,
            &parameter_kinds,
            &names,
        )?;
        if !callbacks.is_empty() {
            // Card OPENSSL-RELEASED-PARAMETER-SLOTS (C04.19.3 amended in
            // place, rule 12n; USER DECISION 2026-11-23): a slot invocation
            // through a parameter the declaration releases is read before the
            // release, so it stands only where nothing else could read or
            // keep the object: beside the custody contract, named premises
            // and other slot invocations. A retention, a reset, a slot move,
            // a reference clause, an arm, a constructed state, a hand-off, a
            // member-path state, a cell, a container effect, a
            // literal-argument premise or any other callback clause beside it
            // rejects.
            let releases_a_slot_object = callbacks.iter().any(|clause| {
                matches!(
                    clause,
                    qcore_schemas::callback::CallbackClause::MemberInvoked {
                        object: qcore_schemas::callback::MemberObject::Parameter { index },
                        slot: true,
                        ..
                    } if matches!(
                        contract.parameters.get(*index),
                        Some(ResourceParameterMode::Released { .. })
                    )
                )
            });
            if releases_a_slot_object
                && (!callbacks.iter().all(|clause| {
                    matches!(
                        clause,
                        qcore_schemas::callback::CallbackClause::MemberInvoked { slot: true, .. }
                    )
                }) || !retentions.is_empty()
                    || !resets.is_empty()
                    || !path_retentions.is_empty()
                    || !removals.is_empty()
                    || !slot_clauses.is_empty()
                    || !reference_clauses.is_empty()
                    || !discriminants.is_empty()
                    || !arm_clauses.is_empty()
                    || !constructed_clauses.is_empty()
                    || !handoff_clauses.is_empty()
                    || !member_path_clauses.is_empty()
                    || !member_helper_clauses.is_empty()
                    || !cell_clauses.is_empty()
                    || !cell_releases.is_empty()
                    || !removal_guards.is_empty()
                    || !literal_arguments.is_empty()
                    || !collected.container_effects.is_empty()
                    || !collected.link_preconditions.is_empty()
                    || is_relational)
            {
                return Err(
                    "a slot invocation through a released parameter stands only beside the \
                     custody contract, premises and other slot invocations"
                        .into(),
                );
            }
            // Card OPENSSL-FREE-SESSION-REMOVE-INVOCATION (C04.19 amended in
            // place): beside reference drops, and only drops, an opaque slot
            // invocation (`resource_callback_slot_invoked`) stands. The
            // transfer applies the callback route before the reference route,
            // so a candidate's requirement reads the object before the drop;
            // the call does not decide whether its drop is the last (the only
            // one that runs the slot), so a candidate effect beyond the static
            // decision and that requirement refuses there (rule 12n). A keep,
            // a plain member invocation, a synchronous invocation, a
            // registration, a table and a registry beside a reference clause
            // still reject.
            let slot_invocations_beside_drops = !declared.references.is_empty()
                && declared.references.iter().all(|reference| {
                    reference.operation
                        == qcore_schemas::reference_count::ReferenceOperation::Dropped
                })
                && callbacks.iter().all(|clause| {
                    matches!(
                        clause,
                        qcore_schemas::callback::CallbackClause::MemberInvoked { slot: true, .. }
                    )
                });
            if !declared.slot_moves.is_empty()
                || !declared.derived_outs.is_empty()
                || (!declared.references.is_empty() && !slot_invocations_beside_drops)
            {
                return Err(
                    "a callback clause stands only beside retentions and plain predicates".into(),
                );
            }
            // Card OPENSSL-PEM-CALLBACK-ARM (gateway rule 57): beside a
            // premise, only synchronous invocations (during the call only,
            // nothing kept); a table, a registration, a registry or member
            // clause beside a premise rejects. Card
            // OPENSSL-BIO-READER-INVOCATIONS (rule 57 amended): an opaque
            // slot invocation (`resource_callback_slot_invoked`) also holds
            // nothing after the call, and route G renames every unmet call
            // of a retaining declaration before the callback route reads
            // it, so it is decided only where the premise holds. A plain
            // member invocation (no `slot`) still rejects.
            if !literal_arguments.is_empty()
                && callbacks.iter().any(|clause| {
                    !matches!(
                        clause,
                        qcore_schemas::callback::CallbackClause::Invoked { .. }
                            | qcore_schemas::callback::CallbackClause::MemberInvoked {
                                slot: true,
                                ..
                            }
                    )
                })
            {
                return Err(
                    "a literal-argument premise stands beside a synchronous invocation only".into(),
                );
            }
            if callbacks.iter().any(|clause| {
                matches!(clause, qcore_schemas::callback::CallbackClause::ElementAdded { element, .. }
                    if declared.retentions.iter().any(|retention| retention.retained == *element))
            }) {
                return Err("a registry element is not also a retained pointer".into());
            }
        }
        // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION (§C04.19.3): `#id =
        // #result` binds an integer result the declaration states nothing of.
        if callbacks.iter().any(|clause| {
            matches!(
                clause,
                qcore_schemas::callback::CallbackClause::MemberRegistered { by_id: Some(_), .. }
            )
        }) && (retained_by::guard_range(return_type).is_none()
            || contract.result != ResourceReturnMode::None)
        {
            return Err(
                "`#result` in an id binding is an integer result with `resource_return_none()`"
                    .into(),
            );
        }
        if (!declared.path_retentions.is_empty() || !declared.removals.is_empty())
            && (!declared.references.is_empty())
        {
            return Err(
                "a holder path or a removal stands only beside retentions and plain predicates"
                    .into(),
            );
        }
        declared.callbacks = callbacks;
        // Card CG22-OP-CALLBACKS-AND-SERVED-QUEUES (§C04.19.2): the
        // type-switched release stands where a callback clause may.
        let (discriminant, arms) = arm_release::declaration(
            &discriminants,
            &arm_clauses,
            &contract,
            &parameter_types,
            &parameter_kinds,
            &names,
        )?;
        if discriminant.is_some()
            && (!declared.slot_moves.is_empty()
                || !declared.derived_outs.is_empty()
                || !declared.references.is_empty())
        {
            return Err("an arm clause stands only beside retentions and plain predicates".into());
        }
        declared.discriminant = discriminant;
        declared.arms = arms;
        // Card OP-CONSTRUCTOR-DECLARATIONS (§C04.19.4): the result state
        // stands where a callback clause may; a registered callback is
        // registered once and invoked by no clause of the declaration.
        let constructed = constructed_state::declaration(
            &constructed_clauses,
            &contract,
            &parameter_types,
            &names,
        )?;
        if !constructed.is_empty()
            && (!declared.slot_moves.is_empty()
                || !declared.derived_outs.is_empty()
                || !declared.references.is_empty())
        {
            return Err("a result state stands only beside retentions and plain predicates".into());
        }
        for state in &constructed.members {
            if let qcore_schemas::constructed_state::MemberValue::Callback { callback } =
                state.value
                && declared.callbacks.iter().any(|clause| match clause {
                    qcore_schemas::callback::CallbackClause::Invoked {
                        callback: named, ..
                    }
                    | qcore_schemas::callback::CallbackClause::Registered {
                        callback: named, ..
                    } => *named == callback,
                    _ => false,
                })
            {
                return Err("a callback is invoked or registered by one clause".into());
            }
        }
        declared.constructed = constructed;
        // Card SUPPLIED-OWNED-RETURN-CODE-HANDOFF (§C04.19.5): the hand-off
        // stands where a callback clause may; a declaration carrying a `#`
        // form rejects a parameter named like a reserved keyword (its binder
        // would read as the keyword); a member invocation's object may be the
        // handed formal (`resource_owned`), and no other owned formal.
        let handed = handoff::declaration(
            &handoff_clauses,
            &contract,
            &parameter_types,
            &names,
            return_type,
        )?;
        if handed.is_some()
            && (!declared.slot_moves.is_empty()
                || !declared.derived_outs.is_empty()
                || !declared.references.is_empty())
        {
            return Err("a hand-off stands only beside retentions and plain predicates".into());
        }
        // Card OP-CALLBACK-MEMBER-PATH-RELEASE (§C04.19.6): the member-path
        // states stand where a hand-off may, beside it or alone.
        let mut member_paths = member_path::declaration(
            &member_path_clauses,
            &contract,
            &parameter_types,
            &names,
            handed.as_ref(),
        )?;
        // Card RULE50-CONSUMER-COMPOSITION (gateway rule 51): the helper
        // named for one unguarded stale path of a released formal.
        member_path::attach_helpers(
            &member_helper_clauses,
            &mut member_paths,
            &contract,
            &names,
            &decl.name,
            !declared.callbacks.is_empty(),
            handed.is_some(),
        )?;
        // Card SCHEDULER-DESTROY-MEMBER-STATES (gateway rule 50, §C04.19.6):
        // a helper destroyer's member invocations stand beside its states
        // when every state and every invocation bind one formal the
        // declaration releases, with no hand-off. Rule 50's body reading
        // composes it; card RULE50-CONSUMER-COMPOSITION (rule 51) reads it
        // at a direct call (its invocations, then its states); a callback
        // invocation still reads it missing.
        let helper_invocations = !declared.callbacks.is_empty()
            && handed.is_none()
            && member_paths.first().is_some_and(|first| {
                member_paths
                    .iter()
                    .all(|state| state.parameter == first.parameter)
                    && matches!(
                        contract.parameters.get(first.parameter),
                        Some(ResourceParameterMode::Released { .. })
                    )
                    && declared.callbacks.iter().all(|clause| {
                        matches!(
                            clause,
                            qcore_schemas::callback::CallbackClause::MemberInvoked {
                                object: qcore_schemas::callback::MemberObject::Parameter {
                                    index
                                },
                                ..
                            } if *index == first.parameter
                        )
                    })
            });
        if !member_paths.is_empty()
            && (!declared.slot_moves.is_empty()
                || !declared.derived_outs.is_empty()
                || !declared.references.is_empty()
                || (!declared.callbacks.is_empty() && !helper_invocations)
                || declared.discriminant.is_some()
                || !declared.arms.is_empty()
                || !declared.constructed.is_empty()
                || !declared.retentions.is_empty()
                || !declared.resets.is_empty())
        {
            return Err(
                "a member-path state stands only beside a hand-off and plain predicates".into(),
            );
        }
        if (handed.is_some() || !declared.constructed.is_empty() || !member_paths.is_empty())
            && let Some(name) = qcore_schemas::handoff::RESERVED_KEYWORDS
                .iter()
                .find(|name| names.contains_key(**name))
        {
            return Err(format!(
                "`#{name}` is reserved in a `#` form: rename the parameter `{name}`"
            ));
        }
        for clause in &declared.callbacks {
            if let qcore_schemas::callback::CallbackClause::MemberInvoked {
                object: qcore_schemas::callback::MemberObject::Parameter { index },
                ..
            } = clause
                && matches!(
                    contract.parameters[*index],
                    ResourceParameterMode::Owned { .. }
                )
                && handed.as_ref().map(|handed| handed.parameter) != Some(*index)
            {
                return Err(
                    "a member invocation's object is `resource_borrowed` or `resource_released`, \
                     or the formal a hand-off hands"
                        .into(),
                );
            }
        }
        declared.handoff = handed;
        declared.member_paths = member_paths;
        // Card MK-EVENT-DESCRIPTOR-QUANT (§C04.6.2, rule 38): the cells stand
        // beside retentions, removals and plain predicates only.
        let cells = descriptor_cell::declaration(
            &cell_clauses,
            &cell_releases,
            &removal_guards,
            declared.removals.len(),
            &contract,
            &parameter_types,
            &names,
            return_type,
        )?;
        if !cells.is_empty() {
            if !declared.slot_moves.is_empty()
                || !declared.derived_outs.is_empty()
                || !declared.references.is_empty()
                || !declared.callbacks.is_empty()
                || declared.discriminant.is_some()
                || !declared.arms.is_empty()
                || !declared.constructed.is_empty()
                || declared.handoff.is_some()
                || !declared.member_paths.is_empty()
                || !declared.path_retentions.is_empty()
            {
                return Err(
                    "a descriptor cell stands only beside retentions, removals and plain \
                     predicates"
                        .into(),
                );
            }
            if let Some(name) = qcore_schemas::handoff::RESERVED_KEYWORDS
                .iter()
                .find(|name| names.contains_key(**name))
            {
                return Err(format!(
                    "`#{name}` is reserved in a `#` form: rename the parameter `{name}`"
                ));
            }
        }
        declared.descriptor_cells = cells;
        // Card R130-INSTANCE-TRAIT (§C04.23.4): the registration, checked
        // against every retaining clause read above.
        declared.registration = registration::declaration(
            &registrations,
            &registered_slots,
            &declared,
            &contract,
            return_type,
            &parameter_types,
            &parameter_kinds,
            &names,
        )?;
        // Card O00-CHUNK-BACKEND-CONSTRUCTORS (§C04.34, rule 126): checked
        // against everything the declaration states beside it.
        declared.published_result = published_result::declaration(
            &published_clauses,
            &declared,
            &parameter_types,
            return_type,
            &names,
            &decl.name,
        )?;
        Some(declared)
    };
    // Card R130-CFL-ARENA-EXT (§C04.3.7): an owned-unless result names a
    // depth-one pointer parameter and returns a mutable depth-one pointer;
    // every parameter is borrowed, the result is heap-kinded, and nothing but
    // literal-argument premises and revision markers stands beside it.
    let owned_unless = match owned_unless {
        None => None,
        Some(parameter) => {
            const DEPTH_ONE: [&str; 2] = ["ptr<mut, u8>", "ptr<const, u8>"];
            if !DEPTH_ONE.contains(&parameter_types[parameter].as_str())
                || return_type != "ptr<mut, u8>"
                || contract
                    .parameters
                    .iter()
                    .any(|mode| *mode != ResourceParameterMode::Borrowed)
                || !contract.result_kind.is_heap()
                || !contract.parameter_kinds.is_empty()
                || contract.has_container_effect()
                || !contract.counted_users.is_empty()
                || !contract.link_members.is_empty()
                || !contract.link_preconditions.is_empty()
                || !contract.failure_uses.is_empty()
                || relational.is_some()
                || retaining.is_some()
                || loop_owner.is_some()
                || thread_sync.is_some()
                || lifecycle.is_some()
                || variadic_data_tail
                || no_return
                || non_local_exit
                || body_checked
                || !review.is_empty()
                || !premises.is_empty()
            {
                return Err(format!(
                    "{OWNED_UNLESS} names a depth-one pointer parameter, returns `ptr<mut, u8>`, \
                     borrows every parameter and stands beside no clause but literal-argument \
                     premises and revision markers"
                ));
            }
            Some(qcore_schemas::owned_unless::OwnedUnlessContract {
                parameter,
                heap: contract.clone(),
            })
        }
    };
    if matches!(contract.result, ResourceReturnMode::Removed { .. })
        && (retaining.is_some()
            || loop_owner.is_some()
            || thread_sync.is_some()
            || lifecycle.is_some()
            || variadic_data_tail
            || variadic_borrowed_tail)
    {
        return Err(
            "a removed result stands only beside plain custody predicates and named premises"
                .into(),
        );
    }
    // Card CONNECT-ADOPT-DECLARED-DEPENDENCIES: a link needs the marker, the
    // marker a link, and no target is linked twice (QL001, QL002, QL004).
    crate::contract_dependency::check_declaration(
        &decl.name,
        linkage_markers,
        &contract_dependencies,
    )?;
    let mut premises: Vec<DeclaredPremise> = premises
        .into_iter()
        .chain(literal_arguments.iter().map(|premise| DeclaredPremise {
            name: LITERAL_PREMISE_NAME.to_owned(),
            statement: format!(
                "{} = {}",
                decl.parameters[premise.parameter].name.value,
                premise.literal.concat()
            ),
            origin: PremiseOrigin::LiteralArgument,
        }))
        .collect();

    let hypotheses = crate::hypothesis::declaration(decl, &premises)?;
    for p in hypotheses
        .premises
        .values()
        .filter(|p| !p.id.starts_with("legacy_"))
    {
        premises.push(DeclaredPremise {
            name: p.erasure.name.clone(),
            statement: p.erasure.statement.clone(),
            origin: PremiseOrigin::Declared,
        });
    }
    Ok(LoadedDeclaration {
        relational,
        quant_variant,
        retaining,
        owned_unless,
        written,
        contract,
        variadic_data_tail,
        variadic_borrowed_tail,
        no_return,
        non_local_exit,
        premises,
        hypotheses,
        literal_arguments,
        loop_owner,
        thread_sync,
        lifecycle,
        abi: DeclaredAbiSignature {
            parameters: parameter_types,
            result: return_type.to_owned(),
            variadic_data_tail,
        },
        review,
        body_checked,
        revision: crate::contract_revision::declared_revision(revision)?,
        library_version,
        contract_dependencies,
        ffi: None,
    })
}

/// One `[| quant #c_ffi |]`-marked declaration (card
/// `W48-QR-C-STRUCT-IMPORT`, user decision 4; contract spec §C04.9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredFfiFunction {
    pub name: String,
    /// The module the declaration was loaded from.
    pub module: String,
    pub parameters: Vec<(String, qcore_core::ffi::CAbiType)>,
    pub result: qcore_core::ffi::CAbiType,
}

/// Read a `#c_ffi` signature type: a §G02t scalar, `c"struct TAG"`,
/// `ptr<const, c"struct TAG">`, `ptr<mut, c"struct TAG">` (parameter only),
/// or (`result` only) `unit`.
fn ffi_abi_type(source: &str, result: bool) -> Result<qcore_core::ffi::CAbiType, String> {
    use qcore_core::ffi::{CAbiType, parse_c_struct_spelling};
    use qcore_core::scalar_types::ScalarType;
    let tokens = lex(source).map_err(|error| error.to_string())?;
    let tokens: Vec<_> = tokens
        .into_iter()
        .filter(|token| token.kind != TokenKind::Eof)
        .collect();
    let refuse = || {
        format!(
            "`{source}` is not in the `#c_ffi` type table: a §G02t scalar, `c\"struct TAG\"`, `ptr<const, c\"struct TAG\">` or `ptr<mut, c\"struct TAG\">`{}",
            if result {
                ", or `unit` as a result"
            } else {
                ""
            }
        )
    };
    let c_struct = |at: usize| -> Result<String, String> {
        match (tokens.get(at), tokens.get(at + 1)) {
            (Some(c), Some(text)) if c.kind == TokenKind::Word("c".into()) => {
                let TokenKind::StringLiteral(text_value) = &text.kind else {
                    return Err(refuse());
                };
                if c.span.end != text.span.start {
                    return Err(
                        "`c\"…\"` is one spelling: no space between `c` and the quote".into(),
                    );
                }
                parse_c_struct_spelling(text_value)
                    .map(str::to_owned)
                    .ok_or_else(|| format!("`c\"{text_value}\"` names no struct tag: the spelling is exactly `struct TAG`"))
            }
            _ => Err(refuse()),
        }
    };
    let kinds: Vec<&TokenKind> = tokens.iter().map(|token| &token.kind).collect();
    match kinds.as_slice() {
        [TokenKind::Word(word)] if result && word == "unit" => Ok(CAbiType::Unit),
        // Card `W48-QR-FLOATING-POINT` + `W48-QRLIB-LONG-SPELLING`: `f32`/`f64`
        // and `c_long`/`c_ulong` are in the `#c_ffi` type table too.
        [TokenKind::Word(word)] => ScalarType::parse_admitting_c_long(word)
            .map(CAbiType::Scalar)
            .ok_or_else(refuse),
        [TokenKind::Word(_), TokenKind::StringLiteral(_)] => c_struct(0).map(CAbiType::Struct),
        [
            TokenKind::Word(ptr),
            TokenKind::Symbol(Symbol::Less),
            TokenKind::Word(constness),
            TokenKind::Symbol(Symbol::Comma),
            TokenKind::Word(_),
            TokenKind::StringLiteral(_),
            TokenKind::Symbol(Symbol::Greater),
        ] if ptr == "ptr" && constness == "const" => c_struct(4).map(CAbiType::ConstStructPointer),
        [
            TokenKind::Word(ptr),
            TokenKind::Symbol(Symbol::Less),
            TokenKind::Word(constness),
            TokenKind::Symbol(Symbol::Comma),
            TokenKind::Word(_),
            TokenKind::StringLiteral(_),
            TokenKind::Symbol(Symbol::Greater),
        ] if ptr == "ptr" && constness == "mut" && !result => {
            c_struct(4).map(CAbiType::MutStructPointer)
        }
        _ => Err(refuse()),
    }
}

/// Load one `[| quant #c_ffi |]`-marked declaration, total or reject.
///
/// The marked vocabulary is the custody-free subset of v1 over the `#c_ffi`
/// type table: `requires resource_contract_v1;`, `resource_borrowed(p)` for
/// every parameter and `resource_return_none()`, each exactly once, and no
/// other clause, marker or suffix. A struct is data here: a by-value struct
/// is a copy, a `ptr<const, c"struct TAG">` is a borrowed pointer the callee
/// reads and does not retain, and a returned struct is a copy the caller owns
/// outright.
fn load_ffi_function(decl: &SourceDeclaration) -> Result<LoadedDeclaration, String> {
    use qcore_core::ffi::CAbiType;
    if decl.tokens.first() != Some(&TokenKind::Word("extern".into())) {
        return Err("`[| quant #c_ffi |]` marks an `extern fn` declaration".into());
    }
    let clauses = &decl
        .function_contract
        .as_ref()
        .ok_or("a `#c_ffi` declaration carries its resource contract")?
        .clauses;
    let mut parameters = Vec::with_capacity(decl.parameters.len());
    let mut names = BTreeSet::new();
    for parameter in &decl.parameters {
        if parameter.usage.is_some() {
            return Err("a `#c_ffi` parameter carries no usage annotation".into());
        }
        if !names.insert(parameter.name.value.clone()) {
            return Err("duplicate parameter name".into());
        }
        parameters.push((
            parameter.name.value.clone(),
            ffi_abi_type(&parameter.type_source, false)?,
        ));
    }
    let result_source = decl
        .result_type
        .as_ref()
        .map(|result| result.source.clone())
        .ok_or("a `#c_ffi` declaration states its result")?;
    let result = ffi_abi_type(&result_source, true)?;
    // The whole declaration, reconstructed: no effects row, no suffix.
    let parameter_text = decl
        .parameters
        .iter()
        .map(|p| format!("{}: {}", p.name.value, p.type_source))
        .collect::<Vec<_>>()
        .join(", ");
    let clause_text = clauses
        .iter()
        .map(|c| match &c.value.kind {
            SourceContractClauseKind::Requires => {
                Ok(format!("requires {};", c.value.expression_source))
            }
            SourceContractClauseKind::Ensures(SourceContractExitSelector::Normal) => {
                Ok(format!("ensures normal {};", c.value.expression_source))
            }
            _ => Err(
                "a `#c_ffi` declaration admits `requires` and `ensures normal` clauses only"
                    .to_owned(),
            ),
        })
        .collect::<Result<Vec<_>, _>>()?
        .join(" ");
    let expected = format!(
        "extern fn {}({parameter_text}) -> {result_source} contract {{ {clause_text} }};",
        decl.name
    );
    if token_kinds(&expected)? != decl.tokens {
        return Err(
            "unsupported signature, effects, or declaration suffix on a `#c_ffi` declaration"
                .into(),
        );
    }
    let mut marker = false;
    let mut borrowed = BTreeSet::new();
    let mut none = false;
    for clause in clauses {
        let expression = &clause.value.expression_source;
        if clause.value.kind == SourceContractClauseKind::Requires {
            if token_kinds(expression)? == token_kinds("resource_contract_v1")? && !marker {
                marker = true;
                continue;
            }
            return Err(format!(
                "`requires {expression};` is not admitted on a `#c_ffi` declaration, whose only requirement is `resource_contract_v1`"
            ));
        }
        let call = predicate_call(expression)?;
        match call.as_slice() {
            [predicate, parameter] if predicate == "resource_borrowed" => {
                if !names.contains(parameter) || !borrowed.insert(parameter.clone()) {
                    return Err(format!(
                        "`resource_borrowed({parameter})` names no parameter, or names one twice"
                    ));
                }
            }
            [predicate] if predicate == "resource_return_none" && !none => none = true,
            _ => {
                return Err(format!(
                    "`ensures normal {expression};` is not admitted on a `#c_ffi` declaration: every parameter is `resource_borrowed` and the result `resource_return_none()` — a struct crosses the boundary as data"
                ));
            }
        }
    }
    if !marker {
        return Err("missing requires resource_contract_v1".into());
    }
    if borrowed.len() != names.len() || !none {
        return Err("a `#c_ffi` declaration states `resource_borrowed` for every parameter and `resource_return_none()` once".into());
    }
    // A marked declaration that carries no struct still loads: the marker is
    // the auditor's handle on every FFI function, carried or not.
    let _: &CAbiType = &result;
    let contract = ResourceFunctionContract::new(
        vec![ResourceParameterMode::Borrowed; decl.parameters.len()],
        ResourceReturnMode::None,
    );
    Ok(LoadedDeclaration {
        relational: None,
        quant_variant: None,
        retaining: None,
        owned_unless: None,
        written: Vec::new(),
        contract,
        variadic_data_tail: false,
        variadic_borrowed_tail: false,
        no_return: false,
        non_local_exit: false,
        literal_arguments: Vec::new(),
        premises: Vec::new(),
        hypotheses: crate::hypothesis::declaration(decl, &[])?,
        loop_owner: None,
        thread_sync: None,
        lifecycle: None,
        abi: DeclaredAbiSignature {
            parameters: parameters.iter().map(|(_, ty)| ty.to_string()).collect(),
            result: result.to_string(),
            variadic_data_tail: false,
        },
        review: Vec::new(),
        body_checked: false,
        revision: None,
        library_version: None,
        contract_dependencies: Vec::new(),
        ffi: Some(DeclaredFfiFunction {
            name: decl.name.clone(),
            module: String::new(),
            parameters,
            result,
        }),
    })
}

/// Every `#c_ffi`-marked declaration of a selection, rederived from its
/// retained texts (the variadic-tail precedent): total or reject, with the
/// module each came from. The ordinary loader withholds these declarations
/// from the function map, so no route but `source.ffi.v1` can reach one.
pub fn ffi_declarations(
    sources: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, DeclaredFfiFunction>, String> {
    let mut declared = BTreeMap::new();
    for (path, source) in sources {
        reject_retired_premise_directive(path, source)?;
        reject_unresolved_inclusion(path, source)?;
        let parsed = parse_source_program(source).map_err(|e| format!("{path}: {e}"))?;
        for declaration in parsed.declarations {
            if declaration.value.c_ffi.is_none() {
                continue;
            }
            let decl = &declaration.value;
            let context = format!("{path}: {} at byte {}", decl.name, declaration.span.start);
            let loaded = load_function(decl).map_err(|e| format!("{context}: {e}"))?;
            let mut ffi = loaded
                .ffi
                .ok_or_else(|| format!("{context}: not a `#c_ffi` declaration"))?;
            ffi.module = path.clone();
            if declared.insert(decl.name.clone(), ffi).is_some() {
                return Err(format!("{context}: duplicate function contract"));
            }
        }
    }
    Ok(declared)
}

/// The checked-specification marker (card W45-FB-BACKLOG-CUSTODY, §C06.3).
pub const BODY_CHECKED_MARKER: &str = "resource_body_checked";

/// The clause introducer of a review marker (card W45-CONTRACT-DEFERRED-REVIEW).
pub const REVIEW_MARKER: &str = "resource_review_pending";

/// The optional last argument of a review marker stating that the text must
/// be rewritten before it can be accepted (card
/// W47-REVIEW-HOLD-CONCRETE-REASON, contract spec §C06.1).
pub const REWRITE_BEFORE_ACCEPTANCE: &str = "rewrite_before_acceptance";

/// A second contract-level marker, or a contract-level marker beside a
/// clause-level one: the contract-level marker already defers every clause.
const DUPLICATE_REVIEW_MARKER: &str =
    "duplicate review marker: a contract-level marker defers every clause, so it stands alone";

/// One review marker, parsed.
enum ReviewMarker {
    /// `requires resource_review_pending("REASON"[, "OWNER"][, rewrite_before_acceptance]);`
    Contract(ReviewDeferral),
    /// `ensures normal resource_review_pending(CLAUSE, "REASON"[, "OWNER"][,
    /// rewrite_before_acceptance]);`
    /// with `inner` the wrapped clause's expression text.
    Clause {
        inner: String,
        deferral: ReviewDeferral,
    },
}

/// Read one clause expression as a review marker, if it is one.
///
/// `None` means the clause is not a marker and is read as written. Every
/// malformed marker is an error, so total-or-reject refuses the whole module:
/// a missing or empty reason, a reason or owner that is not one plain string
/// literal, a contract-level marker under `ensures`, a clause-level marker
/// under `requires` (neither the resource-v1 selector nor a literal-argument
/// premise can be deferred on its own — the whole contract can), and a marker
/// wrapping a marker.
fn review_marker(requires: bool, expression: &str) -> Result<Option<ReviewMarker>, String> {
    let lexed = lex(expression).map_err(|e| e.to_string())?;
    let tokens = lexed
        .iter()
        .filter(|token| token.kind != TokenKind::Eof)
        .collect::<Vec<_>>();
    if !matches!(
        tokens.first().map(|t| &t.kind),
        Some(TokenKind::Word(word)) if word == REVIEW_MARKER
    ) {
        return Ok(None);
    }
    let malformed = || {
        format!(
            "malformed review marker `{expression}`: write `requires {REVIEW_MARKER}(\"REASON\"[, \
             \"OWNER\"][, {REWRITE_BEFORE_ACCEPTANCE}]);` or `ensures normal \
             {REVIEW_MARKER}(CLAUSE, \"REASON\"[, \"OWNER\"][, {REWRITE_BEFORE_ACCEPTANCE}]);`"
        )
    };
    let missing_reason =
        || format!("review marker `{expression}` gives no reason; a reason is mandatory");
    if tokens.len() < 3
        || tokens[1].kind != TokenKind::Symbol(Symbol::LeftParen)
        || tokens[tokens.len() - 1].kind != TokenKind::Symbol(Symbol::RightParen)
    {
        return Err(malformed());
    }
    let arguments = &tokens[2..tokens.len() - 1];
    // A wrapped clause is a balanced `NAME(...)` prefix of the arguments.
    let (inner, strings) = match arguments.first().map(|t| &t.kind) {
        Some(TokenKind::Word(name)) => {
            if name == REVIEW_MARKER {
                return Err(format!(
                    "a review marker cannot wrap another review marker: `{expression}`"
                ));
            }
            let mut depth = 0usize;
            let mut close = None;
            for (index, token) in arguments.iter().enumerate() {
                match token.kind {
                    TokenKind::Symbol(Symbol::LeftParen) => depth += 1,
                    TokenKind::Symbol(Symbol::RightParen) => {
                        depth = depth.checked_sub(1).ok_or_else(malformed)?;
                        if depth == 0 {
                            close = Some(index);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let close = close.ok_or_else(malformed)?;
            let text = &expression[arguments[0].span.start..arguments[close].span.end];
            let Some((first, rest)) = arguments[close + 1..].split_first() else {
                return Err(missing_reason());
            };
            if first.kind != TokenKind::Symbol(Symbol::Comma) {
                return Err(malformed());
            }
            (
                Some(text.split_whitespace().collect::<Vec<_>>().join(" ")),
                rest,
            )
        }
        _ => (None, arguments),
    };
    // Card W47-REVIEW-HOLD-CONCRETE-REASON: one optional trailing word, after
    // the reason and the owner, states that the text must be rewritten before
    // it can be accepted. Any other word, or this one anywhere else, is
    // malformed (the literal loop below refuses it).
    let (strings, disposition) = match strings {
        [rest @ .., comma, last]
            if comma.kind == TokenKind::Symbol(Symbol::Comma)
                && matches!(&last.kind, TokenKind::Word(word) if word == REWRITE_BEFORE_ACCEPTANCE) =>
        {
            (rest, ReviewDisposition::MustBeRewrittenBeforeAcceptance)
        }
        _ => (strings, ReviewDisposition::AcceptableAsWrittenAfterReview),
    };
    let mut literals = Vec::new();
    for (index, token) in strings.iter().enumerate() {
        match (index % 2, &token.kind) {
            (0, TokenKind::StringLiteral(text)) => literals.push(text.clone()),
            (1, TokenKind::Symbol(Symbol::Comma)) => {}
            _ => return Err(malformed()),
        }
    }
    if !strings.is_empty() && strings.len() % 2 == 0 {
        return Err(malformed());
    }
    let (reason, owner) = match literals.as_slice() {
        [] => return Err(missing_reason()),
        [reason] => (reason.clone(), None),
        [reason, owner] => (reason.clone(), Some(owner.clone())),
        _ => return Err(malformed()),
    };
    let plain = |text: &str, what: &str| -> Result<(), String> {
        if text.trim().is_empty() {
            return Err(format!("review marker `{expression}` has an empty {what}"));
        }
        if text.contains('\\') || text.chars().any(char::is_control) {
            return Err(format!(
                "review marker `{expression}`: the {what} is one plain line with no escapes"
            ));
        }
        Ok(())
    };
    plain(&reason, "reason")?;
    if let Some(owner) = &owner {
        plain(owner, "owner")?;
    }
    match (inner, requires) {
        (None, true) => Ok(Some(ReviewMarker::Contract(ReviewDeferral {
            scope: ReviewScope::Contract,
            reason,
            owner,
            disposition,
        }))),
        (None, false) => Err(format!(
            "a contract-level review marker is a requirement: write `requires {expression};`"
        )),
        (Some(_), true) => Err(format!(
            "unsupported review marker `{expression}`: a clause-level marker wraps an `ensures \
             normal` clause; the resource-v1 selector and a literal-argument premise cannot be \
             deferred on their own, so defer the whole contract instead"
        )),
        (Some(inner), false) => {
            let name = inner.split('(').next().unwrap_or_default().trim();
            if name == "resource_contract_v1"
                || name == "resource_literal_argument"
                || name == LOOP_OWNER_CLAUSE
                || name == THREAD_SYNC_CLAUSE
            {
                return Err(format!(
                    "unsupported review marker `{expression}`: only an `ensures normal` \
                     resource-v1 clause can be deferred"
                ));
            }
            Ok(Some(ReviewMarker::Clause {
                deferral: ReviewDeferral {
                    scope: ReviewScope::Clause {
                        clause: format!("ensures normal {inner}"),
                    },
                    reason,
                    owner,
                    disposition,
                },
                inner,
            }))
        }
    }
}

/// Card W45-REVIEW-INHERIT-OWN-MARKER: parse a contract-level
/// `resource_review_pending(...)` expression written after
/// `contract inherit PARENT`. Refuses malformed, empty-reason, or clause-level
/// markers fail-closed.
pub(crate) fn parse_contract_review_marker(expression: &str) -> Result<ReviewDeferral, String> {
    match review_marker(true, expression)? {
        Some(ReviewMarker::Contract(deferral)) => Ok(deferral),
        Some(ReviewMarker::Clause { .. }) | None => Err(format!(
            "expected a contract-level `{REVIEW_MARKER}(\"REASON\"[, \"OWNER\"][, \
             {REWRITE_BEFORE_ACCEPTANCE}])` marker, got `{expression}`"
        )),
    }
}

/// Whether a clause expression begins with `resource_review_pending`.
pub(crate) fn starts_with_review_marker(expression: &str) -> bool {
    lex(expression).is_ok_and(|tokens| {
        matches!(
            tokens.first().map(|token| &token.kind),
            Some(TokenKind::Word(word)) if word == REVIEW_MARKER
        )
    })
}

/// Card W45-CONTRACT-DEFERRED-REVIEW & W45-REVIEW-INHERIT-OWN-MARKER, contract
/// spec §C15: an inherited declaration carries its parent's review markers
/// unchanged, plus (when the child states its own contract-level review marker
/// after `contract inherit PARENT` and the parent is undeferred) that single
/// own review marker. When the parent is already deferred, the parent's
/// deferrals are preserved unchanged (never dropped).
fn review_inherited(
    child: &[ReviewDeferral],
    parent: &[ReviewDeferral],
    own_marker: Option<&ReviewDeferral>,
) -> bool {
    if let Some(marker) = own_marker
        && parent.is_empty()
    {
        return child == std::slice::from_ref(marker);
    }
    child.len() == parent.len()
        && child.iter().zip(parent).all(|(child, parent)| {
            child.reason == parent.reason
                && child.owner == parent.owner
                && child.disposition == parent.disposition
                && matches!(
                    (&child.scope, &parent.scope),
                    (ReviewScope::Contract, ReviewScope::Contract)
                        | (ReviewScope::Clause { .. }, ReviewScope::Clause { .. })
                )
        })
}

/// `resource_loop_owner(PARAM, read|mutate)`, exactly (card
/// W47-LOOP-OWNER-CONTRACTS). `None` when the expression is not this clause at
/// all; an expression that names it and is malformed rejects the module.
fn loop_owner_clause(source: &str) -> Result<Option<(String, LoopOwnerOperation)>, String> {
    let tokens = token_kinds(source)?;
    let Some(TokenKind::Word(name)) = tokens.first() else {
        return Ok(None);
    };
    if name != LOOP_OWNER_CLAUSE {
        return Ok(None);
    }
    let malformed = || format!("unsupported loop-owner requirement `{source}`");
    let [
        _,
        TokenKind::Symbol(Symbol::LeftParen),
        TokenKind::Word(parameter),
        TokenKind::Symbol(Symbol::Comma),
        TokenKind::Word(operation),
        TokenKind::Symbol(Symbol::RightParen),
    ] = tokens.as_slice()
    else {
        return Err(malformed());
    };
    let operation = match operation.as_str() {
        "read" => LoopOwnerOperation::Read,
        "mutate" => LoopOwnerOperation::Mutate,
        _ => return Err(malformed()),
    };
    Ok(Some((parameter.clone(), operation)))
}

/// Card **VERDICT-CONTRACT-DEPENDENCIES**: the clause introducer of a named
/// premise, `requires resource_premise(NAME, FORMULA);` (contract spec
/// §C04.18).
pub const PREMISE_CLAUSE: &str = "resource_premise";

/// The name a literal-argument premise (§C04.5) is reported under.
pub const LITERAL_PREMISE_NAME: &str = "literal_argument";

/// Where a declaration's premise comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PremiseOrigin {
    /// `requires resource_premise(NAME, FORMULA);`.
    Declared,
    /// `requires resource_literal_argument(p, LITERAL);`, read as the premise
    /// `p = LITERAL`.
    LiteralArgument,
}

impl PremiseOrigin {
    /// The report spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Declared => "declared",
            Self::LiteralArgument => "literal-argument",
        }
    }
}

/// One premise a declaration rests on (card **VERDICT-CONTRACT-DEPENDENCIES**).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DeclaredPremise {
    /// The premise's name: a lowercase identifier for a declared premise,
    /// [`LITERAL_PREMISE_NAME`] for a literal-argument one.
    pub name: String,
    /// What it states.
    pub statement: String,
    pub origin: PremiseOrigin,
}

/// `resource_premise(NAME, FORMULA)` (card **SP1-SYMBOLIC-OPENSSL-PREMISES**,
/// C04.18.9), exactly. `None` when the expression is not this clause; one
/// that names it and is malformed rejects the module: the name is a lowercase
/// identifier (`[a-z][a-z0-9_]*`) and the statement a well-formed formula over
/// the closed vocabulary (`qcore_frontend::premise_formula`). Card
/// **SP5-GLOBAL-PROSE-PREMISE-BAN**: a string statement is refused by name
/// (`QF001`). The statement is the formula's canonical printing, so its
/// identity is the name plus that text.
pub(crate) fn premise_clause(source: &str) -> Result<Option<DeclaredPremise>, String> {
    let tokens = token_kinds(source)?;
    let Some((name, statement)) = qcore_frontend::premise_formula::premise_clause(&tokens)
        .map_err(|message| format!("`{source}`: {message}"))?
    else {
        return Ok(None);
    };
    Ok(Some(DeclaredPremise {
        name,
        statement: statement.canonical,
        origin: PremiseOrigin::Declared,
    }))
}

/// Card **VERDICT-CONTRACT-DEPENDENCIES**: every premise `sources` declares,
/// keyed by function name: the named premises in clause order, then the
/// literal-argument premises. A declaration with none is absent.
/// Total-or-reject exactly as [`literal_argument_premises`]; read by the
/// audit's dependency report only, never by a verdict.
///
/// Multi-arm literal-argument declarations in one module with matching ABI and
/// pairwise-disjoint literal-argument premises (card
/// **ONIGMO-REGION-FREE-ARRAYS-ARM**, §C04.5) are admitted just as in
/// [`literal_argument_premise_arms`] and [`load_resource_contract_sources`],
/// collecting each arm's premises in declaration order (deduplicating
/// identical premises shared across arms). Any other duplicate fails closed.
pub fn declaration_premises<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeMap<String, Vec<DeclaredPremise>>, String> {
    let mut premises: BTreeMap<String, Vec<DeclaredPremise>> = BTreeMap::new();
    let mut arm_records: BTreeMap<
        String,
        (
            String,
            DeclaredAbiSignature,
            Vec<Vec<DeclaredLiteralArgument>>,
        ),
    > = BTreeMap::new();
    each_loaded_declaration(sources.into(), |name, context, loaded| {
        if loaded.premises.is_empty() {
            return Ok(());
        }
        let module = context.rsplit_once(": ").map(|(m, _)| m).unwrap_or("");
        if let Some(existing) = premises.get_mut(name) {
            if !loaded.literal_arguments.is_empty()
                && let Some((prev_module, prev_abi, prev_arms)) = arm_records.get_mut(name)
                && prev_module == module
                && *prev_abi == loaded.abi
                && prev_arms
                    .iter()
                    .all(|other| literal_premises_disjoint(other, &loaded.literal_arguments))
            {
                prev_arms.push(loaded.literal_arguments.clone());
                for premise in &loaded.premises {
                    if !existing.contains(premise) {
                        existing.push(premise.clone());
                    }
                }
                return Ok(());
            }
            return Err(format!("{context}: duplicate function contract"));
        }
        if !loaded.literal_arguments.is_empty() {
            arm_records.insert(
                name.to_owned(),
                (
                    module.to_owned(),
                    loaded.abi.clone(),
                    vec![loaded.literal_arguments.clone()],
                ),
            );
        }
        premises.insert(name.to_owned(), loaded.premises.clone());
        Ok(())
    })?;
    Ok(premises)
}

/// Card **LIBRDKAFKA-PLUGIN-PREMISE-REMAINDER** (USER DECISION 2026-10-15,
/// "Add premise support"): the named premises a contract module states, by
/// function, in any vocabulary, read from the contract format alone
/// (`requires resource_premise(NAME, FORMULA);`). This is how a Quirin
/// model contract outside every resource view (a `resource type` module such
/// as librdkafka's `queue_destructor.qv`) states and publishes a premise.
/// Total-or-reject: a module that does not parse in contract mode, or a
/// malformed or repeated premise (the parser's check), rejects the whole
/// module. Read by no verdict.
pub fn module_premises(source: &str) -> Result<BTreeMap<String, Vec<DeclaredPremise>>, String> {
    let parsed = parse_source_program(source).map_err(|e| e.to_string())?;
    if parsed.mode != SourceModuleMode::Contract {
        return Err("a premise is read only from a `module contract;` module".into());
    }
    let mut out: BTreeMap<String, Vec<DeclaredPremise>> = BTreeMap::new();
    for declaration in &parsed.declarations {
        let Some(contract) = declaration.value.function_contract.as_ref() else {
            continue;
        };
        let mut premises = Vec::new();
        for clause in &contract.clauses {
            if let Some(premise) = premise_clause(&clause.value.expression_source)? {
                premises.push(premise);
            }
        }
        let graph = crate::hypothesis::declaration(&declaration.value, &premises)?;
        crate::premise_flow::declaration(&declaration.value, &graph)?;
        crate::contract_lifecycle::declaration(&declaration.value, &graph)?;
        crate::guarded_decomposition::declaration(&declaration.value, &graph)?;
        for node in graph
            .premises
            .values()
            .filter(|p| !p.id.starts_with("legacy_"))
        {
            premises.push(DeclaredPremise {
                name: node.erasure.name.clone(),
                statement: node.erasure.statement.clone(),
                origin: PremiseOrigin::Declared,
            });
        }
        if !premises.is_empty()
            && out
                .insert(declaration.value.name.clone(), premises)
                .is_some()
        {
            return Err(format!(
                "{}: duplicate function contract",
                declaration.value.name
            ));
        }
    }
    Ok(out)
}

/// The premises of an environment, rederived from its retained trusted
/// sources ([`declaration_premises`]); none without declared sources.
pub fn declared_premises(
    contracts: &ResourceContracts,
) -> Result<BTreeMap<String, Vec<DeclaredPremise>>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeMap::new());
    }
    declaration_premises(contracts)
}

/// The loop-owner obligations `sources` declares, keyed by function name
/// (card W47-LOOP-OWNER-CONTRACTS). Total-or-reject exactly as
/// [`literal_argument_premises`]: a consumer must treat an error as a refusal
/// of every call it cannot classify, never as an empty map.
pub fn loop_owner_obligations<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeMap<String, DeclaredLoopOwner>, String> {
    let mut obligations = BTreeMap::new();
    each_loaded_declaration(sources.into(), |name, context, loaded| {
        if let Some(obligation) = loaded.loop_owner
            && obligations.insert(name.to_owned(), obligation).is_some()
        {
            return Err(format!("{context}: duplicate function contract"));
        }
        Ok(())
    })?;
    Ok(obligations)
}

/// The loop-owner obligations of an environment, rederived from its retained
/// trusted sources (card W47-LOOP-OWNER-CONTRACTS).
pub fn declared_loop_owner_obligations(
    contracts: &ResourceContracts,
) -> Result<BTreeMap<String, DeclaredLoopOwner>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeMap::new());
    }
    loop_owner_obligations(contracts)
}

/// `resource_thread_sync(OBJECT[, MUTEX], OPERATION)`, exactly (card
/// W47-CONDVAR-JOIN-PUBLICATION). `None` when the expression is not this clause
/// at all; an expression that names it and is malformed rejects the module.
fn thread_sync_clause(source: &str) -> Result<Option<(Vec<String>, ThreadSyncOperation)>, String> {
    let tokens = token_kinds(source)?;
    let Some(TokenKind::Word(name)) = tokens.first() else {
        return Ok(None);
    };
    if name != THREAD_SYNC_CLAUSE {
        return Ok(None);
    }
    let malformed = || format!("unsupported thread-synchronization requirement `{source}`");
    let (words, operation) = match tokens.as_slice() {
        [
            _,
            TokenKind::Symbol(Symbol::LeftParen),
            TokenKind::Word(object),
            TokenKind::Symbol(Symbol::Comma),
            TokenKind::Word(operation),
            TokenKind::Symbol(Symbol::RightParen),
        ] => (vec![object.clone()], operation),
        [
            _,
            TokenKind::Symbol(Symbol::LeftParen),
            TokenKind::Word(object),
            TokenKind::Symbol(Symbol::Comma),
            TokenKind::Word(mutex),
            TokenKind::Symbol(Symbol::Comma),
            TokenKind::Word(operation),
            TokenKind::Symbol(Symbol::RightParen),
        ] => (vec![object.clone(), mutex.clone()], operation),
        _ => return Err(malformed()),
    };
    let operation = match operation.as_str() {
        "cond_wait" => ThreadSyncOperation::CondWait,
        "cond_timedwait" => ThreadSyncOperation::CondTimedWait,
        "cond_signal" => ThreadSyncOperation::CondSignal,
        "cond_init" => ThreadSyncOperation::CondInit,
        "cond_destroy" => ThreadSyncOperation::CondDestroy,
        "join" => ThreadSyncOperation::Join,
        _ => return Err(malformed()),
    };
    // A wait names its condvar and mutex; every other operation one object.
    if words.len() != if operation.names_mutex() { 2 } else { 1 } {
        return Err(malformed());
    }
    Ok(Some((words, operation)))
}

/// Check one thread-synchronization clause's parameters against the
/// declaration's ABI projection (card W47-CONDVAR-JOIN-PUBLICATION): a condvar
/// and a mutex are object pointers (`ptr<mut, u8>`), distinct; a joined
/// thread is an integer scalar (`pthread_t`).
fn thread_sync_declaration(
    decl: &SourceDeclaration,
    parameter_types: &[String],
    objects: &[String],
    operation: ThreadSyncOperation,
    index: impl Fn(&str) -> Result<usize, String>,
) -> Result<DeclaredThreadSync, String> {
    let parameter = index(&objects[0])?;
    let mutex = objects.get(1).map(|name| index(name)).transpose()?;
    let object_pointer = |position: usize| parameter_types[position] == "ptr<mut, u8>";
    let name = |position: usize| decl.parameters[position].name.value.clone();
    match operation {
        ThreadSyncOperation::Join => {
            if !matches!(parameter_types[parameter].as_str(), "u64" | "usize") {
                return Err(format!(
                    "a join obligation names a thread identifier, not `{}`",
                    name(parameter)
                ));
            }
        }
        _ => {
            if !object_pointer(parameter) {
                return Err(format!(
                    "a condvar obligation names a condvar pointer, not `{}`",
                    name(parameter)
                ));
            }
        }
    }
    if let Some(mutex) = mutex
        && (mutex == parameter || !object_pointer(mutex))
    {
        return Err(format!(
            "a wait obligation names a distinct mutex pointer, not `{}`",
            name(mutex)
        ));
    }
    Ok(DeclaredThreadSync {
        parameter,
        mutex,
        operation,
    })
}

/// The thread-synchronization obligations `sources` declares, keyed by
/// function name (card W47-CONDVAR-JOIN-PUBLICATION). Total-or-reject exactly
/// as [`loop_owner_obligations`].
pub fn thread_sync_obligations<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeMap<String, DeclaredThreadSync>, String> {
    let mut obligations = BTreeMap::new();
    each_loaded_declaration(sources.into(), |name, context, loaded| {
        if let Some(obligation) = loaded.thread_sync
            && obligations.insert(name.to_owned(), obligation).is_some()
        {
            return Err(format!("{context}: duplicate function contract"));
        }
        Ok(())
    })?;
    Ok(obligations)
}

/// The thread-synchronization obligations of an environment, rederived from
/// its retained trusted sources (card W47-CONDVAR-JOIN-PUBLICATION).
pub fn declared_thread_sync_obligations(
    contracts: &ResourceContracts,
) -> Result<BTreeMap<String, DeclaredThreadSync>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeMap::new());
    }
    thread_sync_obligations(contracts)
}

/// `resource_lifecycle(PARAM, start|stop|destroy)`, exactly (card
/// W47-FLB-LIB-LIFECYCLE). `None` when the expression is not this clause at
/// all; an expression that names it and is malformed rejects the module.
fn lifecycle_clause(source: &str) -> Result<Option<(String, LifecycleOperation)>, String> {
    let tokens = token_kinds(source)?;
    let Some(TokenKind::Word(name)) = tokens.first() else {
        return Ok(None);
    };
    if name != LIFECYCLE_CLAUSE {
        return Ok(None);
    }
    let malformed = || format!("unsupported lifecycle requirement `{source}`");
    let [
        _,
        TokenKind::Symbol(Symbol::LeftParen),
        TokenKind::Word(parameter),
        TokenKind::Symbol(Symbol::Comma),
        TokenKind::Word(operation),
        TokenKind::Symbol(Symbol::RightParen),
    ] = tokens.as_slice()
    else {
        return Err(malformed());
    };
    let operation = match operation.as_str() {
        "start" => LifecycleOperation::Start,
        "stop" => LifecycleOperation::Stop,
        "destroy" => LifecycleOperation::Destroy,
        _ => return Err(malformed()),
    };
    Ok(Some((parameter.clone(), operation)))
}

/// The lifecycle obligations `sources` declares, keyed by function name (card
/// W47-FLB-LIB-LIFECYCLE). Total-or-reject exactly as
/// [`loop_owner_obligations`].
pub fn lifecycle_obligations<'a>(
    sources: impl Into<DeclaredSources<'a>>,
) -> Result<BTreeMap<String, DeclaredLifecycle>, String> {
    let mut obligations = BTreeMap::new();
    each_loaded_declaration(sources.into(), |name, context, loaded| {
        if let Some(obligation) = loaded.lifecycle
            && obligations.insert(name.to_owned(), obligation).is_some()
        {
            return Err(format!("{context}: duplicate function contract"));
        }
        Ok(())
    })?;
    Ok(obligations)
}

/// The lifecycle obligations of an environment, rederived from its retained
/// trusted sources (card W47-FLB-LIB-LIFECYCLE).
pub fn declared_lifecycle_obligations(
    contracts: &ResourceContracts,
) -> Result<BTreeMap<String, DeclaredLifecycle>, String> {
    if contracts.source_assumptions().is_empty() {
        return Ok(BTreeMap::new());
    }
    lifecycle_obligations(contracts)
}

/// `resource_literal_argument(PARAM, LITERAL)`, exactly (card HASH-CLAUSE).
///
/// This clause is the one place in the v1 vocabulary where an argument is a
/// *value* rather than a name, so it is parsed here rather than through
/// [`predicate_call`], whose identifier-only strictness is load-bearing for
/// every other predicate. `LITERAL` is a decimal integer with an optional
/// leading minus: the returned vector is the C token texts, which is what a
/// consumer compares an actual against. Alternate bases and suffixes lex as an
/// extra token and so fail this match rather than being approximated.
///
/// Card **HASH-REFINE** narrows the *declared* spelling to one canonical form
/// per value, so that the consumer-side spelling equivalence it admits (§C04.5)
/// has a unique target. Two spellings are refused here that the digits-only test
/// used to admit:
///
/// * a **leading zero** (`010`) — that is an octal constant in C, and this
///   clause decides no base; and
/// * a **negative zero** (`-0`) — one value with two declared spellings, which
///   would make the declared literal ambiguous where the call-site relation is
///   not.
///
/// Neither occurs in the corpus, and both refusals are strictly refusing: a
/// module using either no longer loads at all.
///
/// Card **FQ-35**: the one word `nonnull` names the non-null arm instead of a
/// literal ([`NONNULL_ARGUMENT_WORD`]); no other word is admitted.
fn literal_argument_clause(source: &str) -> Result<(String, Vec<String>), String> {
    let unsupported = || format!("unsupported or duplicate requirement `{source}`");
    let tokens = token_kinds(source)?;
    let [
        TokenKind::Word(name),
        TokenKind::Symbol(Symbol::LeftParen),
        TokenKind::Word(parameter),
        TokenKind::Symbol(Symbol::Comma),
        literal @ ..,
    ] = tokens.as_slice()
    else {
        return Err(unsupported());
    };
    if name != "resource_literal_argument" {
        return Err(unsupported());
    }
    // Card FQ-35 (§C04.5): the non-null arm, spelled by one word. Its
    // placement (a `ptr` parameter only) is checked by the caller.
    if let [TokenKind::Word(word), TokenKind::Symbol(Symbol::RightParen)] = literal
        && word == NONNULL_ARGUMENT_WORD
    {
        return Ok((parameter.clone(), vec![NONNULL_ARGUMENT_WORD.to_owned()]));
    }
    let (sign, digits) = match literal {
        [
            TokenKind::Symbol(Symbol::Minus),
            TokenKind::Integer(digits),
            TokenKind::Symbol(Symbol::RightParen),
        ] => (Some("-".to_owned()), digits),
        [
            TokenKind::Integer(digits),
            TokenKind::Symbol(Symbol::RightParen),
        ] => (None, digits),
        _ => return Err(unsupported()),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(unsupported());
    }
    // One canonical spelling per declared value (card HASH-REFINE): no octal
    // leading zero, and no second spelling of zero.
    if (digits.len() > 1 && digits.starts_with('0')) || (sign.is_some() && digits == "0") {
        return Err(unsupported());
    }
    Ok((
        parameter.clone(),
        sign.into_iter().chain([digits.clone()]).collect(),
    ))
}

/// Card W43-DESCRIPTOR-RESOURCE-TRACKING: which validity vocabulary a
/// position's nullability word belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ValidityWord {
    /// `nullable` / `nonnull`: a pointer-carried identity whose failure value
    /// is NULL.
    Pointer,
    /// `sentinel` / `valid`: an integer-carried identity whose failure value is
    /// the sentinel `-1`.
    Integer,
}

/// A position's nullability word: whether the position may carry the failure
/// value, and in which vocabulary that was said. `nullable`/`nonnull` keep
/// their v1 meaning exactly; `sentinel`/`valid` are their integer-carried
/// counterparts and are admitted only where the position's kind is carried by
/// an integer (checked in [`check_kinds`]).
fn validity(word: &str) -> Result<(bool, ValidityWord), String> {
    match word {
        "nullable" => Ok((true, ValidityWord::Pointer)),
        "nonnull" => Ok((false, ValidityWord::Pointer)),
        "sentinel" => Ok((true, ValidityWord::Integer)),
        "valid" => Ok((false, ValidityWord::Integer)),
        _ => Err(format!("unsupported nullability {word}")),
    }
}

/// A declared non-heap kind. `heap` is spelled by absence and refused here, so
/// every meaning has exactly one spelling.
fn declared_kind(word: &str) -> Result<ResourceKind, String> {
    match ResourceKind::from_spelling(word) {
        Some(ResourceKind::Heap) => {
            Err("the heap kind is spelled by omitting the kind clause, not by `heap`".into())
        }
        // Card REFCOUNT-RESOURCE-KIND (§C04.17): a reference is taken and
        // dropped only by the reference clauses, counted per object; no
        // parameter position spells it.
        Some(ResourceKind::Reference) => Err(
            "the reference kind is taken by `resource_reference_kept` and dropped by \
             `resource_reference_dropped`, not spelled on a parameter"
                .into(),
        ),
        Some(kind) => Ok(kind),
        None => Err(format!("unsupported resource kind {word}")),
    }
}

/// A declared non-heap result kind. Card REFCOUNT-RESOURCE-KIND (§C04.17):
/// the reference kind is admitted here, on an owned result only (a call that
/// returns one reference its caller owes: a reference-returning constructor
/// or lookup); `check_kinds` requires the owned result.
fn declared_result_kind(word: &str) -> Result<ResourceKind, String> {
    match ResourceKind::from_spelling(word) {
        Some(ResourceKind::Reference) => Ok(ResourceKind::Reference),
        _ => declared_kind(word),
    }
}

/// The parameter half of one declaration, as [`check_kinds`] reads it.
struct KindPositions<'a> {
    parameters: &'a [ResourceParameterMode],
    parameter_types: &'a [String],
    parameter_words: &'a [Option<ValidityWord>],
    parameter_kinds: &'a [Option<ResourceKind>],
}

/// The kinds a declaration's positions carry, once every placement rule holds.
struct DeclaredKinds {
    parameter_kinds: BTreeMap<usize, ResourceKind>,
    result_kind: ResourceKind,
}

impl DeclaredKinds {
    fn parameter_kind(&self, index: usize) -> ResourceKind {
        self.parameter_kinds
            .get(&index)
            .copied()
            .unwrap_or(ResourceKind::Heap)
    }
}

/// One position's validity word and ABI type against its kind.
fn kind_agrees(kind: ResourceKind, word: Option<ValidityWord>, ty: &str) -> Result<(), String> {
    let expected = if kind.is_integer() {
        ValidityWord::Integer
    } else {
        ValidityWord::Pointer
    };
    if word.is_some_and(|word| word != expected) {
        return Err(if kind.is_integer() {
            format!(
                "a {} position spells its validity `sentinel` or `valid`",
                kind.spelling()
            )
        } else {
            format!(
                "a {} position spells its nullability `nullable` or `nonnull`",
                kind.spelling()
            )
        });
    }
    if kind.is_integer() && !matches!(ty, "i32" | "usize" | "isize") {
        return Err(format!(
            "a {} position requires `i32`, `usize`, or `isize`",
            kind.spelling()
        ));
    }
    if !kind.is_heap() && !kind.is_integer() && !ty.starts_with("ptr<") {
        return Err(format!(
            "a {} position requires a pointer type",
            kind.spelling()
        ));
    }
    Ok(())
}

/// Card W43-DESCRIPTOR-RESOURCE-TRACKING: every placement rule of a kind.
///
/// * A kind clause names a custody-bearing position: an owned, consumed,
///   released or out parameter, or an owned result. A borrowed position
///   touches no obligation, and a stored, removed or reallocated position is
///   heap only, because the owner cascade and the replacement relation were
///   specified for allocations and a descriptor has neither.
/// * An integer-carried kind (`descriptor`) sits on an `i32`, spells its
///   validity `sentinel`/`valid`, and has no out slot here.
/// * Every other kind sits on an admitted pointer and spells its nullability
///   `nullable`/`nonnull`, exactly as a heap position does; so `sentinel` or
///   `valid` on a heap or pointer-kind position is refused.
fn check_kinds(
    positions: &KindPositions<'_>,
    result: ResourceReturnMode,
    return_type: &str,
    result_word: Option<ValidityWord>,
    result_kind: Option<ResourceKind>,
) -> Result<DeclaredKinds, String> {
    let mut declared = DeclaredKinds {
        parameter_kinds: BTreeMap::new(),
        result_kind: ResourceKind::Heap,
    };
    for (index, mode) in positions.parameters.iter().enumerate() {
        let kind = positions.parameter_kinds[index].unwrap_or(ResourceKind::Heap);
        if kind.is_in_place() {
            in_place::check_parameter(
                kind,
                *mode,
                positions.parameter_words[index],
                &positions.parameter_types[index],
            )?;
            declared.parameter_kinds.insert(index, kind);
            continue;
        }
        if !kind.is_heap() {
            match mode {
                ResourceParameterMode::Owned { .. }
                | ResourceParameterMode::Consumed { .. }
                | ResourceParameterMode::Released { .. } => {}
                ResourceParameterMode::Out { .. } if !kind.is_integer() => {}
                ResourceParameterMode::Out { .. } => {
                    return Err(format!(
                        "a {} has no out slot in this vocabulary",
                        kind.spelling()
                    ));
                }
                ResourceParameterMode::Borrowed => {
                    return Err(
                        "a kind names a custody-bearing parameter, not a borrowed one".into(),
                    );
                }
                ResourceParameterMode::Stored { .. } | ResourceParameterMode::Removed { .. } => {
                    return Err("a stored or removed parameter is heap only".into());
                }
                ResourceParameterMode::ReleasedIfHeap { .. } => {
                    return Err("`resource_released_if_heap` is heap only".into());
                }
            }
            declared.parameter_kinds.insert(index, kind);
        }
        kind_agrees(
            kind,
            positions.parameter_words[index],
            &positions.parameter_types[index],
        )?;
    }
    in_place::check_declaration(&declared, positions.parameters, result, return_type)?;
    let kind = result_kind.unwrap_or(ResourceKind::Heap);
    if kind.is_in_place() {
        return Err(format!(
            "a {} object is initialised in caller storage, never returned",
            kind.spelling()
        ));
    }
    if !kind.is_heap() {
        if !matches!(result, ResourceReturnMode::Owned { .. }) {
            return Err("a result kind requires an owned result".into());
        }
        declared.result_kind = kind;
    }
    kind_agrees(kind, result_word, return_type)?;
    Ok(declared)
}

/// One plain parameter predicate: `resource_borrowed(p)` or
/// `resource_{owned,consumed,released,out}(p, nullable|nonnull)` (and their
/// integer-carried validity words), as `words` from [`predicate_call`].
fn plain_parameter_predicate<'w>(
    words: &[&'w str],
    expression: &str,
) -> Result<(&'w str, ResourceParameterMode, Option<ValidityWord>), String> {
    match words {
        ["resource_borrowed", p] => Ok((*p, ResourceParameterMode::Borrowed, None)),
        [name, p, null] => {
            let (nullable, word) = validity(null)?;
            let mode = match *name {
                "resource_owned" => ResourceParameterMode::Owned { nullable },
                "resource_consumed" => ResourceParameterMode::Consumed { nullable },
                "resource_released" => ResourceParameterMode::Released { nullable },
                "resource_released_if_heap" => ResourceParameterMode::ReleasedIfHeap { nullable },
                "resource_out" => ResourceParameterMode::Out { nullable },
                _ => return Err(format!("unsupported predicate `{expression}`")),
            };
            Ok((*p, mode, Some(word)))
        }
        _ => Err(format!("unsupported predicate `{expression}`")),
    }
}

fn predicate_call(source: &str) -> Result<Vec<String>, String> {
    let tokens = token_kinds(source)?;
    let [
        TokenKind::Word(name),
        TokenKind::Symbol(Symbol::LeftParen),
        args @ ..,
        TokenKind::Symbol(Symbol::RightParen),
    ] = tokens.as_slice()
    else {
        return Err(format!("unsupported predicate `{source}`"));
    };
    let mut words = vec![name.clone()];
    for (i, token) in args.iter().enumerate() {
        match (i % 2, token) {
            (0, TokenKind::Word(word)) => words.push(word.clone()),
            (1, TokenKind::Symbol(Symbol::Comma)) => {}
            _ => return Err(format!("unsupported predicate argument `{source}`")),
        }
    }
    if !args.is_empty() && args.len() % 2 == 0 {
        return Err("trailing predicate comma".into());
    }
    Ok(words)
}

/// Declaration graphs freshly reconstructed through the same loader as custody.
pub fn declaration_hypotheses(
    sources: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, qcore_schemas::hypothesis::Graph>, String> {
    use qcore_schemas::contract::PlatformScope;
    let mut graphs = BTreeMap::<String, (PlatformScope, qcore_schemas::hypothesis::Graph)>::new();
    let mut platform_scopes = BTreeMap::<String, Vec<PlatformScope>>::new();
    let mut arm_records: BTreeMap<
        String,
        (
            String,
            DeclaredAbiSignature,
            Vec<Vec<DeclaredLiteralArgument>>,
        ),
    > = BTreeMap::new();
    // Independent graph replay deliberately bypasses the memoized module
    // readings used by hot-path metadata queries.
    for (path, source) in sources {
        let reading = read_module(path, source)?;
        for declaration in reading.declarations {
            let loaded = declaration
                .loaded
                .map_err(|e| format!("{}: {e}", declaration.context))?;
            let scope = declaration.scope;
            if let Some((existing_scope, existing_graph)) = graphs.get_mut(&declaration.name) {
                if scope.is_unrestricted() {
                    if existing_scope.is_unrestricted() {
                        if !loaded.literal_arguments.is_empty()
                            && loaded
                                .hypotheses
                                .atoms
                                .keys()
                                .all(|id| id.starts_with("legacy_"))
                            && loaded.hypotheses.refinements.is_empty()
                            && loaded.hypotheses.requirements.is_empty()
                            && let Some((prev_module, prev_abi, prev_arms)) =
                                arm_records.get_mut(&declaration.name)
                            && prev_module == path
                            && *prev_abi == loaded.abi
                            && prev_arms.iter().all(|other| {
                                literal_premises_disjoint(other, &loaded.literal_arguments)
                            })
                        {
                            prev_arms.push(loaded.literal_arguments.clone());
                            for premise in loaded.hypotheses.premises.values() {
                                if !existing_graph
                                    .premises
                                    .values()
                                    .any(|p| p.erasure == premise.erasure)
                                {
                                    crate::hypothesis::append_legacy(
                                        existing_graph,
                                        premise.erasure.clone(),
                                    )?;
                                }
                            }
                            crate::hypothesis::validate(existing_graph)?;
                            continue;
                        }
                        return Err("hypothesis: duplicate declaration".into());
                    }
                    let (prev_scope, _) = graphs.remove(&declaration.name).unwrap();
                    platform_scopes
                        .entry(declaration.name.clone())
                        .or_default()
                        .push(prev_scope);
                    if !loaded.literal_arguments.is_empty() {
                        arm_records.insert(
                            declaration.name.clone(),
                            (
                                path.clone(),
                                loaded.abi.clone(),
                                vec![loaded.literal_arguments.clone()],
                            ),
                        );
                    }
                    graphs.insert(declaration.name, (scope, loaded.hypotheses));
                } else {
                    let overlaps_override = platform_scopes
                        .get(&declaration.name)
                        .is_some_and(|vs| vs.iter().any(|s| s.overlaps(&scope)));
                    let overlaps_base =
                        !existing_scope.is_unrestricted() && existing_scope.overlaps(&scope);
                    if overlaps_override || overlaps_base {
                        return Err("hypothesis: duplicate declaration".into());
                    }
                    platform_scopes
                        .entry(declaration.name.clone())
                        .or_default()
                        .push(scope);
                }
            } else {
                if scope.is_unrestricted() && !loaded.literal_arguments.is_empty() {
                    arm_records.insert(
                        declaration.name.clone(),
                        (
                            path.clone(),
                            loaded.abi.clone(),
                            vec![loaded.literal_arguments.clone()],
                        ),
                    );
                }
                graphs.insert(declaration.name, (scope, loaded.hypotheses));
            }
        }
    }
    Ok(graphs
        .into_iter()
        .map(|(name, (_, graph))| (name, graph))
        .collect())
}

#[cfg(test)]
mod scalar_record_result_tests {
    use super::*;

    fn load_single(body: &str) -> Result<ResourceContracts, String> {
        load_resource_contract_sources(&BTreeMap::from([(
            "record_result.qv".to_owned(),
            format!("module contract;\n\n{body}"),
        )]))
    }

    #[test]
    fn record_result_admits_resource_return_none() {
        let contracts = load_single(
            "\
extern fn k_read_tag(reader: ptr<mut, u8>) -> record
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    ensures normal resource_return_none();
};
",
        )
        .expect("`-> record` with `resource_return_none()` must load");
        let sigs = declared_abi_signatures_of_cached(&contracts).expect("ABI signatures");
        assert_eq!(sigs["k_read_tag"].result, RECORD_ABI_TYPE);
    }

    #[test]
    fn record_result_rejects_non_none_return_modes() {
        for return_clause in [
            "ensures normal resource_return_owned(nullable);",
            "ensures normal resource_return_owned(nonnull);",
            "ensures normal resource_return_alias(reader, nullable);",
            "ensures normal resource_return_interior(reader, nullable);",
            "ensures normal resource_return_borrowed_from(reader, nullable);",
            "ensures normal resource_return_slot_pointee(reader);",
        ] {
            let source = format!(
                "\
extern fn k_bad_tag(reader: ptr<mut, u8>) -> record
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(reader);
    {return_clause}
}};
"
            );
            let err = load_single(&source)
                .expect_err(&format!("`-> record` must reject `{return_clause}`"));
            assert!(
                !err.is_empty(),
                "rejection error for `{return_clause}` must be non-empty"
            );
        }
    }
}

#[cfg(test)]
mod origin_dispatched_release_tests {
    use super::*;

    fn load_single(body: &str) -> Result<ResourceContracts, String> {
        load_resource_contract_sources(&BTreeMap::from([(
            "origin_dispatched_release.qv".to_owned(),
            format!("module contract;\n\n{body}"),
        )]))
    }

    #[test]
    fn loads_nullable_and_nonnull_released_if_heap() {
        let contracts = load_single(
            "\
extern fn dec_destroy(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released_if_heap(p, nullable);
    ensures normal resource_return_none();
};

extern fn dec_destroy_strict(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released_if_heap(p, nonnull);
    ensures normal resource_return_none();
};
",
        )
        .expect("nullable and nonnull `resource_released_if_heap` must load");
        assert_eq!(
            contracts.contract("dec_destroy").unwrap().parameters,
            vec![ResourceParameterMode::ReleasedIfHeap { nullable: true }]
        );
        assert_eq!(
            contracts.contract("dec_destroy_strict").unwrap().parameters,
            vec![ResourceParameterMode::ReleasedIfHeap { nullable: false }]
        );
    }

    #[test]
    fn rejects_non_pointer_parameter() {
        let err = load_single(
            "\
extern fn bad_destroy(fd: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released_if_heap(fd, nullable);
    ensures normal resource_return_none();
};
",
        )
        .expect_err("non-pointer parameter must be rejected");
        assert!(err.contains("pointer"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_duplicate_and_conflicting_modes() {
        for extra in [
            "ensures normal resource_released_if_heap(p, nullable);",
            "ensures normal resource_released(p, nullable);",
            "ensures normal resource_borrowed(p);",
        ] {
            let err = load_single(&format!(
                "\
extern fn bad_dup(p: ptr<mut, u8>) -> unit
contract {{
    requires resource_contract_v1;
    ensures normal resource_released_if_heap(p, nullable);
    {extra}
    ensures normal resource_return_none();
}};
"
            ))
            .expect_err("duplicate/conflicting mode must be rejected");
            assert!(err.contains("duplicate mode"), "unexpected error: {err}");
        }
    }

    #[test]
    fn rejects_non_heap_resource_kind() {
        let err = load_single(
            "\
extern fn bad_kind(s: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released_if_heap(s, nullable);
    ensures normal resource_kind(s, stream);
    ensures normal resource_return_none();
};
",
        )
        .expect_err("non-heap kind on `resource_released_if_heap` must be rejected");
        assert!(err.contains("heap only"), "unexpected error: {err}");
    }
}

#[cfg(test)]
mod arena_conditional_loader_tests {
    use super::*;

    fn load_single(source: &str) -> Result<ResourceContracts, String> {
        load_resource_contract_sources(&BTreeMap::from([(
            "arena_conditional.qv".to_owned(),
            format!("module contract;\n{source}"),
        )]))
    }

    #[test]
    fn loads_nullable_and_nonnull_arena_or_owned() {
        let contracts = load_single(
            "\
extern fn item_create_in(arena: ptr<mut, u8>, count: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_borrowed(count);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};

extern fn item_create_in_nonnull(count: usize, arena: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(count);
    ensures normal resource_borrowed(arena);
    ensures normal resource_return_arena_or_owned(arena, nonnull);
};
",
        )
        .expect("nullable and nonnull `resource_return_arena_or_owned` must load");
        assert_eq!(
            contracts.contract("item_create_in").unwrap().result,
            ResourceReturnMode::ArenaOrOwned {
                arena_param: 0,
                nullable: true,
            }
        );
        assert_eq!(
            contracts.contract("item_create_in_nonnull").unwrap().result,
            ResourceReturnMode::ArenaOrOwned {
                arena_param: 1,
                nullable: false,
            }
        );
    }

    #[test]
    fn rejects_non_pointer_return_type_for_arena_or_owned() {
        let err = load_single(
            "\
extern fn bad_ret(arena: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};
",
        )
        .expect_err("non-pointer return type must be rejected");
        assert!(err.contains("pointer"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_non_pointer_and_double_pointer_arena_param() {
        let scalar_err = load_single(
            "\
extern fn bad_scalar_arena(arena: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};
",
        )
        .expect_err("scalar arena parameter must be rejected");
        assert!(
            scalar_err.contains("depth-one pointer"),
            "unexpected error: {scalar_err}"
        );

        let double_ptr_err = load_single(
            "\
extern fn bad_double_ptr(arena: ptr<mut, ptr<mut, u8>>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};
",
        )
        .expect_err("double-pointer arena parameter must be rejected");
        assert!(
            double_ptr_err.contains("depth-one pointer"),
            "unexpected error: {double_ptr_err}"
        );
    }

    #[test]
    fn rejects_non_borrowed_arena_param() {
        let err = load_single(
            "\
extern fn bad_arena_mode(arena: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_released(arena, nullable);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};
",
        )
        .expect_err("non-borrowed arena parameter must be rejected");
        assert!(err.contains("borrowed"), "unexpected error: {err}");
    }

    #[test]
    fn rejects_duplicate_and_conflicting_return_modes() {
        for extra in [
            "ensures normal resource_return_arena_or_owned(arena, nullable);",
            "ensures normal resource_return_owned(nullable);",
            "ensures normal resource_return_none();",
        ] {
            let err = load_single(&format!(
                "\
extern fn bad_dup(arena: ptr<mut, u8>) -> ptr<mut, u8>
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_return_arena_or_owned(arena, nullable);
    {extra}
}};
"
            ))
            .expect_err("conflicting return mode must be rejected");
            assert!(
                err.contains("duplicate result mode"),
                "unexpected error: {err}"
            );
        }
    }

    #[test]
    fn rejects_non_heap_return_kind() {
        let err = load_single(
            "\
extern fn bad_kind(arena: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_return_arena_or_owned(arena, nullable);
    ensures normal resource_return_kind(stream);
};
",
        )
        .expect_err("non-heap return kind must be rejected");
        assert!(
            err.contains("result kind requires an owned result"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn loads_valid_resource_member_out_clauses() {
        let contracts = load_single(
            "\
extern fn fill_fields(obj: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_member_out(obj, description, nonnull);
    ensures normal resource_member_out(obj, label, nullable);
    ensures normal resource_return_none();
};
",
        )
        .expect("valid `resource_member_out` clauses must load");
        let contract = contracts
            .contract("fill_fields")
            .expect("fill_fields contract present");
        assert_eq!(
            contract.member_slot_outs,
            vec![
                qcore_schemas::contract::MemberSlotOutEffect {
                    parameter: 0,
                    field: "description".to_owned(),
                    nullable: false,
                },
                qcore_schemas::contract::MemberSlotOutEffect {
                    parameter: 0,
                    field: "label".to_owned(),
                    nullable: true,
                },
            ]
        );
    }

    #[test]
    fn rejects_invalid_resource_member_out_clauses() {
        let cases = [
            // Non-borrowed parameter mode
            "\
extern fn bad_mode(obj: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(obj, nonnull);
    ensures normal resource_member_out(obj, description, nonnull);
    ensures normal resource_return_none();
};
",
            // Const pointer parameter
            "\
extern fn bad_const(obj: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_member_out(obj, description, nonnull);
    ensures normal resource_return_none();
};
",
            // Duplicate (parameter, field)
            "\
extern fn bad_dup(obj: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_member_out(obj, description, nonnull);
    ensures normal resource_member_out(obj, description, nullable);
    ensures normal resource_return_none();
};
",
            // Non-heap kind
            "\
extern fn bad_kind(obj: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(obj);
    ensures normal resource_kind(obj, stream);
    ensures normal resource_member_out(obj, description, nonnull);
    ensures normal resource_return_none();
};
",
        ];
        for (idx, src) in cases.iter().enumerate() {
            assert!(
                load_single(src).is_err(),
                "invalid resource_member_out case {idx} must be rejected"
            );
        }
    }

    #[test]
    fn loads_valid_resource_field_unchanged_clauses() {
        let contracts = load_single(
            "\
extern fn sp_process(task: ptr<mut, u8>, cfg: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(task);
    ensures normal resource_borrowed(cfg);
    ensures normal resource_field_unchanged(task, aggregate_keys);
    ensures normal resource_field_unchanged(task, window.type);
    ensures normal resource_field_unchanged(cfg, storage_rejected_limit);
    ensures normal resource_return_none();
};
",
        )
        .expect("valid `resource_field_unchanged` clauses must load");
        let contract = contracts
            .contract("sp_process")
            .expect("sp_process contract present");
        assert_eq!(
            contract.field_unchanged,
            vec![
                qcore_schemas::contract::FieldUnchangedEffect {
                    param_index: 0,
                    field_path: vec!["aggregate_keys".to_owned()],
                },
                qcore_schemas::contract::FieldUnchangedEffect {
                    param_index: 0,
                    field_path: vec!["window".to_owned(), "type".to_owned()],
                },
                qcore_schemas::contract::FieldUnchangedEffect {
                    param_index: 1,
                    field_path: vec!["storage_rejected_limit".to_owned()],
                },
            ]
        );
    }

    #[test]
    fn rejects_invalid_resource_field_unchanged_clauses() {
        let cases = [
            // Non-borrowed parameter mode
            "\
extern fn bad_mode(ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(ctx, nonnull);
    ensures normal resource_field_unchanged(ctx, flags);
    ensures normal resource_return_none();
};
",
            // Non-pointer parameter
            "\
extern fn bad_scalar(n: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_field_unchanged(n, flags);
    ensures normal resource_return_none();
};
",
            // Depth-two pointer parameter
            "\
extern fn bad_double_ptr(pp: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pp);
    ensures normal resource_field_unchanged(pp, flags);
    ensures normal resource_return_none();
};
",
            // Invalid dotted path
            "\
extern fn bad_path(ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_field_unchanged(ctx, window..type);
    ensures normal resource_return_none();
};
",
            // Duplicate (param, field_path)
            "\
extern fn bad_dup(ctx: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_field_unchanged(ctx, window.type);
    ensures normal resource_field_unchanged(ctx, window.type);
    ensures normal resource_return_none();
};
",
        ];
        for (idx, src) in cases.iter().enumerate() {
            assert!(
                load_single(src).is_err(),
                "invalid resource_field_unchanged case {idx} must be rejected"
            );
        }
    }

    #[test]
    fn loads_valid_resource_consumed_on_nonnull_result_clauses() {
        let contracts = load_single(
            "\
extern fn wrap_variant(arena: ptr<mut, u8>, value: ptr<mut, u8>, extra: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_borrowed(value);
    ensures normal resource_borrowed(extra);
    ensures normal resource_consumed_on_nonnull_result(value, nonnull);
    ensures normal resource_consumed_on_nonnull_result(extra, nullable);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};
",
        )
        .expect("valid `resource_consumed_on_nonnull_result` clauses must load");
        let contract = contracts
            .contract("wrap_variant")
            .expect("wrap_variant contract present");
        assert_eq!(
            contract.ptr_nullness_handoffs,
            vec![
                qcore_schemas::contract::PtrNullnessHandoffEffect {
                    param_index: 1,
                    nullable: false,
                },
                qcore_schemas::contract::PtrNullnessHandoffEffect {
                    param_index: 2,
                    nullable: true,
                },
            ]
        );
    }

    #[test]
    fn rejects_invalid_resource_consumed_on_nonnull_result_clauses() {
        let cases = [
            // Non-pointer return type
            "\
extern fn bad_ret(value: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_consumed_on_nonnull_result(value, nonnull);
    ensures normal resource_return_none();
};
",
            // Non-borrowed parameter mode
            "\
extern fn bad_mode(value: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(value, nonnull);
    ensures normal resource_consumed_on_nonnull_result(value, nonnull);
    ensures normal resource_return_owned(nullable);
};
",
            // Non-pointer parameter
            "\
extern fn bad_scalar(n: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_consumed_on_nonnull_result(n, nonnull);
    ensures normal resource_return_owned(nullable);
};
",
            // Depth-two pointer parameter
            "\
extern fn bad_double_ptr(pp: ptr<mut, ptr<mut, u8>>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(pp);
    ensures normal resource_consumed_on_nonnull_result(pp, nonnull);
    ensures normal resource_return_owned(nullable);
};
",
            // Duplicate parameter clause
            "\
extern fn bad_dup(value: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_consumed_on_nonnull_result(value, nonnull);
    ensures normal resource_consumed_on_nonnull_result(value, nullable);
    ensures normal resource_return_owned(nullable);
};
",
            // Invalid nullability keyword
            "\
extern fn bad_nullability(value: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_consumed_on_nonnull_result(value, maybe);
    ensures normal resource_return_owned(nullable);
};
",
            // Non-heap kind
            "\
extern fn bad_kind(value: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_kind(value, stream);
    ensures normal resource_consumed_on_nonnull_result(value, nonnull);
    ensures normal resource_return_owned(nullable);
};
",
        ];
        for (idx, src) in cases.iter().enumerate() {
            assert!(
                load_single(src).is_err(),
                "invalid resource_consumed_on_nonnull_result case {idx} must be rejected"
            );
        }
    }

    #[test]
    fn loads_valid_event_registration_clauses() {
        let contracts = load_single(
            "\
extern fn mk_event_add(evl: ptr<mut, u8>, fd: i32, type_id: i32, mask: u32, event: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(type_id);
    ensures normal resource_borrowed(mask);
    ensures normal resource_borrowed(event);
    ensures normal resource_event_registered(evl, event);
    ensures normal resource_return_none();
};

extern fn mk_event_del(evl: ptr<mut, u8>, event: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(event);
    ensures normal resource_event_unregistered(evl, event);
    ensures normal resource_return_none();
};
",
        )
        .expect("valid event registration clauses must load");
        assert_eq!(
            contracts
                .contract("mk_event_add")
                .expect("mk_event_add contract present")
                .event_registrations,
            vec![qcore_schemas::contract::EventRegistrationEffect {
                loop_param: 0,
                owner_param: 4,
                op: qcore_schemas::contract::EventRegistrationOp::Register,
            }]
        );
        assert_eq!(
            contracts
                .contract("mk_event_del")
                .expect("mk_event_del contract present")
                .event_registrations,
            vec![qcore_schemas::contract::EventRegistrationEffect {
                loop_param: 0,
                owner_param: 1,
                op: qcore_schemas::contract::EventRegistrationOp::Unregister,
            }]
        );
    }

    #[test]
    fn rejects_invalid_event_registration_clauses() {
        let cases = [
            // Non-borrowed loop parameter
            "\
extern fn bad_loop_mode(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(evl, nonnull);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_registered(evl, owner);
    ensures normal resource_return_none();
};
",
            // Non-borrowed owner parameter
            "\
extern fn bad_owner_mode(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_owned(owner, nonnull);
    ensures normal resource_event_unregistered(evl, owner);
    ensures normal resource_return_none();
};
",
            // Duplicate parameter (evl == owner)
            "\
extern fn bad_same_param(evl: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_event_registered(evl, evl);
    ensures normal resource_return_none();
};
",
            // Non-pointer parameter
            "\
extern fn bad_scalar(evl: i32, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_registered(evl, owner);
    ensures normal resource_return_none();
};
",
            // Depth-two pointer parameter
            "\
extern fn bad_double_ptr(evl: ptr<mut, u8>, owner: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_registered(evl, owner);
    ensures normal resource_return_none();
};
",
            // Duplicate clause for same (evl, owner)
            "\
extern fn bad_dup(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_registered(evl, owner);
    ensures normal resource_event_unregistered(evl, owner);
    ensures normal resource_return_none();
};
",
        ];
        for (idx, src) in cases.iter().enumerate() {
            assert!(
                load_single(src).is_err(),
                "invalid event registration case {idx} must be rejected"
            );
        }
    }

    #[test]
    fn load_unioned_integrates_compatible_same_named_custody_contracts() {
        let base = "\
module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_field_unchanged(evl, max_events);
    ensures normal resource_return_none();
};
";
        let reg = "\
module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_registered(evl, owner);
    ensures normal resource_return_none();
};
";
        let sources = BTreeMap::from([
            ("a/base.qv".to_owned(), base.to_owned()),
            ("b/reg.qv".to_owned(), reg.to_owned()),
        ]);
        let contracts = load_resource_contract_sources_unioned(&sources)
            .expect("compatible same-named custody declarations must union");
        let fc = contracts
            .contract("mk_event_add_demo")
            .expect("merged contract present");
        assert_eq!(fc.field_unchanged.len(), 1);
        assert_eq!(fc.event_registrations.len(), 1);

        // Contradictory custody mode must still fail closed.
        let bad_mode = "\
module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_released(owner, nonnull);
    ensures normal resource_return_none();
};
";
        let conflict_sources = BTreeMap::from([
            ("a/base.qv".to_owned(), base.to_owned()),
            ("b/bad.qv".to_owned(), bad_mode.to_owned()),
        ]);
        let err = load_resource_contract_sources_unioned(&conflict_sources)
            .expect_err("conflicting custody mode must fail closed");
        assert!(err.contains("conflicting parameter custody modes"), "{err}");

        // Contradictory event registration op must fail closed.
        let unreg = "\
module contract;

extern fn mk_event_add_demo(evl: ptr<mut, u8>, owner: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(evl);
    ensures normal resource_borrowed(owner);
    ensures normal resource_event_unregistered(evl, owner);
    ensures normal resource_return_none();
};
";
        let ev_conflict = BTreeMap::from([
            ("a/reg.qv".to_owned(), reg.to_owned()),
            ("b/unreg.qv".to_owned(), unreg.to_owned()),
        ]);
        let err = load_resource_contract_sources_unioned(&ev_conflict)
            .expect_err("conflicting register vs unregister must fail closed");
        assert!(err.contains("conflicting event registration op"), "{err}");
    }

    #[test]
    fn loads_valid_callback_return_out_clauses() {
        let source = "\
module contract;

extern fn cio_chunk_get_content_copy(
    ch: ptr<mut, u8>,
    out_buf: ptr<mut, ptr<mut, u8>>,
    out_size: ptr<mut, u8>
) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_borrowed(out_size);
    ensures normal resource_return_none();
    ensures normal resource_callback_member_invoked(ch, cio_ctx.log_cb);
    ensures normal resource_on_return(eq, 0, resource_out(out_buf, nonnull));
};
";
        let sources = BTreeMap::from([("chunkio/cio_chunk.qv".to_owned(), source.to_owned())]);
        let contracts = load_resource_contract_sources(&sources)
            .expect("valid CallbackReturnOut (§C04.30) clauses must load");
        let contract = contracts
            .contract("cio_chunk_get_content_copy")
            .expect("function contract present in plain function map");
        assert_eq!(
            contract.callback_return_outs,
            vec![qcore_schemas::contract::CallbackReturnOutEffect {
                holder_param: 0,
                struct_tag: "cio_ctx".to_owned(),
                field_name: "log_cb".to_owned(),
                return_relation: qcore_schemas::relational_post::ReturnRelation::new(
                    qcore_schemas::relational_post::RelationOp::Eq,
                    0,
                ),
                out_param: 1,
                nullable: false,
            }]
        );
    }

    #[test]
    fn rejects_invalid_callback_return_out_clauses() {
        let invalid_cases = [
            // Non-pointer-to-pointer out parameter.
            "\
module contract;

extern fn bad_out_ty(ch: ptr<mut, u8>, out_buf: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_return_none();
    ensures normal resource_callback_member_invoked(ch, cio_ctx.log_cb);
    ensures normal resource_on_return(eq, 0, resource_out(out_buf, nonnull));
};
",
            // Malformed callback member path (not TAG.FIELD).
            "\
module contract;

extern fn bad_member(ch: ptr<mut, u8>, out_buf: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_return_none();
    ensures normal resource_callback_member_invoked(ch, log_cb);
    ensures normal resource_on_return(eq, 0, resource_out(out_buf, nonnull));
};
",
            // Non-borrowed out parameter mode.
            "\
module contract;

extern fn bad_mode(ch: ptr<mut, u8>, out_buf: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_out(out_buf, nonnull);
    ensures normal resource_return_none();
    ensures normal resource_callback_member_invoked(ch, cio_ctx.log_cb);
    ensures normal resource_on_return(eq, 0, resource_out(out_buf, nonnull));
};
",
            // Non-signed-integer return type.
            "\
module contract;

extern fn bad_ret(ch: ptr<mut, u8>, out_buf: ptr<mut, ptr<mut, u8>>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_return_none();
    ensures normal resource_callback_member_invoked(ch, cio_ctx.log_cb);
    ensures normal resource_on_return(eq, 0, resource_out(out_buf, nonnull));
};
",
            // Duplicate out parameter.
            "\
module contract;

extern fn dup_out(ch: ptr<mut, u8>, out_buf: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(out_buf);
    ensures normal resource_return_none();
    ensures normal resource_callback_member_invoked(ch, cio_ctx.log_cb);
    ensures normal resource_on_return(eq, 0, resource_out(out_buf, nonnull));
    ensures normal resource_on_return(eq, 1, resource_out(out_buf, nullable));
};
",
        ];

        for (idx, source) in invalid_cases.iter().enumerate() {
            let sources = BTreeMap::from([("bad.qv".to_owned(), (*source).to_owned())]);
            assert!(
                load_resource_contract_sources(&sources).is_err(),
                "invalid CallbackReturnOut case {idx} must be rejected"
            );
        }
    }

    #[test]
    fn loads_valid_conditional_release_clauses() {
        let source = "\
module contract;

extern fn flb_tls_session_destroy(session: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(session);
    ensures normal resource_released_on_return(session, eq, 0, nullable);
    ensures normal resource_return_none();
};

extern fn strict_destroy(handle: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(handle);
    ensures normal resource_released_on_return(handle, ge, 0, nonnull);
    ensures normal resource_return_none();
};
";
        let sources = BTreeMap::from([("fluent_bit/flb_tls.qv".to_owned(), source.to_owned())]);
        let contracts = load_resource_contract_sources(&sources)
            .expect("valid ConditionalRelease (§C04.25.2 / §C04.31) clauses must load");

        let destroy = contracts
            .contract("flb_tls_session_destroy")
            .expect("flb_tls_session_destroy contract present");
        assert_eq!(
            destroy.conditional_releases,
            vec![qcore_schemas::contract::ConditionalReleaseEffect {
                param_index: 0,
                return_relation: qcore_schemas::relational_post::ReturnRelation::new(
                    qcore_schemas::relational_post::RelationOp::Eq,
                    0,
                ),
                nullable: true,
            }]
        );

        let strict = contracts
            .contract("strict_destroy")
            .expect("strict_destroy contract present");
        assert_eq!(
            strict.conditional_releases,
            vec![qcore_schemas::contract::ConditionalReleaseEffect {
                param_index: 0,
                return_relation: qcore_schemas::relational_post::ReturnRelation::new(
                    qcore_schemas::relational_post::RelationOp::Ge,
                    0,
                ),
                nullable: false,
            }]
        );
    }

    #[test]
    fn rejects_invalid_conditional_release_clauses() {
        let invalid_cases = [
            // Non-pointer parameter.
            "\
module contract;

extern fn bad_param_ty(fd: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fd);
    ensures normal resource_released_on_return(fd, eq, 0, nullable);
    ensures normal resource_return_none();
};
",
            // Non-integer return type.
            "\
module contract;

extern fn bad_ret_ty(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_released_on_return(p, eq, 0, nullable);
    ensures normal resource_return_none();
};
",
            // Non-borrowed parameter mode.
            "\
module contract;

extern fn bad_mode(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_released_on_return(p, eq, 0, nullable);
    ensures normal resource_return_none();
};
",
            // Duplicate clause for the same parameter.
            "\
module contract;

extern fn dup_param(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_released_on_return(p, eq, 0, nullable);
    ensures normal resource_released_on_return(p, ne, 0, nonnull);
    ensures normal resource_return_none();
};
",
            // Invalid comparison operator.
            "\
module contract;

extern fn bad_op(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_released_on_return(p, approx, 0, nullable);
    ensures normal resource_return_none();
};
",
            // Invalid nullability keyword.
            "\
module contract;

extern fn bad_null(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_released_on_return(p, eq, 0, maybe);
    ensures normal resource_return_none();
};
",
        ];

        for (idx, source) in invalid_cases.iter().enumerate() {
            let sources = BTreeMap::from([("bad.qv".to_owned(), (*source).to_owned())]);
            assert!(
                load_resource_contract_sources(&sources).is_err(),
                "invalid ConditionalRelease case {idx} must be rejected"
            );
        }
    }

    #[test]
    fn loads_and_validates_struct_field_arena_return_clauses() {
        let valid_source = "\
module contract;

extern fn json_cfl_kvlist_create(builder: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_arena_or_owned(builder.arena, nullable);
};

extern fn otel_cfl_kvlist_create_strict(key: ptr<const, u8>, builder: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(key);
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_arena_or_owned(builder.arena, nonnull);
};

extern fn bare_arena_create(arena: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};
";
        let sources =
            BTreeMap::from([("struct_field_arena.qv".to_owned(), valid_source.to_owned())]);
        let contracts = load_resource_contract_sources(&sources)
            .expect("valid StructFieldArenaReturn (§C04.24.2 / §C04.32) clauses must load");

        let kv = contracts
            .functions()
            .get("json_cfl_kvlist_create")
            .expect("json_cfl_kvlist_create contract");
        assert_eq!(kv.result, ResourceReturnMode::None);
        assert_eq!(
            kv.struct_field_arena_return,
            Some(qcore_schemas::contract::StructFieldArenaReturnEffect {
                base_param: 0,
                field_name: "arena".to_owned(),
                nullable: true,
            })
        );

        let strict = contracts
            .functions()
            .get("otel_cfl_kvlist_create_strict")
            .expect("otel_cfl_kvlist_create_strict contract");
        assert_eq!(strict.result, ResourceReturnMode::None);
        assert_eq!(
            strict.struct_field_arena_return,
            Some(qcore_schemas::contract::StructFieldArenaReturnEffect {
                base_param: 1,
                field_name: "arena".to_owned(),
                nullable: false,
            })
        );

        // Card U3 (§C04.24) bare-parameter form remains unaffected.
        let bare = contracts
            .functions()
            .get("bare_arena_create")
            .expect("bare_arena_create contract");
        assert_eq!(
            bare.result,
            ResourceReturnMode::ArenaOrOwned {
                arena_param: 0,
                nullable: true,
            }
        );
        assert_eq!(bare.struct_field_arena_return, None);

        let invalid_cases = [
            // Non-pointer return type.
            "\
module contract;

extern fn bad_ret(builder: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_arena_or_owned(builder.arena, nullable);
};
",
            // Non-borrowed base parameter.
            "\
module contract;

extern fn bad_mode(builder: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(builder, nonnull);
    ensures normal resource_return_arena_or_owned(builder.arena, nullable);
};
",
            // Non-pointer base parameter.
            "\
module contract;

extern fn bad_base_ty(builder: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_arena_or_owned(builder.arena, nullable);
};
",
            // Multi-level field path rejected.
            "\
module contract;

extern fn bad_path(builder: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_arena_or_owned(builder.inner.arena, nullable);
};
",
            // Duplicate return mode.
            "\
module contract;

extern fn dup_return(builder: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_arena_or_owned(builder.arena, nullable);
    ensures normal resource_return_none();
};
",
            // Invalid nullability keyword.
            "\
module contract;

extern fn bad_null(builder: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_arena_or_owned(builder.arena, maybe);
};
",
        ];

        for (idx, source) in invalid_cases.iter().enumerate() {
            let sources = BTreeMap::from([("bad.qv".to_owned(), (*source).to_owned())]);
            assert!(
                load_resource_contract_sources(&sources).is_err(),
                "invalid StructFieldArenaReturn case {idx} must be rejected"
            );
        }
    }

    #[test]
    fn loads_and_validates_multi_parent_borrow_clauses() {
        let valid_source = "\
module contract;

extern fn resolve_path(path: ptr<const, u8>, cfg: ptr<mut, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(path);
    ensures normal resource_borrowed(cfg);
    ensures normal resource_return_borrowed_from_any(path, cfg, nullable);
};

extern fn pick_strict(flags: i32, a: ptr<const, u8>, b: ptr<mut, u8>, c: ptr<const, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(flags);
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_borrowed(c);
    ensures normal resource_return_borrowed_from_any(a, b, c, nonnull);
};
";
        let sources =
            BTreeMap::from([("multi_parent_borrow.qv".to_owned(), valid_source.to_owned())]);
        let contracts = load_resource_contract_sources(&sources)
            .expect("valid MultiParentBorrow (§C04.15.2 / §C04.33) clauses must load");

        let resolve = contracts
            .functions()
            .get("resolve_path")
            .expect("resolve_path contract");
        assert_eq!(resolve.result, ResourceReturnMode::None);
        assert_eq!(
            resolve.multi_parent_borrow,
            Some(qcore_schemas::contract::MultiParentBorrowEffect {
                parent_params: vec![0, 1],
                nullable: true,
            })
        );

        let strict = contracts
            .functions()
            .get("pick_strict")
            .expect("pick_strict contract");
        assert_eq!(strict.result, ResourceReturnMode::None);
        assert_eq!(
            strict.multi_parent_borrow,
            Some(qcore_schemas::contract::MultiParentBorrowEffect {
                parent_params: vec![1, 2, 3],
                nullable: false,
            })
        );

        let invalid_cases = [
            // Non-pointer return type.
            "\
module contract;

extern fn bad_ret(a: ptr<const, u8>, b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_borrowed_from_any(a, b, nullable);
};
",
            // Non-borrowed parent parameter.
            "\
module contract;

extern fn bad_mode(a: ptr<mut, u8>, b: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(a, nonnull);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_borrowed_from_any(a, b, nullable);
};
",
            // Duplicate parent parameter.
            "\
module contract;

extern fn dup_parent(a: ptr<mut, u8>, b: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_borrowed_from_any(a, a, nullable);
};
",
            // Empty parent list.
            "\
module contract;

extern fn empty_parents(a: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_return_borrowed_from_any(nullable);
};
",
            // Duplicate return mode.
            "\
module contract;

extern fn dup_return(a: ptr<mut, u8>, b: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_borrowed_from_any(a, b, nullable);
    ensures normal resource_return_none();
};
",
            // Invalid nullability keyword.
            "\
module contract;

extern fn bad_null(a: ptr<mut, u8>, b: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_borrowed_from_any(a, b, maybe);
};
",
        ];

        for (idx, source) in invalid_cases.iter().enumerate() {
            let sources = BTreeMap::from([("bad.qv".to_owned(), (*source).to_owned())]);
            assert!(
                load_resource_contract_sources(&sources).is_err(),
                "invalid MultiParentBorrow case {idx} must be rejected"
            );
        }
    }

    #[test]
    fn loads_and_validates_errno_write_set_clauses() {
        let valid_source = "\
module contract;

extern fn f_no_store(s: ptr<const, u8>) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    ensures normal resource_errno_no_store();
};

extern fn f_no_store_on_success(n: i64) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_errno_no_store_on_success();
};

extern fn f_may_store(s: ptr<const, u8>) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    ensures normal resource_errno_may_store(22, 34);
};

extern fn f_plain(s: ptr<const, u8>) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
};
";
        let sources = BTreeMap::from([("errno_ws.qv".to_owned(), valid_source.to_owned())]);
        let loaded = load_resource_contract_sources(&sources)
            .expect("valid errno write-set contracts must load");
        assert_eq!(
            loaded.contract("f_no_store").unwrap().errno_write_set,
            Some(qcore_schemas::contract::ErrnoWriteSet::NoStore)
        );
        assert_eq!(
            loaded
                .contract("f_no_store_on_success")
                .unwrap()
                .errno_write_set,
            Some(qcore_schemas::contract::ErrnoWriteSet::NoStoreOnSuccess)
        );
        assert_eq!(
            loaded.contract("f_may_store").unwrap().errno_write_set,
            Some(qcore_schemas::contract::ErrnoWriteSet::MayStore(
                BTreeSet::from(["22".to_owned(), "34".to_owned()])
            ))
        );
        assert_eq!(loaded.contract("f_plain").unwrap().errno_write_set, None);

        let conflicting = "\
module contract;

extern fn f_conflict(s: ptr<const, u8>) -> i64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
    ensures normal resource_errno_no_store();
    ensures normal resource_errno_may_store(34);
};
";
        assert!(
            load_resource_contract_sources(&BTreeMap::from([(
                "conflict.qv".to_owned(),
                conflicting.to_owned()
            )]))
            .is_err(),
            "conflicting errno write-set clauses must be rejected"
        );
    }

    #[test]
    fn realloc_reads_before_free_parses_and_validates_fail_closed() {
        let valid = "\
module contract;

extern fn cfl_sds_cat_tol(s: ptr<mut, u8>, str: ptr<const, u8>, len: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(s, nullable);
    ensures normal resource_borrowed(str);
    ensures normal resource_borrowed(len);
    ensures normal resource_realloc_reads_before_free(str);
    ensures normal resource_realloc_reads_before_free(len);
    ensures normal resource_return_reallocated(s, nullable);
};

extern fn flb_sds_increase_tol(s: ptr<mut, u8>, len: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(s, nonnull);
    ensures normal resource_borrowed(len);
    ensures normal resource_realloc_reads_before_free(len);
    ensures normal resource_return_reallocated(s, nullable);
};
";
        let loaded = load_resource_contract_sources(&BTreeMap::from([(
            "realloc_tol.qv".to_owned(),
            valid.to_owned(),
        )]))
        .expect("valid realloc_reads_before_free contracts must load");

        let cat = loaded.contract("cfl_sds_cat_tol").expect("cfl_sds_cat_tol");
        assert!(!cat.realloc_tolerates_co_actual(0));
        assert!(cat.realloc_tolerates_co_actual(1));
        assert!(cat.realloc_tolerates_co_actual(2));

        let inc = loaded
            .contract("flb_sds_increase_tol")
            .expect("flb_sds_increase_tol");
        assert!(!inc.realloc_tolerates_co_actual(0));
        assert!(inc.realloc_tolerates_co_actual(1));

        let invalid_cases = [
            // Not a `resource_return_reallocated` declaration.
            "\
module contract;

extern fn not_realloc(s: ptr<mut, u8>, str: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(str);
    ensures normal resource_realloc_reads_before_free(str);
    ensures normal resource_return_owned(nullable);
};
",
            // Names the reallocated parameter itself.
            "\
module contract;

extern fn self_param(s: ptr<mut, u8>, len: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(s, nonnull);
    ensures normal resource_borrowed(len);
    ensures normal resource_realloc_reads_before_free(s);
    ensures normal resource_return_reallocated(s, nullable);
};
",
            // Names a non-borrowed parameter (`resource_owned`).
            "\
module contract;

extern fn non_borrowed(s: ptr<mut, u8>, other: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(s, nonnull);
    ensures normal resource_owned(other, nullable);
    ensures normal resource_realloc_reads_before_free(other);
    ensures normal resource_return_reallocated(s, nullable);
};
",
            // Duplicate `resource_realloc_reads_before_free` for the same parameter.
            "\
module contract;

extern fn dup_tol(s: ptr<mut, u8>, str: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(s, nonnull);
    ensures normal resource_borrowed(str);
    ensures normal resource_realloc_reads_before_free(str);
    ensures normal resource_realloc_reads_before_free(str);
    ensures normal resource_return_reallocated(s, nullable);
};
",
        ];

        for (idx, source) in invalid_cases.iter().enumerate() {
            let sources = BTreeMap::from([("bad.qv".to_owned(), (*source).to_owned())]);
            assert!(
                load_resource_contract_sources(&sources).is_err(),
                "invalid realloc_reads_before_free case {idx} must be rejected"
            );
        }
    }

    #[test]
    fn multi_arm_literal_argument_declarations_load_and_reject_overlaps() {
        let valid = "\
module contract;

extern fn my_region_free(region: ptr<mut, u8>, free_self: i32) -> unit
contract {
    requires resource_contract_v1;
    requires resource_literal_argument(free_self, 1);
    ensures normal resource_released(region, nullable);
    ensures normal resource_borrowed(free_self);
    ensures normal resource_return_none();
};

extern fn my_region_free(region: ptr<mut, u8>, free_self: i32) -> unit
contract {
    requires resource_contract_v1;
    requires resource_literal_argument(free_self, 0);
    ensures normal resource_borrowed(region);
    ensures normal resource_borrowed(free_self);
    ensures normal resource_return_none();
};
";
        let sources = BTreeMap::from([("arms.qv".to_owned(), valid.to_owned())]);
        let contracts = load_resource_contract_sources(&sources).expect("disjoint arms load");
        // Withheld from `functions` so unaware consumers fail closed.
        assert!(contracts.contract("my_region_free").is_none());
        let arms = contracts
            .literal_arms_for("my_region_free")
            .expect("multi-arm entry present");
        assert_eq!(arms.len(), 2);
        assert_eq!(arms[0].premises[0].literal, vec!["1"]);
        assert_eq!(arms[1].premises[0].literal, vec!["0"]);
        let rederived = declared_literal_argument_premise_arms(&contracts).expect("rederives");
        assert_eq!(rederived["my_region_free"].len(), 2);
        // Certificate recheck passes.
        check_source_assumptions(&contracts).expect("recheck passes");

        // Overlapping arms (same literal `1` twice) are rejected (withheld as conflict or error).
        let overlap = valid.replace(
            "requires resource_literal_argument(free_self, 0);",
            "requires resource_literal_argument(free_self, 1);",
        );
        let overlap_sources = BTreeMap::from([("arms.qv".to_owned(), overlap)]);
        assert!(literal_argument_premise_arms(&overlap_sources).is_err());

        // ABI mismatch between arms is rejected.
        let abi_mismatch = valid.replace(
            "extern fn my_region_free(region: ptr<mut, u8>, free_self: i32) -> unit\ncontract {\n    requires resource_contract_v1;\n    requires resource_literal_argument(free_self, 0);",
            "extern fn my_region_free(region: ptr<mut, u8>, free_self: u32) -> unit\ncontract {\n    requires resource_contract_v1;\n    requires resource_literal_argument(free_self, 0);",
        );
        let abi_sources = BTreeMap::from([("arms.qv".to_owned(), abi_mismatch)]);
        assert!(declared_abi_signatures(&abi_sources).is_err());
    }
}
