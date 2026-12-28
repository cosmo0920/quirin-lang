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
"""Mutation check for SOURCE-DECLARATION-BODY-TOKENS-UNREAD, through the harness of
mutex-fact-use-after-open-write/scripts/mutations.py.

Usage (repository root, toolchain on PATH): python3 body_mutations.py [NAME...]
"""

import sys
from pathlib import Path

REPORTS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPORTS / "mutex-fact-use-after-open-write/scripts"))

import mutations  # noqa: E402

FRONT = "crates/qcore-frontend/src/frontend.rs"
BODY = "crates/qcore-frontend/src/declaration_body.rs"
MODEL = "proof/QCore/DeclarationBody.lean"
mutations.TESTS = [["-p", "qcore-compiler", "--test", "declaration_body"]]
mutations.MODULES = ["QCore.Vectors.DeclarationBodyVectors"]
mutations.MUTATIONS = [
    *((f"{name}_is_not_read", "rust", [(FRONT, f"            DeclarationKind::{kind} => "
                                        f"Some(declaration_body::{form}),\n", "")])
      for name, kind, form in (("alias", "TypeAlias", "ALIAS"),
                               ("constant", "Constant", "CONSTANT"))),
    *((f"{name}_body_is_not_read", "rust",
       [(FRONT, f"            DeclarationKind::{kind} => Some(declaration_body::{form}),\n", ""),
        (FRONT, "                DeclarationKind::Record\n",
         f"                DeclarationKind::Record | DeclarationKind::{kind}\n")])
      for name, kind, form in (("error", "ErrorType", "ERROR"),
                               ("resource", "ResourceType", "RESOURCE"))),
    ("extern_clauses_are_not_read", "rust",
     [(FRONT, "                DeclarationKind::ExternFunction => (self.extern_end(start)?, None),\n",
       "")]),
    ("condition_is_searched_for", "rust",
     [(FRONT, "self.form(declaration_body::CONDITION, start + 1)? - 1;",
       "self.find_symbol(start, Symbol::LeftParen)?;")]),
    ("refused_item_is_skipped", "rust",
     [(BODY, "Step::Refuse => return Err(refuse(cursor, refusal(want, found))),",
       "Step::Refuse => {\n                wanted.push(want);\n"
       "                cursor = next;\n            }")]),
    ("empty_parameter_is_read", "rust",
     [(BODY, "(W::Parameters, I::Word) => Take(vec![W::ParametersEnd]),",
       "(W::Parameters, I::Word) => Take(vec![W::ParametersEnd]),\n"
       "        (W::Parameters, I::Comma) => Take(vec![W::Parameters]),")]),
    ("member_may_be_repeated", "rust",
     [(BODY, "(W::Members(seen), I::Member(member)) if !seen.has(member) =>",
       "(W::Members(seen), I::Member(member)) =>")]),
    ("required_member_may_be_missing", "rust",
     [(BODY, "I::RightBrace) if seen.missing().is_none() =>", "I::RightBrace) =>")]),
    ("clause_may_be_repeated", "rust",
     [(BODY, "            W::Clauses {\n                effects: false,\n                contract,\n"
       "            },\n", "            W::Clauses {\n                effects: true,\n"
       "                contract,\n            },\n")]),
    ("contract_block_is_optional", "rust",
     [(BODY, "            W::One(I::Block),\n", "")]),
    ("lean_other_begins_a_type", "lean",
     [(MODEL, "  | .bang | .quant => .take rest\n", "  | .bang | .quant | .other => .take rest\n")]),
    ("lean_member_may_be_repeated", "lean",
     [(MODEL, "      if member ∈ seen then .refuse\n", "      if member ∈ ([] : List Member) then .refuse\n")]),
    ("lean_required_member_may_be_missing", "lean",
     [(MODEL, "seen.contains .repr && seen.contains .footprint", "seen.contains .footprint")]),
    ("lean_clause_may_be_repeated", "lean",
     [(MODEL, ".effects, .clauses false contract]", ".effects, .clauses true contract]")]),
    ("lean_optional_part_swallows_the_item", "lean",
     [(MODEL, "  | .noexcept, _ => .skip\n", "  | .noexcept, _ => .take []\n")]),
    ("lean_empty_parameter_is_read", "lean",
     [(MODEL, "  | .parameters, .word => .take [.parametersEnd]\n",
       "  | .parameters, .word => .take [.parametersEnd]\n  | .parameters, .comma => .take [.parameters]\n")]),
]

if __name__ == "__main__":
    sys.exit(mutations.main())
