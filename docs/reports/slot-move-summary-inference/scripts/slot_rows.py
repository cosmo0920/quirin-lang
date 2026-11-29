#!/usr/bin/env python3
"""slot_rows.py REPORT [FILE-SUBSTRING...] -- SLOT-MOVE-SUMMARY-INFERENCE:
every row of one opt-in `current` report in the named units (default: the
units calling a declared slot mover) with its status, its slot-mover leaves
and its count of other leaves (with the first few other leaf texts)."""
import json
import re
import sys

MOVER = re.compile(r'\b(cfl_sds_cat_safe|cfl_sds_printf|sds_cat_safe)\b|slot-move')


def text(diag):
    k = diag.get('kind', diag)
    t = k.get('Unsupported', {}).get('description') if isinstance(k, dict) else None
    return t or json.dumps(k)[:160]


def main():
    data = json.load(open(sys.argv[1]))
    subs = sys.argv[2:] or ['cmt_encode', 'ctr_encode_text', 'cprof_encode_text', 'flb_http_client',
                            'flb_http_server_http1', 'opentelemetry_prot', 'in_blob/blob', 'azure_blob_blockblob',
                            'cmt_decode_msgpack']
    for u in data['units']:
        name = u.get('file') or u.get('source') or u.get('path') or ''
        if not any(s in name for s in subs):
            continue
        for f in u.get('functions', []):
            diags = f.get('diagnostics', [])
            slot = [d for d in diags if MOVER.search(json.dumps(d))]
            other = [text(d) for d in diags if not MOVER.search(json.dumps(d))]
            print(f"{name.split('fluent-bit-clang-source/')[-1]}\t{f['function']}\t{f.get('status')}\t"
                  f"slot={len(slot)}\tother={len(other)}\t{' | '.join(o[:90] for o in other[:2])}")


if __name__ == '__main__':
    main()
