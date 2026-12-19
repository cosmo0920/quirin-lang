"""Card CONF-06 controls: every new check of compiler/tests/diagnostic_goldens.rs
is mutated once through the manifest, and the suite must reject each mutation.
Run from the worktree root after the test binary is built; each mutation
rewrites goldens.json, runs the suite, and restores the bytes (asserted)."""
import json
import pathlib
import subprocess

W = pathlib.Path('.')
G = W / 'compiler/tests/fixtures/diagnostic_goldens/goldens.json'
OUT = W / 'docs/reports/conf-06-conf-diagnostic-goldens-open-codes/mutations'


def run(tag):
    r = subprocess.run(['cargo', 'test', '-q', '-p', 'qcore-compiler', '--test', 'diagnostic_goldens'],
                       capture_output=True, text=True)
    lines = [l for l in (r.stdout + r.stderr).splitlines() if not l.startswith('warning[legacy-source-extension]')]
    (OUT / f'{tag}.log').write_text('\n'.join(lines) + f'\nexit {r.returncode}\n')
    return r.returncode


def mutate(fn, tag):
    original = G.read_bytes()
    try:
        m = json.loads(original)
        fn(m)
        G.write_text(json.dumps(m, indent=1, ensure_ascii=False) + '\n')
        rc = run(tag)
    finally:
        G.write_bytes(original)
    assert G.read_bytes() == original
    print(tag, 'exit', rc, 'REJECTED' if rc != 0 else 'ACCEPTED')


def case(m, prefix):
    return next(c for c in m['cases'] if c['id'].startswith(prefix))


L = lambda m: m['not_golden']
mutate(lambda m: L(m).__setitem__('Q651', {'class': 'model-api-only', 'reason': 'x',
                                           'exercised_by': L(m)['Q652']['exercised_by']}),
       'm1-reached-code-claimed-unreachable')
mutate(lambda m: L(m)['Q670']['absent'][0].__setitem__('token', 'fn '), 'm2-absent-token-present')
mutate(lambda m: L(m)['Q623'].__setitem__('exercised_by', [
    'crates/qcore-core/tests/unit/mutex_invariant.rs::no_such_model_test']), 'm3-missing-model-test')
mutate(lambda m: L(m)['Q307'].__setitem__('exercised_by', [
    'crates/qcore-core/tests/unit/error_region.rs::open_catch']), 'm4-helper-not-a-test')
mutate(lambda m: L(m)['Q621'].__setitem__('cases', [
    'Q610-a-guard-reads-a-footprint-its-mutex-does-not-protect']), 'm5-secondary-case-lacks-code')
mutate(lambda m: m['route_code_pairs'].remove('source.mutex.guard.v1 :: Q621'), 'm6-pair-dropped')
mutate(lambda m: m['route_code_pairs'].append('source.mutex.guard.v1 :: Q618'), 'm7-pair-added')
mutate(lambda m: case(m, 'Q703-')['options'].pop('registry'), 'm8-registry-dropped')
mutate(lambda m: case(m, 'Q703-')['options'].__setitem__('registry', 'no-such-registry'),
       'm9-unknown-registry')
mutate(lambda m: L(m)['Q627'].__setitem__('exercised_by', []), 'm10-model-api-only-without-witness')
mutate(lambda m: L(m)['Q001']['absent'][0].__setitem__('paths', ['crates/qcore-verification/src/no_such.rs']),
       'm11-absent-path-names-nothing')
mutate(lambda m: L(m)['Q031'].__setitem__('exercised_by', L(m)['Q652']['exercised_by']),
       'm12-backstop-names-a-model-test')
mutate(lambda m: L(m).__setitem__('Q660', {'class': 'open', 'reason': 'x'}), 'm13-golden-and-exempt')
