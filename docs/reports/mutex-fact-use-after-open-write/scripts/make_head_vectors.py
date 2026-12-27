#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
"""Write crates/qcore-frontend/tests/vectors/declaration_head.vectors.json.

Every list of at most two items after a declaration's words, for each kind, and
every list of a name, one more item and the kind's opening token. The expected
value is computed here from the accepted prefix; Lean decides every row. Run from
the repository root, then `python3 scripts/gen_lean_roots.py` and
`python3 scripts/gen_decision_vectors.py`.
"""

import json
from itertools import product
from pathlib import Path

PATH = Path("crates/qcore-frontend/tests/vectors/declaration_head.vectors.json")
ITEMS = ["name", "paren", "brace", "equals", "colon", "other"]
OPENS = {"function": ["paren"], "type": ["equals", "brace"], "constant": ["colon"],
         "error": ["brace"], "resource": ["brace"], "scope": ["brace"]}


def heads(kind):
    rows = [list(row) for size in range(3) for row in product(ITEMS, repeat=size)]
    rows += [["name", item, opener] for item in ITEMS for opener in OPENS[kind]
             if item not in OPENS[kind]]
    return rows


def reading(kind, items):
    shared = 0
    for item, allowed in zip(items, (["name"], OPENS[kind])):
        if item not in allowed:
            break
        shared += 1
    return {"ctor": "opened", "args": [1]} if shared == 2 else \
        {"ctor": "refused", "args": [shared]}


tables = [{"name": kind, "lean_fn": "reading", "call_style": "args", "lean_output_type": "Reading",
           "fields": [{"name": "kind", "lean_kind": "enum", "lean_type": "Kind"},
                      {"name": "items", "lean_kind": "list_enum", "lean_type": "List Item"}],
           "output_kind": "ctor", "output_ctor_arities": {"refused": 1, "opened": 1},
           "expected_count": len(heads(kind)),
           "vectors": [{"id": "_".join([kind, *items]) if items else f"{kind}_nothing",
                        "input": {"kind": kind, "items": items},
                        "expected": reading(kind, items)} for items in heads(kind)]}
          for kind in OPENS]
out = ["{", '  "schema_version": 1,', '  "module": "declaration_head",',
       '  "lean_module": "QCore.DeclarationHead",', '  "lean_audit": "AuditDeclarationHead.lean",',
       '  "tables": [']
for at, table in enumerate(tables):
    rows = table.pop("vectors")
    out.append(f"    {json.dumps(table)[:-1]}, \"vectors\": [")
    out += [f"      {json.dumps(row)}{',' if n + 1 < len(rows) else ''}"
            for n, row in enumerate(rows)]
    out.append("    ]}" + ("," if at + 1 < len(tables) else ""))
PATH.write_text("\n".join([*out, "  ]", "}", ""]))
rows = [row for kind in OPENS for row in heads(kind)]
print(f"{len(rows)} rows, {sum(reading(k, r)['ctor'] == 'opened' for k in OPENS for r in heads(k))}"
      " opened")
