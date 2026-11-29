#!/usr/bin/env python3
"""Raw scan: string literals in non-test Rust sources naming a C symbol."""
import json
import re
import sys
from pathlib import Path

ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path('.')

def universe():
    names = set()
    for qv in sorted(ROOT.glob('providers/*/contracts/**/*.qv')):
        for m in re.finditer(r'extern\s+fn\s+([A-Za-z_]\w*)', qv.read_text(errors='replace')):
            names.add(m.group(1))
    for line in (ROOT / 'providers/quirin-provider-libc/libc-names.txt').read_text().splitlines():
        line = line.strip()
        if line and not line.startswith('#'):
            names.add(line.split()[0])
    return names

BUILTIN = re.compile(r'^(__builtin_\w+|__sync_\w+|__atomic_\w+|__c11_atomic_\w+)$')
STR = re.compile(r'(?<![A-Za-z0-9_#])b?"((?:[^"\\\n]|\\.)*)"')

def strip_test_blocks(text):
    out, lines = [], text.split('\n')
    skip_depth = None
    pending = False
    for ln in lines:
        if skip_depth is not None:
            skip_depth += ln.count('{') - ln.count('}')
            out.append('')
            if skip_depth <= 0:
                skip_depth = None
            continue
        s = ln.strip()
        if s.startswith('#[cfg(test)]'):
            pending = True
            out.append('')
            continue
        if pending:
            pending = False
            if re.match(r'(pub(\(crate\))?\s+)?mod\s+\w+\s*\{', s) or re.match(r'(pub(\(crate\))?\s+)?fn\s', s):
                skip_depth = ln.count('{') - ln.count('}')
                out.append('')
                if skip_depth <= 0 and '{' in ln:
                    skip_depth = None
                continue
        out.append(ln)
    return out

def main():
    names = universe()
    rows = []
    for rs in sorted(ROOT.glob('crates/*/src/**/*.rs')):
        rel = rs.relative_to(ROOT).as_posix()
        for no, ln in enumerate(strip_test_blocks(rs.read_text(errors='replace')), 1):
            code = '' if ln.strip().startswith('//') else ln
            for m in STR.finditer(code):
                s = m.group(1)
                if s in names or BUILTIN.match(s):
                    rows.append((rel, no, s))
    json.dump(rows, sys.stdout)

main()
