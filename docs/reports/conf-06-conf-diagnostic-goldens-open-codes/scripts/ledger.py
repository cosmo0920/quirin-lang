"""Card CONF-06: rewrite the 38 `open` entries of the diagnostic-golden
ledger and add the seven new cases. Run once from the worktree root; the
expected vectors and the pair census are then filled from the driver's own
output (QCORE_DIAGNOSTIC_GOLDENS_ACTUAL) and reviewed by hand."""
import json
import pathlib
import sys

G = pathlib.Path('compiler/tests/fixtures/diagnostic_goldens/goldens.json')

NOTE = 'constructed by card CONF-06 (CONF-DIAGNOSTIC-GOLDENS-OPEN-CODES)'


def case(id_, code, path, note, registry=None):
    options = {'entry': None}
    if registry:
        options['registry'] = registry
    return {
        'id': id_, 'code': code,
        'files': [{'path': path, 'fixture': f'{id_}/{path}.in'}],
        'options': options, 'note': f'{NOTE}: {note}', 'route': None, 'expected': [],
    }


new = [
    case('Q610-a-guard-reads-a-footprint-its-mutex-does-not-protect', 'Q610', 'guarded.qcore',
         'a section of `m` reads `other`, which `m` does not protect'),
    case('Q613-a-child-grows-a-generation-it-did-not-create', 'Q613', 'guarded.qcore',
         'a child task grows `a`, which the root created; carries Q621 as a secondary diagnostic'),
    case('Q622-an-unranked-nested-lock-is-an-unsupported-construct', 'Q622', 'guarded.qcore',
         'a section of `b` nested in a section of `a` with no declared lock rank'),
    case('Q625-a-module-that-ranks-only-some-mutexes-is-refused', 'Q625', 'guarded.qcore',
         '`a` declares a rank and `b` does not'),
    case('Q626-a-growth-outside-an-open-invariant-is-refused', 'Q626', 'guarded.qcore',
         '`grow` with the invariant closed'),
    case('Q660-two-workers-writing-one-field-overlap', 'Q660', 'bitfield_concurrency.qcore',
         'two workers write the same addressable field'),
    case('Q703-an-unvalidated-provider-allegation-is-named', 'Q703', 'scope.qc',
         'the test registry `alleging-provider` answers `Unsafe` with no evidence',
         registry='alleging-provider'),
]
def apply():
    m = json.loads(G.read_text())
    ids = {c['id'] for c in m['cases']}
    for c in new:
        assert c['id'] not in ids
    m['cases'].extend(new)

    REGION = ['crates/qcore-verification/src/driver.rs', 'crates/qcore-frontend/src/source_epoch_tasks.rs']
    MUTEX = ['crates/qcore-frontend/src/source_mutex.rs']
    FOOT = ['crates/qcore-frontend/src/source_bitfield_concurrency.rs', 'crates/qcore-core/src/socket_footprint.rs']
    DRIVER = ['crates/qcore-frontend/src', 'crates/qcore-verification/src', 'compiler/src', 'crates/qcore-c-gateway/src']
    ER = 'crates/qcore-core/tests/unit/error_region.rs::'
    MI = 'crates/qcore-core/tests/unit/mutex_invariant.rs::'
    DF = 'crates/qcore-core/tests/unit/disjoint_footprint.rs::'
    RT = 'crates/qcore-core/tests/unit/region_task_credit.rs::'

    FOOT_ROUTES = ('The driver reaches `DisjointFootprintsV1` on two routes only: '
                   '`source.bitfield-concurrency.v1` (`source_bitfield_concurrency.rs`: one record object, '
                   'generation 1, count 1, one `DeriveSlice` of element 0 and one `DeriveField` per write, '
                   'then pairwise `AssertDisjoint`) and the socket cell route (`socket_footprint.rs`: one '
                   '`DeriveDescriptorAlias` per socket, then `AssertDisjoint`); `source_mutex_footprint.rs` '
                   'has no driver caller. ')


    def mao(reason, exercised_by=(), absent=()):
        return {'class': 'model-api-only', 'reason': reason, 'exercised_by': list(exercised_by),
                'absent': [{'token': t, 'paths': p} for t, p in absent]}


    def secondary(reason, cases):
        return {'class': 'secondary', 'reason': reason, 'cases': cases}


    L = m['not_golden']
    Q657 = 'Q657-inconsistent-declared-layout-arithmetic-is-refused-by-the-co'
    assert Q657 in ids
    L.update({
        'Q001': mao('`Index`\'s generic presentation code (`frontend::source_diagnostic`). Every '
                    'driver-path call of `source_diagnostic` and of its two generic wrappers '
                    '(`whole_program::diagnostic`, `driver::diagnostic`) names a literal pass other '
                    'than `Index`, and every `Index` refusal is issued with its explicit `Q016`; no '
                    'driver input presents an `Index` refusal generically',
                    absent=[('SemanticPass::Index', ['crates/qcore-verification/src', 'compiler/src',
                                                     'crates/qcore-frontend/src/whole_program.rs'])]),
        'Q307': mao('`ErrorRegionError::RethrowWithUndischargedCleanup` needs a `Raise` while a '
                    'handler holds an opened pack, or a handler exit by an error edge. Both '
                    'source lowerings of `source.region.v1` (the sequential route in `driver.rs` and '
                    'the composed region in `source_epoch_tasks.rs`) admit only `discharge B;` in a '
                    'handler and emit `Raise` only in the region body, which has no nested region',
                    exercised_by=[ER + 'rethrow_requires_prior_discharge']),
        'Q308': mao('`ErrorRegionError::FallibleCleanup` needs an acquisition with a fallible '
                    'destructor or a fallible `Defer`. Both region lowerings set '
                    '`destructor_noexcept: true` and build no `Defer`',
                    exercised_by=[ER + 'fallible_cleanup_is_rejected'],
                    absent=[('destructor_noexcept: false', REGION), ('RegionOp::Defer', REGION)]),
        'Q309': mao('`ErrorRegionError::ResourceInPayloadAndCleanupPack` needs a resource in the '
                    'error payload, which only `MoveToErrorPayload` puts there; neither region '
                    'lowering builds it, so the payload is always empty. No model test constructs '
                    'the condition either (only the code maps are tested); in `error_region` a moved '
                    'resource loses its cleanup action and cannot be reacquired, so the check reads '
                    'as defensive, which is recorded as successor `ERROR-REGION-Q309-WITNESS`',
                    exercised_by=['crates/qcore-frontend/tests/unit/source_region.rs::'
                                  'the_code_of_each_model_refusal_is_the_one_that_pass_already_allocates'],
                    absent=[('RegionOp::MoveToErrorPayload', REGION), ('RegionOp::DropPayload', REGION)]),
        'Q618': mao('`DynamicProtectedShape` is issued only for the `ExtendProtection` event, which '
                    '`source.mutex.guard.v1` has no source form for (its module doc: "no source form '
                    'at all"); `grow` lowers to `GrowProtection` instead',
                    exercised_by=[MI + 'the_protected_shape_cannot_be_changed_after_creation'],
                    absent=[('MutexInvariantEvent::ExtendProtection', MUTEX)]),
        'Q620': mao('`ForgedSynchronizationWitness` is issued only for a `TransferCustody` event, '
                    'which the mutex lowering never builds: a child task receives no share and no '
                    'custody',
                    exercised_by=[MI + 'a_forged_spawn_witness_is_refused'],
                    absent=[('MutexInvariantEvent::TransferCustody', MUTEX)]),
        'Q623': mao('`DeadMutexGeneration` needs an event naming a destroyed generation. The mutex '
                    'lowering emits `DestroyMutex` only at the thread scope\'s exit, once per '
                    'generation, after every statement, and mints each generation identity fresh',
                    exercised_by=[MI + 'every_event_kind_naming_a_destroyed_generation_is_refused']),
        'Q627': mao('`ProtectionGrowthInvariantUnchanged` needs a growth whose new predicate identity '
                    'the generation already carried. `source_mutex::lower_grow` mints the identity '
                    'from a strictly increasing counter (`mint_invariant`) shared with the '
                    'declarations, so it is never one the generation carried',
                    exercised_by=[MI + 'a_growth_must_move_the_predicate_identity_to_an_unused_one']),
        'Q650': mao(FOOT_ROUTES + '`InvalidExtent` needs a zero-sized or unrepresentable extent; a '
                    'record contract with size zero is refused at `Q657` and never validated, and a '
                    'field of a validated contract ends within the record',
                    exercised_by=[DF + 'a_degenerate_or_unrepresentable_extent_is_refused']),
        'Q652': mao(FOOT_ROUTES + '`StaleGeneration` needs a reallocation or destruction; neither '
                    'route builds one',
                    exercised_by=[DF + 'reallocation_retires_every_handle_of_the_previous_generation'],
                    absent=[('FootprintEvent::Reallocate', FOOT), ('FootprintEvent::Destroy', FOOT)]),
        'Q653': mao(FOOT_ROUTES + '`SliceOutOfBounds` needs a slice past the extent; the bit-field '
                    'route derives element 0 of a one-element allocation',
                    exercised_by=[DF + 'a_slice_past_the_declared_extent_is_refused']),
        'Q654': mao(FOOT_ROUTES + '`IdentityNotFresh` needs a reused handle or allocation identity; '
                    'the bit-field route numbers allocations by object and handles by write, and the '
                    'socket route by socket',
                    exercised_by=[DF + 'handle_and_allocation_identities_are_never_reused']),
        'Q658': mao(FOOT_ROUTES + '`UnknownField` needs a field identity its record does not declare; '
                    'the bit-field route takes the identity from the record\'s own parsed fields and '
                    'refuses an undeclared field name at `Q600` first',
                    exercised_by=[DF + 'an_unknown_field_is_refused']),
        'Q659': mao(FOOT_ROUTES + '`ElementShapeMismatch` needs a field derived from a non-record or '
                    'multi-element base, or a view of a non-byte footprint; every bit-field '
                    '`DeriveField` is based on a one-element record slice',
                    exercised_by=[DF + 'a_field_derivation_needs_a_record_base_of_exactly_one_element']),
        'Q662': mao(FOOT_ROUTES + '`CrossAllocationDisjointnessUnsupported` needs a disjointness '
                    'question across two allocations; the bit-field entry is "exactly one object '
                    'declaration", so every question is within one allocation',
                    exercised_by=[DF + 'disjointness_across_two_allocation_identities_is_refused_not_assumed']),
        'Q663': mao(FOOT_ROUTES + '`IncomparableFootprintKinds` needs a memory footprint compared '
                    'with a protocol cell; the bit-field route derives only memory and the socket '
                    'route only descriptors',
                    exercised_by=[DF + 'memory_disjointness_does_not_transfer_to_a_protocol_cell'],
                    absent=[('FootprintEvent::DeriveDescriptorAlias',
                             ['crates/qcore-frontend/src/source_bitfield_concurrency.rs']),
                            ('FootprintEvent::DeclareDescriptorAlias',
                             ['crates/qcore-frontend/src/source_bitfield_concurrency.rs']),
                            ('FootprintEvent::DeriveSlice', ['crates/qcore-core/src/socket_footprint.rs']),
                            ('FootprintEvent::Allocate', ['crates/qcore-core/src/socket_footprint.rs'])]),
        'Q665': mao(FOOT_ROUTES + '`DerivedFootprintMismatch` needs a supplied byte interval; the '
                    'bit-field route supplies none',
                    exercised_by=[DF + 'a_supplied_byte_interval_is_compared_never_believed'],
                    absent=[('declared_bytes: Some', FOOT)]),
        'Q666': mao(FOOT_ROUTES + '`DestroyedAllocation` needs a destroyed allocation; neither '
                    'route destroys one',
                    exercised_by=[DF + 'a_destroyed_allocation_retires_its_handles_and_admits_nothing_further'],
                    absent=[('FootprintEvent::Destroy', FOOT)]),
        'Q667': mao(FOOT_ROUTES + '`UnsupportedFootprintConstruct` is issued for an `Unsupported` '
                    'event, a punned view or an overlapping byte copy; neither route builds any of '
                    'them',
                    exercised_by=[DF + 'unsupported_footprint_constructs_are_refused_not_approximated'],
                    absent=[('FootprintEvent::Unsupported', FOOT), ('FootprintEvent::DeriveView', FOOT),
                            ('FootprintEvent::ByteCopy', FOOT), ('FootprintEvent::ByteFill', FOOT)]),
        'Q702': mao('`verify_dispatch` issues `Q702` only when composition returns `QP012` '
                    '(conflicting assumptions) or `QP013` (conflicting claims, or one obligation '
                    'under two bounds). Through the driver none can arise: `dispatch_scopes` derives '
                    'every task with empty assumptions and the core rejects evidence whose '
                    '`assumptions_used` differs from the request\'s; v2 certificates carry no claims '
                    'and v1 claims must all hold; and an obligation identifier encodes its '
                    'capability, whose obligations all carry one bound '
                    '(`obligation_derivation.rs`). A test registry cannot change any of these',
                    exercised_by=['crates/qcore-verifier-host/src/lib.rs::'
                                  'conflicting_assumptions_make_composition_unknown']),
    })
    for code, test in [('Q670', 'an_unjoined_child_blocks_the_abandonment_of_its_regions_credit'),
                       ('Q671', 'a_parent_cannot_abandon_credit_that_is_out_with_a_child'),
                       ('Q672', 'an_error_cannot_carry_a_lifetime_obligation_out_of_the_scope'),
                       ('Q673', 'the_named_refusals_occupy_the_free_q640_range'),
                       ('Q674', 'a_normal_region_exit_refuses_to_abandon_its_remainder'),
                       ('Q675', 'duties_and_credit_have_no_home_outside_a_region'),
                       ('Q676', 'duties_and_credit_have_no_home_outside_a_region'),
                       ('Q677', 'a_payload_obligation_cannot_be_dropped_at_a_normal_exit')]:
        L[code] = mao('a refusal of the region/task error-credit model '
                      '(`qcore_core::region_task_credit`), which has no caller in any driver-path '
                      'crate: no source route builds a `RegionTaskProgram`',
                      exercised_by=[RT + test],
                      absent=[('region_task_credit', DRIVER), ('check_region_task_program', DRIVER)])
    L['Q621'] = secondary('`MutexAuthorityNotConserved` from source needs a growth by a task that is '
                          'not the generation\'s creator (a child task). The refused growth leaves '
                          'the child\'s section open, so the same trace also refuses its close and '
                          'unlock at `Q613`, which sorts first; no source input makes `Q621` the '
                          'primary diagnostic. The other sites (creation with partial authority, a '
                          'non-creator destruction, an overcommitted initial share) are unreachable: '
                          'the root holds every share in full and destroys every generation itself',
                          ['Q613-a-child-grows-a-generation-it-did-not-create'])
    for code, why in [('Q651', 'an allocation whose record contract was refused'),
                      ('Q655', 'a handle derived from that refused allocation'),
                      ('Q656', 'the record whose contract `Q657` refused')]:
        L[code] = secondary(f'pinned after `Q657` in the same vector: {why}. The bit-field route '
                            'builds every allocation from a declared record and every handle from '
                            'its own allocation, so this refusal follows only a refused layout '
                            'contract, and the layout refusal is always first', [Q657])
    for c in new:
        if c['code'] in L:
            assert L.pop(c['code'])['class'] == 'open'
    opens = [c for c, e in L.items() if e['class'] == 'open']
    assert not opens, opens
    m.setdefault('route_code_pairs', [])
    G.write_text(json.dumps(m, indent=1, ensure_ascii=False) + '\n')
    print('cases', len(m['cases']), 'classes',
          {k: sum(1 for e in L.values() if e['class'] == k) for k in ('backstop', 'model-api-only', 'secondary', 'open')})


def fill(actual_path):
    """Second step: pin the seven new cases from the driver's observed output
    and write the pair census. Existing cases must already reproduce; their
    observed vectors are compared, never copied."""
    m = json.loads(G.read_text())
    observed = {o['id']: o for o in json.loads(pathlib.Path(actual_path).read_text())}
    new_ids = {c['id'] for c in new}
    for c in m['cases']:
        seen = observed[c['id']]
        if c['id'] in new_ids:
            c['expected'] = seen['outcome']
            c['route'] = seen['route']
        else:
            assert c['expected'] == seen['outcome'] and c['route'] == seen['route'], c['id']
    m['route_code_pairs'] = sorted({f"{o['route'] or '(none)'} :: {d['code']}"
                                    for o in observed.values() for d in o['outcome']})
    G.write_text(json.dumps(m, indent=1, ensure_ascii=False) + '\n')
    print('pairs', len(m['route_code_pairs']))


if __name__ == '__main__':
    if sys.argv[1:2] == ['fill']:
        fill(sys.argv[2])
    else:
        apply()
