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

#[path = "support/contract_corpus.rs"]
mod contract_corpus;
#[path = "../../tests/support/contract_locks.rs"]
mod contract_locks;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use qcore_compiler::contract_loader::{
    FUNCTION_POINTER_ABI_TYPE, POINTER_ABI_TYPES, SCALAR_ABI_TYPES, VA_LIST_ABI_TYPE,
    check_source_assumptions, load_resource_contract_files, load_resource_contract_manifest,
    load_resource_contract_sources,
};
use qcore_compiler::{
    AnalysisStatus, C11TranslationUnit, DerivedExtent, ResourceApiKind, ResourceContracts,
    ResourceFunctionContract, ResourceKind, ResourceParameterMode as P, ResourceReturnMode as R,
    UnrestrictedLegacyResult, analyze_legacy_c_translation_unit, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../cycle19-resource-contracts.json")
}

fn production_contracts() -> &'static ResourceContracts {
    static CONTRACTS: OnceLock<ResourceContracts> = OnceLock::new();
    CONTRACTS.get_or_init(|| load_resource_contract_manifest(&manifest()).unwrap())
}

/// The aggregate counts the providers' inventory locks state (card
/// CONTRACT-COUNT-PINS-FROM-LOCKS).
fn lock_totals() -> contract_locks::LockTotals {
    contract_locks::lock_totals(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
}

fn load(source: &str) -> Result<ResourceContracts, String> {
    load_resource_contract_sources(&BTreeMap::from([("test.qcore".into(), source.into())]))
}

const ALLOC: &str = "module contract;
extern fn alloc() -> ptr<mut, u8> contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};";

#[test]
fn production_contracts_preserve_the_previous_resource_modes() {
    let contracts = production_contracts();
    // Card CONTRACT-COUNT-PINS-FROM-LOCKS: the count is derived from the
    // providers' inventory locks (`tests/support/contract_locks.rs`), so a
    // contract card edits only its provider crate and lock. The former
    // literal and its per-card history are in this file at base 25508ccaf.
    // One source assumption per manifest-selected module: the resource views.
    assert_eq!(
        contracts.source_assumptions().len(),
        lock_totals().resource_view_modules
    );
    check_source_assumptions(contracts).unwrap();
    let mut old = ResourceContracts::default();
    for name in [
        "malloc",
        "calloc",
        "mk_mem_alloc",
        "mk_mem_alloc_z",
        "rd_malloc",
        "rd_calloc",
        "rd_strdup",
        "rd_strndup",
        "flb_malloc",
        "flb_calloc",
        "flb_sds_create_len",
        "cio_chunk_open",
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([], R::Owned { nullable: true }),
        );
    }
    for name in [
        "free",
        "mk_mem_free",
        "rd_free",
        "flb_free",
        "flb_sds_destroy",
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([P::Released { nullable: true }], R::None),
        );
    }
    old.insert("cio_chunk_close", ResourceApiKind::Release);
    // Card HASH-CONTRACTS adds one declaration that was NOT in the old table.
    // It is listed explicitly rather than exempted, so the parity check below
    // still covers every previous name and this addition is visible as an
    // addition: a publication that borrows every parameter and returns no
    // custody, restricted to its declared literal-argument premise.
    old.insert_contract(
        "flb_hash_table_add",
        ResourceFunctionContract::new(
            [
                P::Borrowed,
                P::Borrowed,
                P::Borrowed,
                P::Borrowed,
                P::Borrowed,
            ],
            R::None,
        ),
    );
    // Card PROD-CONTRACTS adds five declarations that were NOT in the old
    // table, listed explicitly here for the same reason: the parity check below
    // still covers every previous name, and each addition is visible as an
    // addition rather than exempted from the comparison. All five borrow every
    // parameter and return no custody, which is the only v1 mode with the
    // caller-side effect each pinned body was read to have.
    for (name, parameters) in [
        ("flb_log_check", 1),
        ("flb_log_print", 4),
        ("flb_input_chunk_get_name", 1),
        ("flb_routes_mask_set_by_tag", 4),
        ("flb_routes_mask_get_size", 1),
        // Card NEIGHBOURS adds six more, listed explicitly for the same
        // reason and in the same shape: every parameter borrowed, no result
        // custody. `flb_time_now` takes no parameter at all, so its row is
        // the empty vector, and it is the first production declaration whose
        // C result is floating-point (`-> f64`).
        ("generate_chunk_name", 3),
        ("input_chunk_write_header", 4),
        ("flb_time_now", 0),
        ("cio_chunk_is_up", 1),
        ("cio_chunk_up_force", 1),
        ("cio_chunk_down", 1),
        // Card CONSTRUCTOR-RESIDUALS adds three more, listed explicitly for
        // the same reason and in the same shape. `__errno_location` takes no
        // parameter at all; `mk_list_add` is the first production declaration
        // whose callee **publishes** through an argument, and it is declared
        // `Borrowed` on exactly card HASH-CONTRACTS' measured ground — the
        // callee frees nothing and takes no custody, so it deletes no caller
        // obligation, and the publication itself stays unmodeled.
        ("__errno_location", 0),
        ("flb_errno_print", 3),
        // Card CONSTRUCTOR-RESIDUALS-ABI-TYPEDEF adds two, listed explicitly
        // for the same reason and in the same shape: every parameter borrowed,
        // no result custody. Both were UNWRITABLE before that card, because
        // card LOADER-ABI's declared-ABI reader would not commit to a union
        // typedef (`pthread_mutex_t *`) and withdrew them at every call site.
        ("pthread_mutex_lock", 1),
        ("pthread_mutex_unlock", 1),
        // Card W47-CONDVAR-JOIN-PUBLICATION: every parameter borrowed, no
        // result custody; the thread-synchronization obligation is a
        // call-site precondition, not a custody mode.
        ("pthread_cond_init", 2),
        ("pthread_cond_destroy", 1),
        ("pthread_cond_signal", 1),
        ("pthread_cond_wait", 2),
        ("pthread_cond_timedwait", 3),
        ("pthread_join", 2),
        // Card ABI-TYPEDEF-ADDRESS-OF-MEMBER adds the third declaration that
        // card wrote and then measured at payoff zero, now that the blocker it
        // named — the address-of-a-member actual refusing the statement before
        // any contract is consulted — is repaired. It is the corpus's first
        // declaration carrying an `fnptr` parameter (its `callback`); a
        // function designator is never a resource identity, so `Borrowed` is
        // both the only mode the loader admits there and the true one.
        ("msgpack_packer_init", 3),
        // Card W29-CORPUS-CONTRACTS adds two more, listed explicitly for the
        // same reason and in the same shape: every parameter borrowed, no
        // result custody. Both are pure size queries over the input chunk's
        // own state (`src/flb_input_chunk.c:756-759` and `:767-790`), and
        // their `ssize_t` result spells `isize` under the LP64 declared-ABI
        // projection.
        ("flb_input_chunk_get_size", 1),
        ("flb_input_chunk_get_real_size", 1),
        // Card W31-CORPUS-CONTRACTS-2 adds two more, listed explicitly for
        // the same reason and in the same shape: every parameter borrowed, no
        // result custody. Both are the size-sibling read-only queries card
        // W29-CORPUS-CONTRACTS named and declined
        // (`lib/chunkio/src/cio_chunk.c:315-334`,
        // `src/flb_input_chunk.c:2947-2955`); the first spells its `ssize_t`
        // result `isize` and the second its `size_t` result `usize` under the
        // LP64 declared-ABI projection.
        ("cio_chunk_get_content_size", 1),
        ("flb_input_chunk_total_size", 1),
        // Card W36-CORPUS-CONTRACTS-3 adds ONE to this all-borrowed loop:
        // Monkey's variadic diagnostic sink `mk_print`
        // (`lib/monkey/mk_core/mk_utils.c:200-264`), whose `int` level and
        // `const char *` format are both read-only and whose variadic tail is
        // consumed by `vprintf` into `stdout` — no tail argument freed, no
        // pointer to one retained past the call. The DECLARED arity is two;
        // the `...` is carried by `resource_variadic_data_tail()` and not by a
        // third parameter, exactly as `flb_log_print` above carries it at
        // arity four. The card's other five declarations release a parameter
        // and are therefore listed below the loop rather than inside it.
        ("mk_print", 2),
        // Card W37-CORPUS-CONTRACTS-4 adds TEN to this all-borrowed loop and
        // NONE below it — the exact inverse of W36 above (one in the loop,
        // five releases below), and the inversion is this card's finding
        // rather than a coincidence: W36 harvested the release-shaped
        // callees, and what the sole-blocker cover frontier still offered to
        // a NAME-KEYED declaration afterwards was custody-neutral. The
        // release-shaped candidates that remained
        // (`rd_kafka_topic_partition_destroy0`, `rd_kafka_destroy_app`,
        // `otlp_kvpair_list_destroy`, `destroy_context_list`) are all `static`
        // inside the very units that call them, where W4 and not declaration
        // is the lever; the readings are published in the card's report.
        //
        //   * `cfl_time_now` (`lib/cfl/src/cfl_time.c:31-60`) — ZERO
        //     parameters, `uint64_t` result. Its C header spells `()`,
        //     unprototyped, exactly as `flb_time_now`'s does, which is what
        //     settles the arity gate by precedent rather than by hope.
        //   * `cmt_metric_get_timestamp` / `cmt_metric_set_double`
        //     (`lib/cmetrics/src/cmt_metric.c:244-251`, `:71-81`) — the metric
        //     is read through / written through, never released. Writing
        //     through a borrowed pointer is `msgpack_packer_init`'s position.
        //   * `cmt_mpack_consume_uint_tag`
        //     (`lib/cmetrics/src/cmt_mpack_utils.c:88-113`) — its OUT
        //     parameter carries a SCALAR, not a resource identity, so it is
        //     borrowed and not a custody `Out`.
        //   * the four mpack writers (`lib/cmetrics/lib/mpack/src/mpack/
        //     mpack.c:2045`, `:1968`, `:1774`, `:1816`) — four vendored copies
        //     each, compared and found to AGREE character for character, which
        //     is what separates them from the `ADD-NAME-COLLISION` case.
        //   * `LZ4_resetStream` (`lib/librdkafka-2.15.0/src/lz4.c:1524-1528`)
        //     — zeroing is not releasing; the freeing neighbour is a different
        //     name, already decided through `rd_kafka_mem_free`.
        //   * `rd_kafka_topic_partition_list_sort`
        //     (`lib/librdkafka-2.15.0/src/rdkafka_partition.c:3664-3674`) —
        //     this card's highest yield at two functions; permuting an array
        //     the caller owns whole changes no custody, and `cmp` is an
        //     `fnptr`, `msgpack_packer_init`'s spelling.
        ("cfl_time_now", 0),
        ("cmt_metric_get_timestamp", 1),
        ("cmt_metric_set_double", 3),
        ("cmt_mpack_consume_uint_tag", 2),
        ("mpack_write_cstr", 2),
        ("mpack_write_str", 3),
        ("mpack_write_i64", 2),
        ("mpack_write_double", 2),
        ("LZ4_resetStream", 1),
        ("rd_kafka_topic_partition_list_sort", 3),
        // Card W43-LIBC-CONTRACTS adds 54 libc/POSIX declarations to this
        // all-borrowed loop, every one owned by `providers/quirin-provider-libc`
        // and each a trusted assumption read from the prototype the pinned
        // units declare: every parameter is read, written through or a scalar,
        // nothing is allocated, freed or retained, and every result is a
        // scalar or (`dlerror`, `gai_strerror`) a pointer to library-owned
        // storage the caller must not free. `prctl` additionally carries the
        // literal premise `option == 15` (`PR_SET_NAME`), which is not a mode
        // and so is not compared here. The card's one acquisition, `strdup`,
        // is listed below the loop.
        ("dlerror", 0),
        ("ceil", 1),
        ("floor", 1),
        ("fabs", 1),
        ("pow", 2),
        ("prctl", 1),
        ("setsockopt", 5),
        ("send", 4),
        ("recv", 4),
        ("listen", 2),
        ("sendfile", 4),
        ("htonl", 1),
        ("ntohl", 1),
        ("gai_strerror", 1),
        ("perror", 1),
        ("fflush", 1),
        ("remove", 1),
        ("atoi", 1),
        ("srand", 1),
        ("rand_r", 1),
        ("system", 1),
        ("strcmp", 2),
        ("strlen", 1),
        ("strerror_r", 3),
        ("fstat", 2),
        ("mkdir", 2),
        ("umask", 1),
        ("mtx_lock", 1),
        ("mtx_unlock", 1),
        ("cnd_wait", 2),
        ("pthread_rwlock_rdlock", 1),
        ("pthread_rwlock_wrlock", 1),
        ("pthread_rwlock_unlock", 1),
        ("pthread_self", 0),
        ("pthread_kill", 2),
        ("pthread_setcancelstate", 2),
        ("pthread_setcanceltype", 2),
        ("pthread_attr_setdetachstate", 2),
        ("sigemptyset", 1),
        ("sigfillset", 1),
        ("sigaddset", 2),
        ("time", 1),
        ("timegm", 1),
        ("sleep", 1),
        ("usleep", 1),
        ("sysconf", 1),
        ("getpagesize", 0),
        ("geteuid", 0),
        ("getegid", 0),
        ("setsid", 0),
        ("access", 2),
        ("unlink", 1),
        ("read", 3),
        ("write", 3),
        // Card W43-LIBC-RESTRICT-PROTOTYPES adds ten `__restrict` prototypes,
        // each the neutral element and each a trusted assumption: every
        // parameter is read or written through into caller storage, and every
        // result is a scalar or (`dlsym`) a symbol address the caller acquires
        // no obligation for.
        // (`regexec` and `regerror` are listed below since card
        // CG25-RESOURCE-KINDS kinds their `__preg`.)
        ("dlsym", 2),
        ("getsockopt", 5),
        ("getpeername", 3),
        ("stat", 2),
        ("cnd_timedwait", 3),
        ("pthread_sigmask", 3),
        ("strftime", 4),
        ("gettimeofday", 2),
        // Card W48-CALLEE-CLOSURE-R3: `stat`'s statement for `lstat`, and
        // `gettimeofday`'s for `clock_gettime` (a scalar clock id and a
        // written-through `struct timespec`), both the neutral element.
        ("lstat", 2),
        ("clock_gettime", 2),
        // Card CG21-CALL-EXITS-AND-BOUNDARIES: the three no-return exits in
        // `libc/stdlib.qv`. Their modes are the neutral element (a scalar
        // status, three read strings and a scalar line); the exit itself is
        // the separate `resource_no_return()` clause.
        ("abort", 0),
        ("exit", 1),
        ("__assert_fail", 4),
        // Card CONTRACT-NORETURN-AND-BORROWED-TAILS: librdkafka's
        // `rd_kafka_crash` (`librdkafka/memory.qv`), the same shape: four read
        // or scalar arguments and a borrowed, only-read `rk`.
        ("rd_kafka_crash", 5),
        // Card W43-LIBC-PRINTF-FAMILY: the formatted-output family. Every
        // declared parameter is borrowed (a written-through buffer or stream
        // the caller keeps, a size, a read format), the result is an `int`
        // count, and the `...` is `resource_variadic_data_tail()`, carried by
        // no parameter, exactly as `mk_print` above.
        ("printf", 1),
        ("fprintf", 2),
        ("snprintf", 3),
        ("sprintf", 2),
        // Card W44-LIBC-RESIDUALS: the two called `va_list` members (the
        // `va_list` is borrowed data) and `strerror` (a scalar in, a message
        // the caller must not free).
        ("vsnprintf", 4),
        ("vprintf", 2),
        ("strerror", 1),
        // Card W46-EXTERNAL-CALLEE-CONTRACTS: nine external callees, each the
        // neutral element read off its own body at both audited revisions.
        // `fcntl` carries the literal premise `cmd == 2` (`F_SETFD`) and a
        // variadic data tail, neither of which is a mode; the other eight are
        // pinned in their own library crates.
        ("fcntl", 2),
        ("mk_utils_libc_error", 3),
        ("rd_atomic32_get", 1),
        ("cfl_sds_len", 1),
        ("mpack_finish_map", 1),
        ("mpack_finish_array", 1),
        ("mpack_write_true", 1),
        ("mpack_write_false", 1),
        ("mpack_write_bin", 3),
        // W46-METRIC-TRACE-CONTRACT-GAPS: all selected metric and trace
        // helpers have neutral custody, including scalar field writes.
        ("cmt_metric_get_value", 1),
        ("cmt_metric_get_value_type", 1),
        ("cmt_metric_get_int64_value", 1),
        ("cmt_metric_get_uint64_value", 1),
        ("cmt_metric_set_int64", 3),
        ("cmt_metric_set_uint64", 3),
        ("cmt_metric_set_timestamp", 2),
        ("cmt_metric_set_start_timestamp", 2),
        ("cmt_metric_unset_start_timestamp", 1),
        ("cmt_metric_has_start_timestamp", 1),
        ("cmt_metric_get_start_timestamp", 1),
        ("cmt_math_d64_to_uint64", 1),
        ("cmt_math_uint64_to_d64", 1),
        ("ctr_id_cmp", 2),
        ("ctr_id_get_len", 1),
        ("ctr_span_set_flags", 2),
        ("ctr_span_set_dropped_events_count", 2),
        ("ctr_span_set_dropped_links_count", 2),
        // Card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS: seven neutral-element
        // declarations read off their bodies at both audited revisions
        // (`cmetrics/metric_values.qv`, `librdkafka/memory.qv`).
        ("cmt_atomic_load", 1),
        ("cmt_atomic_store", 2),
        ("cmt_atomic_compare_exchange", 3),
        ("cnd_timedwait_ms", 3),
        ("rd_hdr_histogram_record", 2),
        ("rd_atomic64_add", 2),
        ("rd_atomic64_get", 1),
        // Card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 4: three more
        // neutral-element declarations (`librdkafka/lz4_stream.qv`).
        ("rd_jitter", 2),
        ("XXH32_finalize", 5),
        ("XXH64_finalize", 5),
        // Card W45-CALLEE-CASCADE-RESIDUAL: nineteen neutral-element
        // declarations read off their bodies at both audited revisions
        // (`librdkafka/lz4_stream.qv`, `librdkafka/kafka_mem.qv`,
        // `ctraces/context_lifetime.qv`, `cfl/sds_lifetime.qv`,
        // `chunkio/chunk_residency.qv`); its two owned-result declarations
        // are listed after this loop.
        ("LZ4_compress_HC", 5),
        ("LZ4_decompress_unsafe_generic", 6),
        ("LZ4_compress_default", 4),
        ("load_descriptor_values", 1),
        ("rd_kafka_aborted_txns_next_offset", 4),
        ("rd_kafka_anyconf_desensitize", 2),
        ("rd_kafka_dump0", 3),
        ("ctr_mpack_consume_uint_tag", 2),
        ("ctr_mpack_consume_int_tag", 2),
        ("ctr_attributes_set_string", 3),
        ("ctr_attributes_set_bool", 3),
        ("ctr_attributes_set_int64", 3),
        ("ctr_attributes_set_double", 3),
        ("cfl_kvlist_count", 1),
        ("cfl_kvlist_insert_string", 3),
        ("cfl_kvlist_insert_bool", 3),
        ("cfl_kvlist_insert_int64", 3),
        ("cfl_kvlist_insert_double", 3),
        ("_cio_file_up", 2),
        ("ctr_span_set_dropped_attributes_count", 2),
        // W46-METRIC-AGGREGATE-CONTRACTS: scalar reads of histogram and
        // summary values. The indexed getters borrow their index too.
        ("cmt_metric_hist_get_value", 2),
        ("cmt_metric_hist_get_count_value", 1),
        ("cmt_metric_hist_get_sum_value", 1),
        ("cmt_summary_quantile_get_value", 2),
        ("cmt_summary_get_sum_value", 1),
        ("cmt_summary_get_count_value", 1),
        // W46-LIBC-EVENT-CONTRACT-GAPS: eleven neutral catalog and pinned
        // observation contracts, including the zero-argument Libevent queries.
        ("memcmp", 3),
        ("strncmp", 3),
        ("strnlen", 2),
        ("strcasecmp", 2),
        ("_mk_string_search", 4),
        ("mk_string_char_search", 3),
        ("mk_string_char_search_r", 3),
        ("MK_EVENT_NEW", 1),
        ("event_base_get_features", 1),
        ("event_get_struct_event_size", 0),
        ("event_get_version_number", 0),
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new(vec![P::Borrowed; parameters], R::None),
        );
    }
    // Card ADDRESS-OF-MEMBER-DESTROY-UNDECLARED adds the first production
    // declaration of this family that is NOT all-borrowed, so it is listed
    // here rather than in the loop above: `flb_input_chunk_destroy` RELEASES
    // its first parameter. The pinned body (`src/flb_input_chunk.c:2704-2807`)
    // has exactly one exit and reaches `flb_free(ic)` unconditionally on it,
    // and its first statement dereferences `ic`, so `nonnull` — not the
    // `nullable` that `flb_free`'s own declaration carries, since `free(NULL)`
    // is defined and this is not that. `del` is an `int` by value, the only
    // mode the loader admits on a scalar and also the true one.
    // Card LIST-ENTRY-RELEASE-IDENTITY: the body unlinks `ic` before freeing
    // it, so the declaration is an element destroyer (gateway rules 34, 43).
    let mut chunk_destroy =
        ResourceFunctionContract::new([P::Released { nullable: false }, P::Borrowed], R::None);
    chunk_destroy
        .container_effects
        .insert(0, qcore_schemas::contract::ContainerEffect::Unpublished);
    // Card LERI-HELD-AND-LINK-MEMBER-PREMISES: its link member.
    chunk_destroy.link_members.insert(0, "_head".to_owned());
    old.insert_contract("flb_input_chunk_destroy", chunk_destroy);
    // Card AOM-DESTROY-SIBLINGS adds the second non-all-borrowed production
    // declaration, and it is listed beside its neighbour deliberately, because
    // the two DISAGREE on the conjunct that decides every call site. This body
    // (`src/flb_input_chunk.c:2483-2504`) guards its own null argument —
    // `if (!routes) { return; }` at `:2490` — so the release is `nullable`,
    // the position `flb_free` holds and for the same reason. Copying the
    // neighbour's `nonnull` would assert a precondition this body does not
    // have. `route_count` is an `int` by value, and the result is `void`.
    old.insert_contract(
        "flb_input_chunk_destroy_direct_routes",
        ResourceFunctionContract::new([P::Released { nullable: true }, P::Borrowed], R::None),
    );
    old.insert_contract(
        "rd_realloc",
        ResourceFunctionContract::new(
            [P::Owned { nullable: true }, P::Borrowed],
            R::Reallocated {
                parameter: 0,
                nullable: true,
            },
        ),
    );
    // Card W36-CORPUS-CONTRACTS-3 adds five releasing declarations, listed
    // here rather than in the all-borrowed loop and listed one by one so each
    // nullability marker is visible as its own decision. The markers are NOT
    // uniform, and that is the point: each was read off its own pinned body.
    //
    //   * `cfl_sds_destroy` (`lib/cfl/src/cfl_sds.c:249-275`) — `nullable`,
    //     because the body's FIRST statement is `if (!s) { return; }`. It is
    //     the highest function-cover callee in the baseline.
    //   * `cJSON_Delete` (`lib/librdkafka-2.15.0/src/cJSON.c:253-276`) —
    //     `nullable`, because `while (item != NULL)` is evaluated before any
    //     dereference. The null path is REACHED at all three call sites, which
    //     pass a `cJSON_DetachItem…` result that is NULL when not found.
    //   * `cmt_destroy` (`lib/cmetrics/src/cmetrics.c:92-146`) and
    //     `ctr_destroy` (`lib/ctraces/src/ctraces.c:58-71`) — `nonnull`, the
    //     opposite reading on the opposite evidence: neither body has a
    //     leading null guard, and each dereferences its parameter in its first
    //     executable statement. This is `flb_input_chunk_destroy`'s position
    //     above, for `flb_input_chunk_destroy`'s reason.
    //   * `rd_kafka_mem_free` (`lib/librdkafka-2.15.0/src/rdkafka.c:7131-7133`)
    //     is the only two-parameter one: `rk` is read NOWHERE in the body, so
    //     it is `Borrowed` and is deliberately not asserted non-null (LZ4's
    //     `FREEMEM` passes a null handle); `ptr` is forwarded to `rd_free`,
    //     whose own declaration already carries `nullable`, so the marker is
    //     inherited from the delegate rather than guessed.
    old.insert_contract(
        "cfl_sds_destroy",
        ResourceFunctionContract::new([P::Released { nullable: true }], R::None),
    );
    old.insert_contract(
        "cJSON_Delete",
        ResourceFunctionContract::new([P::Released { nullable: true }], R::None),
    );
    old.insert_contract(
        "cmt_destroy",
        ResourceFunctionContract::new([P::Released { nullable: false }], R::None),
    );
    old.insert_contract(
        "ctr_destroy",
        ResourceFunctionContract::new([P::Released { nullable: false }], R::None),
    );
    old.insert_contract(
        "rd_kafka_mem_free",
        ResourceFunctionContract::new([P::Borrowed, P::Released { nullable: true }], R::None),
    );
    // Card W43-LIBC-CONTRACTS: `strdup` reads its argument and returns a
    // fresh `malloc` allocation or NULL -- `malloc`'s own result mode, from the
    // allocator `free` releases.
    old.insert_contract(
        "strdup",
        ResourceFunctionContract::new([P::Borrowed], R::Owned { nullable: true }),
    );
    // Card W43-LIBC-RESULT-ALIAS: thirteen libc declarations whose result is
    // DERIVED from one borrowed argument and owns nothing. The old table had no
    // such mode, so each is listed with the mode the card reads off the
    // prototype: `const_dropped` exactly where a `const` base yields a mutable
    // result.
    for (name, parameters, base, extent, nullable, const_dropped) in [
        ("strcpy", 2, 0, DerivedExtent::Exact, false, false),
        ("strncpy", 3, 0, DerivedExtent::Exact, false, false),
        ("memcpy", 3, 0, DerivedExtent::Exact, false, false),
        ("memmove", 3, 0, DerivedExtent::Exact, false, false),
        ("memset", 3, 0, DerivedExtent::Exact, false, false),
        ("gmtime_r", 2, 1, DerivedExtent::Exact, true, false),
        ("localtime_r", 2, 1, DerivedExtent::Exact, true, false),
        ("strchr", 2, 0, DerivedExtent::Interior, true, true),
        ("strrchr", 2, 0, DerivedExtent::Interior, true, true),
        ("strstr", 2, 0, DerivedExtent::Interior, true, true),
        ("strcasestr", 2, 0, DerivedExtent::Interior, true, true),
        ("memchr", 3, 0, DerivedExtent::Interior, true, true),
        ("memrchr", 3, 0, DerivedExtent::Interior, true, true),
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new(
                vec![P::Borrowed; parameters],
                R::Derived {
                    parameter: base,
                    extent,
                    nullable,
                    const_dropped,
                },
            ),
        );
    }
    // Card W47-CALLEE-CLOSURE-R2: two external callees read off their bodies
    // at both audited revisions. `cfl_arena_calloc`'s result is interior to
    // its borrowed arena (a zeroed allocation inside a chunk the arena owns and
    // `cfl_arena_destroy` frees), never `const`-dropped; `rd_file_read`'s is a
    // fresh `rd_malloc` buffer or NULL, which `rd_free` releases.
    old.insert_contract(
        "cfl_arena_calloc",
        ResourceFunctionContract::new(
            vec![P::Borrowed; 3],
            R::Derived {
                parameter: 0,
                extent: DerivedExtent::Interior,
                nullable: true,
                const_dropped: false,
            },
        ),
    );
    old.insert_contract(
        "rd_file_read",
        ResourceFunctionContract::new(vec![P::Borrowed; 3], R::Owned { nullable: true }),
    );
    // Card CONTRACT-INHERIT-ADOPTION: `strndup` is `strdup` with a borrowed
    // size (the trailing borrow is canonicalised away below).
    old.insert_contract(
        "strndup",
        ResourceFunctionContract::new([P::Borrowed], R::Owned { nullable: true }),
    );
    // And `flb_strdup` / `flb_strndup`, which inherit exactly those two.
    for name in ["flb_strdup", "flb_strndup"] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([P::Borrowed], R::Owned { nullable: true }),
        );
    }
    // Card W43-DESCRIPTOR-RESOURCE-TRACKING: eight kinded libc declarations. The
    // old table had no kind, so each is listed with the kind the card reads off
    // the prototype; the two `descriptor` results are `sentinel` (may be `-1`),
    // the `descriptor` release is `valid`, and `fileno` is the neutral element.
    for (name, parameters, kind) in [
        ("open", 2, ResourceKind::Descriptor),
        ("socket", 3, ResourceKind::Descriptor),
        ("fopen", 2, ResourceKind::Stream),
        ("opendir", 1, ResourceKind::Directory),
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new(
                vec![P::Borrowed; parameters],
                R::Owned { nullable: true },
            )
            .with_result_kind(kind),
        );
    }
    for (name, kind) in [
        ("close", ResourceKind::Descriptor),
        ("fclose", ResourceKind::Stream),
        ("closedir", ResourceKind::Directory),
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([P::Released { nullable: false }], R::None)
                .with_parameter_kind(0, kind),
        );
    }
    old.insert_contract(
        "fileno",
        ResourceFunctionContract::new([P::Borrowed], R::None),
    );
    // Card CG25-RESOURCE-KINDS: `dlopen`/`dlclose` with the `dynamic_library`
    // kind, `regcomp`/`regfree` with the in-place `regex` kind (an initialiser
    // whose status is its result, and a finaliser), and `regexec`/`regerror`,
    // still neutral, with their `__preg` kinded as a use of the object.
    old.insert_contract(
        "dlopen",
        ResourceFunctionContract::new(vec![P::Borrowed; 2], R::Owned { nullable: true })
            .with_result_kind(ResourceKind::DynamicLibrary),
    );
    old.insert_contract(
        "dlclose",
        ResourceFunctionContract::new([P::Released { nullable: false }], R::None)
            .with_parameter_kind(0, ResourceKind::DynamicLibrary),
    );
    old.insert_contract(
        "regcomp",
        ResourceFunctionContract::new(
            [P::Out { nullable: true }, P::Borrowed, P::Borrowed],
            R::None,
        )
        .with_parameter_kind(0, ResourceKind::Regex),
    );
    old.insert_contract(
        "regfree",
        ResourceFunctionContract::new([P::Released { nullable: false }], R::None)
            .with_parameter_kind(0, ResourceKind::Regex),
    );
    for (name, arity) in [("regexec", 5), ("regerror", 4)] {
        let position = usize::from(name == "regerror");
        let mut contract = ResourceFunctionContract::new(vec![P::Borrowed; arity], R::None)
            .with_parameter_kind(position, ResourceKind::Regex);
        // Card CG25-IN-PLACE-REGEX-REGERROR-FAILURE-EDGE (rule 74n):
        // `regerror`'s `__preg` is also a use defined on a failed object
        // (`resource_kind_failure_use`); `regexec`'s is not.
        if name == "regerror" {
            contract.failure_uses.insert(position);
        }
        old.insert_contract(name, contract);
    }
    // Card W45-FB-BACKLOG-CUSTODY: the twelve checked specifications of
    // `fluent_bit/storage_backlog.qv`; ten borrow every argument and return
    // no custody (the canonical form below drops their trailing `Borrowed`s).
    old.insert_contract(
        "sb_allocate_chunk",
        ResourceFunctionContract::new([], R::Owned { nullable: true }),
    );
    old.insert_contract(
        "sb_destroy_chunk",
        ResourceFunctionContract::new([P::Released { nullable: false }], R::None),
    );
    for name in [
        "sb_destroy_backlog",
        "sb_allocate_backlogs",
        "sb_destroy_backlogs",
        "sb_remove_chunk_from_segregated_backlog",
        "sb_remove_chunk_from_segregated_backlogs",
        "sb_append_chunk_to_segregated_backlog",
        "sb_append_chunk_to_segregated_backlogs",
        "sb_segregate_chunks",
        "sb_release_output_queue_space",
        "cb_queue_chunks",
    ] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    // Card W45-FB-RETRY-LIFETIME: `mk_list_add` keeps its borrowed modes and
    // gains the publication its body performs (contract specification
    // C04.8); `mk_list_del` is its new converse. The Fluent Bit counter
    // operations, the two neutral callees and the two checked obligation
    // declarations are additions, listed explicitly so the parity check
    // below still covers every previous name.
    {
        use qcore_schemas::contract::{
            ContainerEffect, UserEffect, UserExitClause, UserExitGuard, UserOperation,
        };
        let mut list_add = ResourceFunctionContract::new([P::Borrowed, P::Borrowed], R::None);
        list_add.container_effects.insert(
            0,
            ContainerEffect::Published {
                container_parameter: 1,
            },
        );
        old.insert_contract("mk_list_add", list_add);
        let mut list_del = ResourceFunctionContract::new([P::Borrowed], R::None);
        list_del
            .container_effects
            .insert(0, ContainerEffect::Unpublished);
        old.insert_contract("mk_list_del", list_del);
        // Card W48-SCHED-CLEANUP-PRODUCTION (gateway rule 34): the element
        // destroyer `mk_http_thread_destroy` unlinks its object and releases
        // it, an addition listed explicitly.
        let mut thread_destroy =
            ResourceFunctionContract::new([P::Released { nullable: false }], R::None);
        thread_destroy
            .container_effects
            .insert(0, ContainerEffect::Unpublished);
        // Card LERI-HELD-AND-LINK-MEMBER-PREMISES (gateway rule 46): the
        // unlink names its link member.
        thread_destroy.link_members.insert(0, "_head".to_owned());
        old.insert_contract("mk_http_thread_destroy", thread_destroy);
        let operation = |effect| UserOperation {
            effect,
            counter: "users".to_owned(),
        };
        let mut inc = ResourceFunctionContract::new([P::Borrowed], R::None);
        inc.counted_users
            .effects
            .insert(0, operation(UserEffect::Added));
        old.insert_contract("flb_task_users_inc", inc);
        let mut dec = ResourceFunctionContract::new([P::Borrowed, P::Borrowed], R::None);
        dec.counted_users
            .effects
            .insert(0, operation(UserEffect::Dropped));
        old.insert_contract("flb_task_users_dec", dec);
        let mut retry = ResourceFunctionContract::new([P::Released { nullable: false }], R::None);
        retry.counted_users.neutral = true;
        // Card LIST-ENTRY-RELEASE-IDENTITY: an element destroyer.
        retry
            .container_effects
            .insert(0, ContainerEffect::Unpublished);
        // Card LERI-HELD-AND-LINK-MEMBER-PREMISES: its link member.
        retry.link_members.insert(0, "_head".to_owned());
        old.insert_contract("flb_task_retry_destroy", retry);
        let mut pool =
            ResourceFunctionContract::new([P::Borrowed, P::Borrowed, P::Borrowed], R::None);
        pool.counted_users.neutral = true;
        old.insert_contract("flb_output_thread_pool_flush", pool);
        let dispatch_guard = |value: i64| {
            Some(UserExitGuard {
                member: "dispatch_state".to_owned(),
                value,
            })
        };
        let exit =
            |parameter: usize, returned: i64, delta: i8, unchecked_drop: bool, state: i64| {
                UserExitClause {
                    parameter,
                    returned,
                    delta,
                    unchecked_drop,
                    guard: dispatch_guard(state),
                }
            };
        // Commit 83e0c6719: `output_singleplex.qv` now conditions both
        // declarations' exit clauses on entry `dispatch_state` (0 vs 1), and
        // `flb_output_task_flush` drops the queued user with `dropped_unchecked`
        // on `-1` and `4` (`FLB_OUTPUT_DEFERRED`) when `dispatch_state == 1`.
        let mut enqueue = ResourceFunctionContract::new(
            [
                P::Borrowed,
                P::Consumed { nullable: true },
                P::Borrowed,
                P::Borrowed,
                P::Borrowed,
            ],
            R::None,
        );
        enqueue.counted_users.exits = vec![
            exit(2, -1, 0, false, 0),
            exit(2, 0, 1, false, 0),
            exit(2, -1, 0, false, 1),
            exit(2, 0, 0, false, 1),
        ];
        old.insert_contract("flb_output_task_singleplex_enqueue", enqueue);
        let mut flush =
            ResourceFunctionContract::new([P::Borrowed, P::Borrowed, P::Borrowed], R::None);
        flush.counted_users.exits = vec![
            exit(0, -1, 0, false, 0),
            exit(0, 0, 1, false, 0),
            exit(0, 4, 0, false, 0),
            exit(0, -1, -1, true, 1),
            exit(0, 0, 0, false, 1),
            exit(0, 4, -1, true, 1),
        ];
        old.insert_contract("flb_output_task_flush", flush);
    }
    // W46-FLUENT-EVENT-CONTRACT-GAPS and W46-FLUENT-ROUTING-QUERY-CONTRACTS:
    // scalar/state helpers borrow every argument and preserve task-user
    // counts. This explicit previous-mode table grows with the manifest.
    for (name, arity) in [
        ("flb_input_chunk_is_up", 1),
        ("input_chunk_has_magic_bytes", 2),
        ("flb_input_chunk_is_mem_overlimit", 1),
        ("flb_input_chunk_is_storage_overlimit", 1),
        ("flb_routes_mask_get_slots", 1),
        ("flb_routes_mask_is_empty", 2),
        ("flb_output_flush_id_get", 1),
        ("flb_task_get_route_status", 2),
        ("flb_task_set_route_status", 3),
        ("flb_task_retry_count", 2),
        ("flb_task_running_count", 1),
        // W47-LOOP-OWNER-CONTRACTS: the four collector operations borrow both
        // arguments; their loop-owner obligation is not a custody mode.
        ("flb_input_collector_running", 2),
        ("flb_input_collector_pause", 2),
        ("flb_input_collector_resume", 2),
        ("flb_input_collector_delete", 2),
    ] {
        let mut contract = ResourceFunctionContract::new(vec![P::Borrowed; arity], R::None);
        contract.counted_users.neutral = true;
        old.insert_contract(name, contract);
    }
    // CONTRACT-PIN-TIP-MODE: `mk_vhost_set` borrows both named arguments
    // (its borrowed variadic tail is no parameter mode).
    old.insert_contract(
        "mk_vhost_set",
        ResourceFunctionContract::new([P::Borrowed, P::Borrowed], R::None),
    );
    // MONKEY-VHOST-PROPERTY-CUSTODY: `mk_string_dup` borrows its string and
    // returns an owned, nullable copy (`strdup`'s custody statement).
    old.insert_contract(
        "mk_string_dup",
        ResourceFunctionContract::new([P::Borrowed], R::Owned { nullable: true }),
    );
    // W45-CALLEE-CASCADE-RESIDUAL: `cJSON_New_Item` borrows its hook table and
    // `rd_kafka_metadata_copy_internal` its source and scalars; each returns
    // a fresh owned, nullable allocation.
    old.insert_contract(
        "cJSON_New_Item",
        ResourceFunctionContract::new([P::Borrowed], R::Owned { nullable: true }),
    );
    old.insert_contract(
        "rd_kafka_metadata_copy_internal",
        ResourceFunctionContract::new(
            [P::Borrowed, P::Borrowed, P::Borrowed],
            R::Owned { nullable: true },
        ),
    );
    // W43-ABI-ENUM-AND-CONST-PP: declarations over enumeration and
    // pointer-to-pointer-to-const prototypes (rules 12u, 12v). Every parameter
    // is borrowed; five return a fresh owned, nullable allocation and
    // `rd_flags2str` returns its `dst` (an exact, never-null alias). The two
    // retaining ones are withheld into their own table above.
    for name in [
        "LZ4_decompress_generic",
        "rd_kafka_err_action",
        "rd_kafka_oauthbearer_set_token_failure",
        "rd_kafka_toppars_pause_resume",
        "rd_kafka_admin_add_config0",
        "getrlimit",
        "setrlimit",
    ] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    for name in [
        "rd_kafka_error_new_v",
        "rd_kafka_error_new",
        "rd_kafka_AclBinding_new0",
        "rd_kafka_ConsumerGroupDescription_new",
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([], R::Owned { nullable: true }),
        );
    }
    // Commit 39da0e02b: the element count is stored through `cntp` on every
    // return (`resource_written`); the mode is otherwise the previous one.
    let mut anyconf_dump = ResourceFunctionContract::new([], R::Owned { nullable: true });
    anyconf_dump.written.insert(2);
    old.insert_contract("rd_kafka_anyconf_dump", anyconf_dump);
    old.insert_contract(
        "rd_flags2str",
        ResourceFunctionContract::new(
            vec![P::Borrowed; 4],
            R::Derived {
                parameter: 0,
                extent: DerivedExtent::Exact,
                nullable: false,
                const_dropped: false,
            },
        ),
    );
    // Card SLOT-MOVE-AND-INTERIOR-BORROW: the borrowed results (class 8)
    // had no previous reading; each is the borrowed base and the result.
    for (name, parameter, nullable, const_dropped) in [
        ("rd_kafka_admin_result_ret_topics", 0, true, true),
        ("rd_kafka_admin_result_ret_resources", 0, true, true),
        ("rd_kafka_admin_result_ret_groups", 0, true, true),
        ("rd_kafka_topic_partition_get_private", 0, false, false),
        ("get_object_item", 0, true, true),
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new(
                [],
                R::Derived {
                    parameter,
                    extent: DerivedExtent::Borrowed,
                    nullable,
                    const_dropped,
                },
            ),
        );
    }
    // Card REFCOUNT-RESOURCE-KIND: the queue handle constructor and six
    // destructors had no previous reading; each is its plain v1 mode (the
    // keeps and drops are withheld, below).
    old.insert_contract(
        "rd_kafka_queue_new0",
        ResourceFunctionContract::new([], R::Owned { nullable: false }),
    );
    for name in [
        "rd_kafka_topic_partition_list_destroy",
        "rd_kafka_topic_partition_destroy0",
        "rd_kafka_AlterConsumerGroupOffsets_destroy",
        "rd_kafka_DeleteConsumerGroupOffsets_destroy",
        "rd_kafka_ListConsumerGroupOffsets_destroy",
        "rd_kafka_topic_partition_result_destroy",
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([P::Released { nullable: false }], R::None),
        );
    }
    // Card REFCOUNT-REFERENCE-RETURNING-DECLARATIONS: the returned references
    // with no other clause had no previous reading; each is an owned result
    // of the reference kind (`rd_kafka_q_new0` retains, and is withheld).
    for (name, nullable) in [
        ("rd_kafka_toppar_get0", true),
        ("rd_kafka_toppar_desired_get", true),
        ("rd_kafka_toppar_new0", false),
        ("rd_kafka_toppar_desired_add", false),
        ("rd_kafka_toppar_get2", true),
        ("rd_kafka_toppar_get_avail", true),
        ("ut_create_mock_toppar", true),
        ("ut_create_mock_queue", false),
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([], R::Owned { nullable })
                .with_result_kind(ResourceKind::Reference),
        );
    }
    // Card REFCOUNT-FAMILY-BLOCKING-CALLEES: four plain declarations between a
    // reference's acquisition and its drop had no previous reading; each
    // borrows every parameter and returns no custody.
    for name in [
        "rd_kafka_q_wait_result",
        "rd_kafka_q_purge0",
        "rd_kafka_toppar_needs_query",
        "rd_kafka_toppar_fetch_backoff",
    ] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    // Card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 2: two plain neutral
    // declarations, `chunkio/chunk_residency.qv` and `ctraces/context_lifetime.qv`;
    // each borrows every parameter and returns no custody.
    for name in ["cio_errno_print", "ctr_errno_print"] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    // Card W45-CALLEE-CASCADE-RESIDUAL round 3: thirteen declarations in the
    // function map had no previous reading (`unit_test_telemetry`, a callback
    // declaration, is withheld with the retaining ones): five Admin-API
    // destructors and `mk_fifo_queue_destroy` release their object, six are
    // neutral, and `rd_kafka_mem_calloc` returns `rd_calloc`'s owned result.
    for (name, nullable) in [
        ("rd_kafka_AclBinding_destroy", false),
        ("rd_kafka_ConfigResource_destroy", false),
        ("rd_kafka_NewPartitions_destroy", false),
        ("rd_kafka_NewTopic_destroy", false),
        ("rd_kafka_UserScramCredentialAlteration_destroy", true),
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([P::Released { nullable }], R::None),
        );
    }
    old.insert_contract(
        "mk_fifo_queue_destroy",
        ResourceFunctionContract::new([P::Borrowed, P::Released { nullable: false }], R::None),
    );
    for name in [
        "rd_bytes_hash",
        "cfl_list_size",
        "flb_hash_table_del",
        "cio_file_native_get_size",
        "cio_stream_size_chunks_up",
        "cmt_atomic_initialize",
    ] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    old.insert_contract(
        "rd_kafka_mem_calloc",
        ResourceFunctionContract::new([], R::Owned { nullable: true }),
    );
    // Card OP-CALLBACK-CANDIDATE-CONTRACTS: nineteen op-callback candidates
    // had no previous reading. The seventeen `rko_op_cb` candidates borrow
    // every formal and return no custody; the two `rko_serve` candidates take
    // the op they are handed (`rko`, the third formal) on every return.
    for name in [
        "rd_kafka_broker_monitor_op_cb",
        "rd_kafka_cgrp_assignor_handle_Metadata_op",
        "rd_kafka_cgrp_consumer_handle_Metadata_op",
        "rd_kafka_cgrp_handle_Metadata_op",
        "rd_kafka_offset_reset_op_cb",
        "rd_kafka_offset_validate_op_cb",
        "rd_kafka_share_ack_commit_cb_register_op",
        "rd_kafka_share_fetch_reply_op_cb",
        "rd_kafka_txn_op_init_transactions",
        "rd_kafka_txn_op_ack_init_transactions",
        "rd_kafka_txn_op_begin_transaction",
        "rd_kafka_txn_op_begin_commit",
        "rd_kafka_txn_op_commit_transaction",
        "rd_kafka_txn_op_commit_transaction_ack",
        "rd_kafka_txn_op_begin_abort",
        "rd_kafka_txn_op_abort_transaction",
        "rd_kafka_txn_op_abort_transaction_ack",
    ] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    for name in ["rd_kafka_cgrp_op_serve", "rd_kafka_mock_cluster_op_serve"] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new(
                [P::Borrowed, P::Borrowed, P::Consumed { nullable: false }],
                R::None,
            ),
        );
    }
    // Card OP-APP-RK-CALLBACKS-VIA-POLL-CB: the run-closed candidates of the
    // application's rk_conf callbacks, every parameter borrowed.
    for name in [
        "rd_kafka_log_print",
        "rd_kafka_oauthbearer_unsecured_token",
        "rd_kafka_oidc_token_jwt_bearer_refresh_cb",
        "rd_kafka_oidc_token_client_credentials_refresh_cb",
        "rd_kafka_oidc_token_metadata_azure_imds_refresh_cb",
        "rd_kafka_oidc_token_metadata_aws_iam_refresh_cb",
        "cb_kafka_msg",
        "cb_kafka_logger",
        "oauthbearer_token_refresh_cb",
    ] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: Monkey's channel
    // destroy (no removal: its condition is unstated) and wait, every
    // parameter borrowed.
    for name in ["mk_event_channel_destroy", "mk_event_wait"] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    // Card QR-PRINT-ROUTE-MATCHES-DECLARATION: cJSON's static `print` returns
    // a fresh `hooks->allocate` buffer or NULL.
    old.insert_contract(
        "print",
        ResourceFunctionContract::new([], R::Owned { nullable: true }),
    );
    // Card FB-TEARDOWN-DESTROY-DECLARATIONS: the four teardown declarations
    // with no member-path state (the ten with states are retaining).
    for name in [
        "flb_sched_timer_destroy",
        "flb_task_queue_destroy",
        "flb_input_collector_destroy",
    ] {
        let mut destroy = ResourceFunctionContract::new([P::Released { nullable: false }], R::None);
        // Card LIST-ENTRY-RELEASE-IDENTITY: `flb_sched_timer_destroy`'s body
        // unlinks the timer before freeing it (an element destroyer).
        if name == "flb_sched_timer_destroy" {
            destroy
                .container_effects
                .insert(0, qcore_schemas::contract::ContainerEffect::Unpublished);
            // Card LERI-HELD-AND-LINK-MEMBER-PREMISES: its link member.
            destroy.link_members.insert(0, "_head".to_owned());
        }
        old.insert_contract(name, destroy);
    }
    old.insert_contract(
        "flb_input_chunk_release_route",
        ResourceFunctionContract::new([], R::None),
    );
    // Card RETENTION-UNMATCHED-REMOVAL-POISONS: Monkey's loop create (a fresh
    // loop or NULL) and destroy (consumes a non-null loop), plain
    // declarations.
    old.insert_contract(
        "mk_event_loop_create",
        ResourceFunctionContract::new([], R::Owned { nullable: true }),
    );
    old.insert_contract(
        "mk_event_loop_destroy",
        ResourceFunctionContract::new([P::Released { nullable: false }], R::None),
    );
    // Card W48-RK-LOG-CALLER-FRAME: librdkafka's logger pair, every parameter
    // borrowed, plain declarations.
    for name in ["rd_kafka_log_buf", "rd_kafka_log0"] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    // W48-BU-EXTERNAL-CALLEE-CONTRACTS deliberately extends this expected
    // table: borrowed writev arguments and the scalar current-thread identifier.
    old.insert_contract(
        "writev",
        ResourceFunctionContract::new([P::Borrowed, P::Borrowed, P::Borrowed], R::None),
    );
    old.insert_contract("thrd_current", ResourceFunctionContract::new([], R::None));
    // Card LIBC-GAP-DECLARATIONS: eighteen libc calls that borrow every
    // argument and return no custody, `pthread_getspecific`'s result that owns
    // nothing, and `strcat`, `strcpy`'s exact alias of `dest`. Its retaining
    // declarations (`pthread_setspecific`, `getpwnam_r`, `getgrnam_r`) are
    // withheld below and have no plain mode.
    for name in [
        "abs",
        "chmod",
        "chown",
        "fread",
        "ftruncate",
        "getrandom",
        "lseek",
        "msync",
        "poll",
        "posix_fallocate",
        "pthread_cancel",
        "readlink",
        "sendmsg",
        "shutdown",
        "sigdelset",
        "sqrt",
        "tolower",
        "toupper",
    ] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    // Card CG25-THREAD-KEY-AUTOMATIC-REVISIT (rule 11v (7)) deliberately
    // kinds `pthread_getspecific`'s key: a by-value `thread_key` use.
    old.insert_contract(
        "pthread_getspecific",
        ResourceFunctionContract::new([P::Borrowed], R::None)
            .with_parameter_kind(0, ResourceKind::ThreadKey),
    );
    old.insert_contract(
        "strcat",
        ResourceFunctionContract::new(
            vec![P::Borrowed; 2],
            R::Derived {
                parameter: 0,
                extent: DerivedExtent::Exact,
                nullable: false,
                const_dropped: false,
            },
        ),
    );
    // Checked same-item detach deliberately extends the production mode table:
    // the result restores item (formal 1) from parent (formal 0), never fresh.
    old.insert_contract(
        "cJSON_DetachItemViaPointer",
        ResourceFunctionContract::new(
            [
                P::Owned { nullable: false },
                P::Removed {
                    owner_parameter: 0,
                    nullable: true,
                },
            ],
            R::Removed {
                parameter: 1,
                nullable: true,
            },
        ),
    );
    // Card W48-RK-LOG-CALLER-FRAME (rule 32): the logger's caller-frame
    // declarations, every formal borrowed, no result.
    for name in ["rd_kafka_log0", "rd_kafka_log_buf"] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    // Card CFL-MPACK-EXTERNAL-DECLARATIONS: fifty plain declarations read off
    // the CFL and mpack bodies at 66910c10, 046accf6 and 34155955 (the four
    // return-code dispositions and the `cfl_sds_printf` slot move are withheld
    // into their own tables and skipped below). Owned results are the
    // nullable heap constructors; releases are the nullable destructors;
    // `cfl_sds_cat` is `realloc`'s reallocation of its owned formal 0;
    // `cfl_kvlist_fetch` is borrowed from its list (formal 0).
    for (name, parameters) in [
        ("cfl_sds_create_size", 1),
        ("cfl_sds_create_len", 2),
        ("cfl_sds_create", 1),
        ("cfl_kvlist_create", 0),
        ("cfl_array_create", 1),
        ("cfl_variant_create_from_bool", 1),
        ("cfl_variant_create_from_int64", 1),
        ("cfl_variant_create_from_double", 1),
        ("cfl_variant_create_from_string", 1),
        ("cfl_utils_split", 3),
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new(
                vec![P::Borrowed; parameters],
                R::Owned { nullable: true },
            ),
        );
    }
    for name in [
        "cfl_kvlist_destroy",
        "cfl_array_destroy",
        "cfl_variant_destroy",
        "cfl_utils_split_free",
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([P::Released { nullable: true }], R::None),
        );
    }
    for name in [
        "cfl_sds_set_len",
        "cfl_sds_len_set",
        "cfl_kvlist_insert_uint64",
        "cfl_kvlist_insert_bytes",
        "cfl_array_append_string",
        "cfl_array_append_bytes",
        "cfl_array_append_bool",
        "cfl_array_append_int64",
        "cfl_array_append_double",
        "mpack_start_map",
        "mpack_start_array",
        "mpack_write_nil",
        "mpack_write_u64",
        "mpack_write_u32",
        "mpack_write_i32",
        "mpack_write_int",
        "mpack_write_uint",
        "mpack_writer_flag_error",
        "mpack_tag_type",
        "mpack_tag_int_value",
        "mpack_tag_uint_value",
        "mpack_tag_double_value",
        "mpack_tag_array_count",
        "mpack_tag_map_count",
        "mpack_tag_str_length",
        "mpack_tag_bin_length",
        "mpack_done_array",
        "mpack_done_map",
        "mpack_done_str",
        "mpack_done_bin",
        "mpack_reader_destroy",
        "mpack_expect_nil",
        "mpack_read_bytes",
        "mpack_read_cstr",
    ] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    old.insert_contract(
        "cfl_sds_cat",
        ResourceFunctionContract::new(
            [P::Owned { nullable: true }, P::Borrowed],
            R::Reallocated {
                parameter: 0,
                nullable: true,
            },
        ),
    );
    old.insert_contract(
        "cfl_kvlist_fetch",
        ResourceFunctionContract::new(
            vec![P::Borrowed; 2],
            R::Derived {
                parameter: 0,
                extent: DerivedExtent::Borrowed,
                nullable: true,
                const_dropped: false,
            },
        ),
    );
    // Rule 37 deliberately replaces only these nullable inherited modes.
    // Their stronger result is a body-checked specification under the named
    // allocation premise; it must never become an unchecked non-null fact.
    let checked =
        qcore_compiler::contract_loader::declared_checked_specifications(contracts).unwrap();
    let premises = qcore_compiler::contract_loader::declared_premises(contracts).unwrap();
    for name in ["rd_calloc", "rd_strdup"] {
        assert!(checked.contains(name), "{name} must remain body-checked");
        assert!(
            premises[name]
                .iter()
                .any(|p| p.name == "asserted_allocation")
        );
        old.insert_contract(
            name,
            ResourceFunctionContract::new([], R::Owned { nullable: false }),
        );
    }
    // Card LIBRDKAFKA-HEADER-INLINES: the 59 librdkafka header definitions of
    // `librdkafka/header_inlines.qv` had no previous reading; each is its
    // plain v1 mode, read off its body at 66910c10 and 046accf6.
    for name in [
        "rd_kafka_buf_write",
        "rd_kafka_buf_write_i8",
        "rd_kafka_buf_write_i16",
        "rd_kafka_buf_write_i32",
        "rd_kafka_buf_write_i64",
        "rd_kafka_buf_write_bool",
        "rd_kafka_buf_write_uvarint",
        "rd_kafka_buf_write_varint",
        "rd_kafka_buf_write_arraycnt",
        "rd_kafka_buf_write_str",
        "rd_kafka_buf_write_kstr",
        "rd_kafka_buf_write_kbytes",
        "rd_kafka_buf_write_bytes",
        "rd_kafka_buf_write_uuid",
        "rd_kafka_buf_update_i8",
        "rd_kafka_buf_update_i16",
        "rd_kafka_buf_update_i32",
        "rd_kafka_buf_update_u32",
        "rd_kafka_buf_update_i64",
        "rd_kafka_buf_finalize_arraycnt",
        "rd_kafka_buf_crc_init",
        "rd_kafka_set_last_error",
        "rd_kafka_q_len",
        "rd_kafka_q_yield",
        "rd_kafka_q_reset",
        "rd_kafka_q_concat0",
        "rd_kafka_q_prepend0",
        "rd_kafka_msgq_init",
        "rd_kafka_msgq_concat",
        "rd_kafka_msgq_move",
        "rd_kafka_msgq_purge",
        "rd_kafka_broker_get_state",
        "rd_kafka_topic_get_error",
        "rd_kafka_op_version_outdated",
        "rd_kafka_app_poll_start",
        "rd_kafka_app_polled",
        "rd_kafka_curr_msgs_add",
        "rd_kafka_curr_msgs_wait_zero",
        "rd_kafka_txn_add_partition",
        "rd_atomic64_set",
        "rd_usleep",
        "rd_crc32_init",
        "rd_crc32_update",
        "rd_buf_write_pos",
        "rd_slice_read_varint",
        "rd_varint_dec_i64",
        "rd_avl_remove_elm",
    ] {
        old.insert_contract(name, ResourceFunctionContract::new([], R::None));
    }
    // An op (or message) leaves its caller's custody on every exit: linked
    // into a queue or destroyed.
    for name in ["rd_kafka_q_enq", "rd_kafka_q_reenq", "rd_kafka_msgq_enq"] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([P::Borrowed, P::Consumed { nullable: false }], R::None),
        );
    }
    for name in [
        "rd_kafkap_str_new",
        "rd_kafkap_bytes_new",
        "rd_kafka_partition_leader_new",
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new([], R::Owned { nullable: true }),
        );
    }
    old.insert_contract(
        "rd_kafka_partition_leader_destroy",
        ResourceFunctionContract::new([P::Released { nullable: false }], R::None),
    );
    for (name, parameter, extent, const_dropped) in [
        ("rd_kafka_msgq_first", 0, DerivedExtent::Borrowed, true),
        ("rd_kafka_msgq_last", 0, DerivedExtent::Borrowed, true),
        (
            "rd_kafka_topic_partition_toppar",
            1,
            DerivedExtent::Borrowed,
            true,
        ),
        ("rd_kafka_rkt_get_lw", 0, DerivedExtent::Exact, false),
        ("rd_tmpabuf_alloc0", 2, DerivedExtent::Borrowed, false),
    ] {
        old.insert_contract(
            name,
            ResourceFunctionContract::new(
                [],
                R::Derived {
                    parameter,
                    extent,
                    nullable: true,
                    const_dropped,
                },
            ),
        );
    }
    // Explicitly borrowed trailing arguments were implicit in the old table.
    fn canonical(mut contract: ResourceFunctionContract) -> ResourceFunctionContract {
        while contract.parameters.last() == Some(&P::Borrowed) {
            contract.parameters.pop();
        }
        contract
    }
    // Card CONTRACT-COUNT-PINS-FROM-LOCKS: `old` is the literal table of the
    // modes the function map held when this test was last edited by hand
    // (every name in it at base 25508ccaf, and each still compared with it
    // below). A function-map declaration added since has no previous mode: its
    // mode is pinned by its lock's `resource_mode` instead, so a contract card
    // adds it to its provider's lock, not to this file.
    let locked_modes = contract_locks::function_modes(manifest().parent().unwrap());
    for source in contracts.source_assumptions().values() {
        for declaration in qcore_compiler::parse_source_program(source)
            .unwrap()
            .declarations
        {
            let name = declaration.value.name.clone();
            // Card PLATFORM-ONLY-DECLARATION-SCOPE: a platform-scoped
            // declaration stands in the platform table alone; no target is
            // specialised here (C06.2).
            let scope = qcore_contract::contract_loader::platform_scope_of(&declaration.value);
            if !scope.is_unrestricted() {
                assert!(
                    contracts.platform_functions()[&name]
                        .iter()
                        .any(|variant| variant.scope == scope),
                    "{name}"
                );
                continue;
            }
            // W47-CONDVAR-JOIN-STOP-PATHS: a declaration awaiting review is
            // withheld (C06.1): it has no mode to preserve.
            // Card W47-LOOP-OWNER-INSTANCE-FLOW: a declaration held for human
            // review is withheld from the function map (contract spec C06.1).
            if contracts.pending_review().contains_key(&name) {
                assert!(contracts.contract(&name).is_none(), "{name}");
                continue;
            }
            // Card CALLEE-RETENTION-CLASS1: a return-code disposition and a
            // retaining declaration are withheld into their own tables (C04.13,
            // C04.14); neither has a previous plain mode to preserve.
            // Card R130-CFL-ARENA-EXT: so is an owned-unless declaration
            // (C04.3.7).
            if contracts.relational_contract(&name).is_some()
                || contracts.retaining_contract(&name).is_some()
                || contracts.owned_unless(&name).is_some()
            {
                assert!(contracts.contract(&name).is_none(), "{name}");
                continue;
            }
            let loaded = contracts.contract(&name).unwrap().clone();
            assert_eq!(
                Some(&serde_json::to_value(&loaded).unwrap()),
                locked_modes.get(&name),
                "{name}: the loaded mode is not the one its inventory lock records"
            );
            if let Some(previous) = old.contract(&name) {
                assert_eq!(canonical(loaded), canonical(previous.clone()), "{name}");
            }
        }
    }
    // Every function-map mode a lock records is loaded: the map is exactly
    // the locks'.
    assert_eq!(
        contracts.functions().keys().collect::<Vec<_>>(),
        locked_modes.keys().collect::<Vec<_>>()
    );
}

#[test]
fn loaded_contract_changes_drive_custody_verdicts() {
    let contracts = production_contracts();
    for (source, expected) in [
        (
            "void test(void) { void *p = malloc(8); if (p) free(p); }",
            AnalysisStatus::Safe,
        ),
        (
            "void test(void) { void *p = malloc(8); }",
            AnalysisStatus::Unsafe,
        ),
        (
            "void test(void) { void *p = malloc(8); if (p) { free(p); free(p); } }",
            AnalysisStatus::Unsafe,
        ),
        ("void test(void) { absent(); }", AnalysisStatus::Unknown),
        (
            "void test(void) { void *p = rd_malloc(8); void *q = rd_realloc(p, 16); if (q) { rd_free(q); } else { rd_free(p); } }",
            AnalysisStatus::Safe,
        ),
        (
            "void test(void) { void *p = rd_malloc(8); p = rd_realloc(p, 16); rd_free(p); }",
            AnalysisStatus::Unsafe,
        ),
    ] {
        assert_eq!(
            analyze_legacy_c_translation_unit(source, "test", contracts)
                .unwrap()
                .status,
            expected,
            "{source}"
        );
    }
    let source = "void test(void) { void *p = alloc(); }";
    assert_eq!(
        analyze_legacy_c_translation_unit(source, "test", &load(ALLOC).unwrap())
            .unwrap()
            .status,
        AnalysisStatus::Unsafe
    );
    let neutral = ALLOC.replace("resource_return_owned(nullable)", "resource_return_none()");
    assert_eq!(
        analyze_legacy_c_translation_unit(source, "test", &load(&neutral).unwrap())
            .unwrap()
            .status,
        AnalysisStatus::Safe
    );
}

#[test]
fn unsupported_or_incomplete_contracts_fail_atomically() {
    for bad in [
        ALLOC.replace("resource_contract_v1", "resource_contract_v2"),
        ALLOC.replace(
            "requires resource_contract_v1;",
            "requires resource_contract_v1; requires size > 0;",
        ),
        ALLOC.replace(
            "resource_return_owned(nullable)",
            "result != error_sentinel",
        ),
        ALLOC.replace("ensures normal", "ensures error Failed"),
        ALLOC.replace("ensures normal", "ensures any"),
        ALLOC.replace("ensures normal", "quant normal"),
        ALLOC.replace(
            "resource_return_owned(nullable)",
            "resource_return_owned(nullable,)",
        ),
        ALLOC.replace(
            "resource_return_owned(nullable)",
            "resource_return_owned(nullable) and hidden()",
        ),
        ALLOC.replace(
            "resource_return_owned(nullable)",
            "resource_return_owned(maybe)",
        ),
        ALLOC.replace("requires resource_contract_v1;", ""),
        ALLOC.replace("ensures normal resource_return_owned(nullable);", ""),
        ALLOC.replace("ptr<mut, u8> contract", "usize contract"),
        ALLOC.replace("contract {", "effects { hidden } contract {"),
        ALLOC.replace("extern fn", "fn"),
        ALLOC.replace("module contract;", "module library;"),
        ALLOC.replace("alloc()", "alloc(size: usize)"),
        format!("{ALLOC}\nextern fn other() -> unit;"),
        format!("{ALLOC}\nconst other: usize = 1;"),
        "module contract;".into(),
        String::new(),
    ] {
        assert!(load(&bad).is_err(), "accepted {bad}");
    }
    assert!(load_resource_contract_sources(&BTreeMap::new()).is_err());
    assert!(
        load_resource_contract_files(&[manifest().with_file_name("missing-contract.qcore")])
            .is_err()
    );
}

/// Card CONTRACT-SUPERSESSION (contract spec C06.6): a function declared by
/// two modules is no longer refused; with no pin stamps (this loader has none)
/// it is withheld as a contract conflict, identical texts included, and no
/// declaration of it is in force. A function declared twice in one module and
/// a module selected twice are still refused.
#[test]
fn duplicate_functions_are_withheld_and_duplicate_inputs_rejected() {
    let sources = BTreeMap::from([("a".into(), ALLOC.into()), ("b".into(), ALLOC.into())]);
    let loaded = load_resource_contract_sources(&sources).unwrap();
    assert_eq!(loaded.contract_conflict().len(), 1);
    assert!(loaded.functions().is_empty());
    assert!(
        load(&format!(
            "{ALLOC}{}",
            ALLOC.trim_start_matches("module contract;")
        ))
        .unwrap_err()
        .contains("declared twice in one module")
    );
    let file = manifest()
        .parent()
        .unwrap()
        .join("providers/quirin-provider-libc/contracts/libc/memory.qv");
    assert!(
        load_resource_contract_files(&[file.clone(), file])
            .unwrap_err()
            .contains("duplicate contract input")
    );
    let conflicting = BTreeMap::from([
        ("a".into(), ALLOC.into()),
        ("b".into(), ALLOC.replace("nullable", "nonnull")),
    ]);
    let loaded = load_resource_contract_sources(&conflicting).unwrap();
    let conflict = loaded.contract_conflict().values().next().unwrap();
    assert_eq!(conflict.declarations.len(), 2, "both texts are retained");
    assert!(loaded.functions().is_empty());
}

#[test]
fn all_parameter_modes_are_explicit_and_indexed_by_declared_names() {
    for (predicate, expected) in [
        ("resource_borrowed(p)", P::Borrowed),
        ("resource_owned(p, nonnull)", P::Owned { nullable: false }),
        (
            "resource_consumed(p, nullable)",
            P::Consumed { nullable: true },
        ),
        (
            "resource_released(p, nullable)",
            P::Released { nullable: true },
        ),
        ("resource_out(p, nonnull)", P::Out { nullable: false }),
        (
            "resource_stored(p, owner, nullable)",
            P::Stored {
                owner_parameter: 0,
                nullable: true,
            },
        ),
        (
            "resource_removed(p, owner, nonnull)",
            P::Removed {
                owner_parameter: 0,
                nullable: false,
            },
        ),
    ] {
        let source = format!(
            "module contract;
        extern fn transfer(owner: ptr<mut, u8>, p: ptr<mut, ptr<mut, u8>>) -> unit contract {{
            requires resource_contract_v1;
            ensures normal resource_owned(owner, nonnull);
            ensures normal {predicate};
            ensures normal resource_return_none();
        }};"
        );
        let contracts = load(&source).unwrap();
        assert_eq!(
            contracts.contract("transfer").unwrap().parameters,
            [P::Owned { nullable: false }, expected]
        );
        assert!(
            load(&source.replace(
                "resource_return_none()",
                "resource_return_none(); ensures normal resource_return_none()"
            ))
            .is_err()
        );
    }
}

#[test]
fn invalid_parameter_bindings_and_types_are_rejected() {
    let source = "module contract;
        extern fn transfer(owner: ptr<mut, u8>, p: ptr<mut, u8>) -> unit contract {
            requires resource_contract_v1;
            ensures normal resource_owned(owner, nonnull);
            ensures normal resource_stored(p, owner, nullable);
            ensures normal resource_return_none();
        };";
    for bad in [
        source.replace("resource_stored(p, owner", "resource_stored(p, p"),
        source.replace("resource_stored(p, owner", "resource_stored(p, missing"),
        source.replace("resource_owned(owner, nonnull)", "resource_borrowed(owner)"),
        source.replace(
            "resource_stored(p, owner, nullable)",
            "resource_out(p, nullable)",
        ),
        source.replace("p: ptr<mut, u8>", "p: usize"),
        source.replace(
            "resource_stored(p, owner, nullable)",
            "resource_borrowed(owner)",
        ),
        source.replace("p: ptr<mut, u8>", "owner: ptr<mut, u8>"),
        source
            .replace("unit contract", "ptr<mut, u8> contract")
            .replace(
                "resource_return_none()",
                "resource_return_reallocated(p, nullable)",
            ),
    ] {
        assert!(load(&bad).is_err(), "accepted {bad}");
    }
}

#[test]
fn certificates_replay_exact_assumptions_and_reject_table_mutation() {
    let contracts = production_contracts();
    let source = concat!(
        "void *malloc(__SIZE_TYPE__ size);\n",
        "void free(void *pointer);\n",
        "void test(void) { void *p = malloc(8); free(p); }",
    );
    let unit = C11TranslationUnit {
        source,
        ..C11TranslationUnit::default()
    };
    let Ok(UnrestrictedLegacyResult::Safe(mut certificate)) =
        analyze_unrestricted_c11(&unit, "test", contracts)
    else {
        panic!("fixture did not produce a Safe certificate");
    };
    check_legacy_safety_certificate(&certificate).unwrap();
    // Card CONTRACT-COUNT-PINS-FROM-LOCKS: the count is derived from the
    // providers' inventory locks (`tests/support/contract_locks.rs`), so a
    // contract card edits only its provider crate and lock. The former
    // literal and its per-card history are in this file at base 25508ccaf.
    assert_eq!(
        certificate.contracts.source_assumptions().len(),
        lock_totals().resource_view_modules
    );
    certificate
        .contracts
        .insert("malloc", ResourceApiKind::Neutral);
    assert!(
        check_legacy_safety_certificate(&certificate)
            .unwrap_err()
            .contains("source assumptions")
    );
}

/// Every scalar in the ABI table is an opaque borrowed-only projection: it can
/// be a borrowed argument or a plain result, and every custody mode on it is
/// rejected rather than approximated.
#[test]
fn every_abi_scalar_is_a_borrowed_only_projection() {
    // Card NEIGHBOURS added `f32`/`f64` under the condition this table's own
    // note stated for them — a resource API in scope that passes one: Fluent
    // Bit's `double flb_time_now()`. The loop below still runs over the WHOLE
    // table, so the two new entries are checked to reject every custody mode
    // exactly as the integer entries do; nothing about the refusals moved.
    // Card W48-QRLIB-LONG-SPELLING added C's two `long` types on those terms.
    assert_eq!(
        SCALAR_ABI_TYPES,
        [
            "bool", "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize", "f32",
            "f64", "c_long", "c_ulong"
        ]
    );
    // Card W43-ABI-ENUM-AND-CONST-PP (gateway rule 12v) added the pointer to
    // a pointer to const, deliberately.
    assert_eq!(
        POINTER_ABI_TYPES,
        [
            "ptr<mut, u8>",
            "ptr<const, u8>",
            "ptr<mut, ptr<mut, u8>>",
            "ptr<mut, ptr<const, u8>>"
        ]
    );
    // Card CONSTRUCTOR-RESIDUALS-ABI-TYPEDEF added the projection of a pointer
    // to function, under the same condition NEIGHBOURS stated for the floats: a
    // resource API in scope passes one — msgpack's `msgpack_packer_init`, which
    // production `flb_input_chunk_create` calls. It is deliberately NOT an entry
    // of `POINTER_ABI_TYPES` and deliberately not spelled `ptr<…>`, because both
    // custody gates key on the leading word `ptr`. The loop below therefore runs
    // over it as well, and checks it rejects every custody mode exactly as an
    // integer entry does: a function designator is never a resource identity, so
    // no declaration may claim custody of one.
    assert_eq!(FUNCTION_POINTER_ABI_TYPE, "fnptr");
    assert!(!POINTER_ABI_TYPES.contains(&FUNCTION_POINTER_ABI_TYPE));
    assert!(!SCALAR_ABI_TYPES.contains(&FUNCTION_POINTER_ABI_TYPE));
    assert!(!FUNCTION_POINTER_ABI_TYPE.starts_with("ptr"));
    for scalar in SCALAR_ABI_TYPES
        .iter()
        .chain(std::iter::once(&FUNCTION_POINTER_ABI_TYPE))
    {
        let argument = format!(
            "module contract;
        extern fn probe(n: {scalar}) -> ptr<mut, u8> contract {{
            requires resource_contract_v1;
            ensures normal resource_borrowed(n);
            ensures normal resource_return_owned(nullable);
        }};"
        );
        let contracts = load(&argument).unwrap_or_else(|e| panic!("{scalar} argument: {e}"));
        assert_eq!(
            contracts.contract("probe").unwrap(),
            &ResourceFunctionContract::new([P::Borrowed], R::Owned { nullable: true }),
            "{scalar}"
        );
        let result = format!(
            "module contract;
        extern fn probe(p: ptr<mut, u8>) -> {scalar} contract {{
            requires resource_contract_v1;
            ensures normal resource_released(p, nonnull);
            ensures normal resource_return_none();
        }};"
        );
        let contracts = load(&result).unwrap_or_else(|e| panic!("{scalar} result: {e}"));
        assert_eq!(
            contracts.contract("probe").unwrap(),
            &ResourceFunctionContract::new([P::Released { nullable: false }], R::None),
            "{scalar}"
        );
        // A scalar never carries custody, and a non-`None` result needs a
        // pointer return type.
        for bad in [
            argument.replace("resource_borrowed(n)", "resource_owned(n, nonnull)"),
            argument.replace("resource_borrowed(n)", "resource_released(n, nonnull)"),
            argument.replace("resource_borrowed(n)", "resource_out(n, nonnull)"),
            result.replace("resource_return_none()", "resource_return_owned(nullable)"),
        ] {
            assert!(load(&bad).is_err(), "accepted {bad}");
        }
    }
    // Card W44-LIBC-RESIDUALS added the projection of the compiler's
    // `__builtin_va_list`, under the same condition: glibc's `vsnprintf`, which
    // 25 functions of the pinned corpus call. Like `fnptr` it is not a `ptr`
    // spelling, so every custody mode on it is rejected; unlike `fnptr` it is a
    // parameter type only, so no result of it loads at all.
    assert_eq!(VA_LIST_ABI_TYPE, "va_list");
    assert!(!POINTER_ABI_TYPES.contains(&VA_LIST_ABI_TYPE));
    assert!(!SCALAR_ABI_TYPES.contains(&VA_LIST_ABI_TYPE));
    assert!(!VA_LIST_ABI_TYPE.starts_with("ptr"));
    let argument = format!(
        "module contract;
        extern fn probe(p: ptr<mut, u8>, ap: {VA_LIST_ABI_TYPE}) -> i32 contract {{
            requires resource_contract_v1;
            ensures normal resource_borrowed(p);
            ensures normal resource_borrowed(ap);
            ensures normal resource_return_none();
        }};"
    );
    let contracts = load(&argument).unwrap_or_else(|e| panic!("va_list argument: {e}"));
    assert_eq!(
        contracts.contract("probe").unwrap(),
        &ResourceFunctionContract::new([P::Borrowed, P::Borrowed], R::None),
    );
    for bad in [
        argument.replace("resource_borrowed(ap)", "resource_owned(ap, nonnull)"),
        argument.replace("resource_borrowed(ap)", "resource_released(ap, nonnull)"),
        argument.replace("resource_borrowed(ap)", "resource_out(ap, nonnull)"),
        argument.replace("-> i32", &format!("-> {VA_LIST_ABI_TYPE}")),
    ] {
        assert!(load(&bad).is_err(), "accepted {bad}");
    }
    // Types outside the table stay rejected: `unit` is a result type only, and
    // a pointer spelling the pointer table does not carry is not a projection
    // this loader can read. Card NEIGHBOURS moved `f32`/`f64` OUT of this list
    // and into `SCALAR_ABI_TYPES`; the two entries that stay here are the
    // load-bearing half of this check, and the loop above now covers the floats
    // in the borrowed-only direction instead.
    for parameter in ["unit", "ptr<const, ptr<const, u8>>"] {
        let source = format!(
            "module contract;
        extern fn probe(n: {parameter}) -> unit contract {{
            requires resource_contract_v1;
            ensures normal resource_borrowed(n);
            ensures normal resource_return_none();
        }};"
        );
        assert!(load(&source).is_err(), "accepted parameter {parameter}");
    }
}

/// The `requires resource_contract_v1` marker is the interpreter selector.
/// Asking this loader for a `ResourceContracts` environment over an
/// observation/lifecycle module must fail closed — never silently drop the
/// clauses it cannot check and return a weaker table.
#[test]
fn every_corpus_module_outside_the_v1_vocabulary_is_rejected_not_skipped() {
    let modules = contract_corpus::sources();
    // Includes the runtime-only reopen-failure and integrity observation
    // modules; neither carries the v1 marker, so both are rejected here.
    // Card CONTRACT-COUNT-PINS-FROM-LOCKS: the count is derived from the
    // providers' inventory locks (`tests/support/contract_locks.rs`), so a
    // contract card edits only its provider crate and lock. The former
    // literal and its per-card history are in this file at base 25508ccaf.
    let totals = lock_totals();
    assert_eq!(modules.len(), totals.corpus_modules, "corpus module count");

    let mut selected = 0;
    let mut v1_declarations = 0;
    let mut rejected_declarations = 0;
    for (relative, path) in &modules {
        // Card CONTRACT-INHERIT-ADOPTION: a module that inherits is read as its
        // elaboration, the text every loader parses; so every count here is of
        // elaborated declarations, and a conversion to `contract inherit`
        // moves none of them.
        let source = contract_corpus::text(relative, path);
        let parsed = qcore_compiler::parse_source_program(&source).unwrap();
        let marked = |declaration: &qcore_compiler::SourceDeclaration| {
            declaration.function_contract.as_ref().is_some_and(|c| {
                c.clauses
                    .iter()
                    .any(|clause| clause.value.expression_source.trim() == "resource_contract_v1")
            })
        };
        let all_marked = parsed.declarations.iter().all(|d| marked(&d.value));
        let loaded =
            load_resource_contract_sources(&BTreeMap::from([(relative.clone(), source.clone())]));
        assert_eq!(
            loaded.is_ok(),
            all_marked,
            "{relative}: marker and loadability disagree ({loaded:?})"
        );
        if all_marked {
            selected += 1;
        }
        // Per declaration, so a marked declaration cannot smuggle an unmarked
        // sibling through a module that happens to load. Card
        // SUPPLIED-OWNED-RETURN-CODE-HANDOFF: a declaration is read with its
        // module's aliases (module-local context, never a declaration).
        let aliases = parsed
            .aliases()
            .iter()
            .map(|alias| format!("{}\n", &source[alias.span.start..alias.span.end]))
            .collect::<String>();
        for declaration in &parsed.declarations {
            // An elaborated `alias extern fn NAME = TARGET;` requires its
            // target `extern fn` in scope to parse; both carry the same
            // contract clauses, so marker and loadability still agree.
            let target_text = declaration
                .value
                .alias_of
                .as_deref()
                .and_then(|target_name| {
                    parsed
                        .declarations
                        .iter()
                        .find(|d| d.value.name == target_name && d.value.alias_of.is_none())
                })
                .map(|target| format!("{}\n", &source[target.span.start..target.span.end]))
                .unwrap_or_default();
            let text = &source[declaration.span.start..declaration.span.end];
            let single = BTreeMap::from([(
                relative.clone(),
                format!("module contract;\n{aliases}{target_text}{text}\n"),
            )]);
            let outcome = load_resource_contract_sources(&single);
            assert_eq!(
                outcome.is_ok(),
                marked(&declaration.value),
                "{relative}: {} marker and loadability disagree ({outcome:?})",
                declaration.value.name
            );
            if marked(&declaration.value) {
                v1_declarations += 1;
            } else {
                rejected_declarations += 1;
            }
        }
    }
    // Every module whose declarations all carry the marker is selected and
    // every other declaration belongs to another interpreter and is rejected.
    // Each count is the locks' (as above): selected, the resource views; v1,
    // the declarations with a resource table; rejected, the declarations
    // without one plus every declaration that is not `extern fn`.
    assert_eq!(
        (selected, v1_declarations, rejected_declarations),
        (
            totals.resource_view_modules,
            totals.v1_declarations,
            totals.rejected_declarations
        )
    );
    // A declaration held for human review is loaded and withheld from the
    // function map (contract spec C06.1): the map plus the held set is every
    // v1 declaration. Each table's size is the locks' count of declarations
    // in that table.
    let loaded = production_contracts();
    assert_eq!(loaded.pending_review().len(), totals.pending_review);
    // Card CALLEE-RETENTION-CLASS1: a return-code disposition (contract spec
    // C04.13) and a retaining declaration (C04.14) are loaded and withheld
    // from the function map into their own tables, as are the slot moves and
    // interior borrows (C04.15, C04.16), the keeps and drops (C04.17), the
    // callback, queue-serving, op-constructor and member-path declarations
    // (C04.19), the guarded descriptor-cell declarations (C04.6.2) and the
    // `quant cell` hosts (C04.6.3).
    assert_eq!(loaded.relational().len(), totals.relational);
    assert_eq!(loaded.retaining().len(), totals.retaining);
    // Card R130-CFL-ARENA-EXT: the owned-unless declarations (C04.3.7).
    assert_eq!(
        loaded.owned_unless_declarations().len(),
        totals.owned_unless
    );
    assert_eq!(loaded.functions().len(), totals.functions);
    assert_eq!(
        loaded
            .platform_functions()
            .values()
            .map(Vec::len)
            .sum::<usize>(),
        totals.platform_overrides
    );
    assert_eq!(
        loaded.functions().len()
            + loaded.pending_review().len()
            + loaded.relational().len()
            + loaded.retaining().len()
            + loaded.owned_unless_declarations().len()
            // A `[[quant #platform ...]]` declaration beside the default one.
            + loaded
                .platform_functions()
                .values()
                .map(Vec::len)
                .sum::<usize>(),
        v1_declarations
    );

    // The marker is a selector, not a bypass: attaching it to a lifecycle
    // declaration still rejects, because the rest of that declaration is
    // owned by the language front end.
    let lifecycle = std::fs::read_to_string(&modules["chunkio/chunk_destructor.qv"]).unwrap();
    let marked = lifecycle.replacen("contract {", "contract { requires resource_contract_v1;", 1);
    assert_ne!(marked, lifecycle);
    assert!(load(&marked).is_err());
}

/// Card CONTRACT-COUNT-PINS-FROM-LOCKS: `tests/support/contract_locks_cases.json`
/// holds the cases both aggregate readers must agree on
/// (`scripts/tests/test_contract_corpus.py` runs the same file against
/// `contract_corpus.lock_totals`): the totals are sums of lock fields, and a
/// lock inconsistent with the load path or with itself is refused, never
/// summed.
#[test]
fn lock_totals_agree_with_the_shared_cases() {
    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let cases: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(repository.join("tests/support/contract_locks_cases.json"))
            .unwrap(),
    )
    .unwrap();
    let root =
        std::env::temp_dir().join(format!("qcore-contract-lock-totals-{}", std::process::id()));
    let write = |locks: &serde_json::Map<String, serde_json::Value>| {
        std::fs::create_dir_all(root.join("providers")).unwrap();
        std::fs::write(
            root.join("providers/contract-load-path.json"),
            cases["load_path"].to_string(),
        )
        .unwrap();
        for (name, lock) in locks {
            std::fs::create_dir_all(root.join("providers").join(name)).unwrap();
            std::fs::write(
                root.join("providers")
                    .join(name)
                    .join("contract-inventory.lock"),
                lock.to_string(),
            )
            .unwrap();
        }
    };
    let locks = cases["locks"].as_object().unwrap();
    write(locks);
    let (totals, modes) = contract_locks::try_lock_contents(&root).unwrap();
    assert_eq!(
        serde_json::to_value(&modes).unwrap(),
        cases["function_modes"]
    );
    let expected = cases["totals"].as_object().unwrap();
    assert_eq!(
        totals
            .fields()
            .iter()
            .map(|(field, value)| (field.to_string(), *value as u64))
            .collect::<BTreeMap<_, _>>(),
        expected
            .iter()
            .map(|(field, value)| (field.clone(), value.as_u64().unwrap()))
            .collect::<BTreeMap<_, _>>()
    );
    for refusal in cases["refusals"].as_array().unwrap() {
        let mut mutated = locks.clone();
        let lock = mutated
            .get_mut(refusal["crate"].as_str().unwrap())
            .unwrap()
            .as_object_mut()
            .unwrap();
        for (key, value) in refusal["replace"].as_object().unwrap() {
            lock.insert(key.clone(), value.clone());
        }
        write(&mutated);
        let error = contract_locks::try_lock_totals(&root).unwrap_err();
        assert!(
            error.contains(refusal["contains"].as_str().unwrap()),
            "{}: {error}",
            refusal["why"]
        );
    }
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn manifest_selection_rejects_unknown_schema_missing_inputs_and_traversal() {
    let directory =
        std::env::temp_dir().join(format!("qcore-contract-manifest-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("selection.json");
    std::fs::write(directory.join("api.qcore"), ALLOC).unwrap();
    for text in [
        r#"{"schema_version":2,"modules":["api.qcore"]}"#,
        r#"{"schema_version":1,"modules":[]}"#,
        r#"{"schema_version":1,"modules":["api.qcore"],"fallback":true}"#,
        r#"{"schema_version":1,"modules":["api.qcore","absent.qcore"]}"#,
        r#"{"schema_version":1,"modules":["../api.qcore"]}"#,
        r#"{"schema_version":1,"modules":["/api.qcore"]}"#,
        r#"{"schema_version":1,"modules":["api.qcore","api.qcore"]}"#,
        "invalid JSON",
    ] {
        std::fs::write(&path, text).unwrap();
        assert!(
            load_resource_contract_manifest(&path).is_err(),
            "accepted {text}"
        );
    }
    std::fs::write(&path, r#"{"schema_version":1,"modules":["api.qcore"]}"#).unwrap();
    let loaded = load_resource_contract_manifest(&path).unwrap();
    assert_eq!(loaded.source_assumptions().values().next().unwrap(), ALLOC);
    // Immutable evidence survives deletion of the original selected file.
    std::fs::remove_dir_all(&directory).unwrap();
    check_source_assumptions(&loaded).unwrap();
}
