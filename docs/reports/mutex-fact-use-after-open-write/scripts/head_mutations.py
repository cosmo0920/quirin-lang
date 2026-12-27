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
"""Mutation check for FUNCTION-NAME-TAIL-IS-DISCARDED, through the harness of mutations.py.

Usage (repository root, toolchain on PATH): python3 head_mutations.py [NAME...]
"""

import sys

import mutations

FRONT = "crates/qcore-frontend/src/frontend.rs"
HEAD = "proof/QCore/DeclarationHead.lean"
ROW = "            DeclarationKind::{} => (Symbol::{}, {}),\n"
mutations.TESTS = [["-p", "qcore-compiler", "--test", "declaration_head", "--test", "function_tail"]]
mutations.MODULES = ["QCore.Vectors.DeclarationHeadVectors"]
mutations.MUTATIONS = [
    ("function_head_is_searched_for", "rust",
     [(FRONT, "            DeclarationKind::Function | DeclarationKind::ExternFunction => {\n"
       "                (Symbol::LeftParen, \"`(`\", \"function\")\n            }\n", ""),
      (FRONT, "        self.declaration_head(DeclarationKind::Function, start + words)?;\n"
       "        Ok(start + words + 1)\n",
       "        self.find_symbol(start + words, Symbol::LeftParen)\n")]),
    ("extern_functions_are_not_checked", "rust",
     [(FRONT, "            DeclarationKind::Function | DeclarationKind::ExternFunction => {\n",
       "            DeclarationKind::Function => {\n"),
      (FRONT, "        self.declaration_head(DeclarationKind::Function, start + words)?;\n"
       "        Ok(start + words + 1)\n",
       "        self.find_symbol(start + words, Symbol::LeftParen)\n")]),
    ("one_token_is_skipped", "rust",
     [(FRONT, "        if self.symbol(name + 1, symbol) {\n            Ok(())\n",
       "        if self.symbol(name + 1, symbol) || self.symbol(name + 2, symbol) {\n"
       "            Ok(())\n")]),
    ("refusal_points_at_the_name", "rust",
     [(FRONT, "            Err(self.error(\n                name + 1,\n                format!(\"expected"
       " {spelled}", "            Err(self.error(\n                name,\n                format!("
       "\"expected {spelled}")]),
    *((f"{name}_head_is_not_checked", "rust", [(FRONT, ROW.format(kind, symbol, text), "")])
      for name, kind, symbol, text in (
          ("error", "ErrorType", "LeftBrace", '"`{`", "error type"'),
          ("resource", "ResourceType", "LeftBrace", '"`{`", "resource type"'),
          ("scope", "VerifierScope", "LeftBrace", '"`{`", "verifier scope"'),
          ("alias", "TypeAlias", "Equal", '"`=` or `{`", "type"'),
          ("constant", "Constant", "Colon", '"`:`", "constant"'))),
    ("lean_function_name_may_be_followed_by_other", "lean",
     [(HEAD, "  | .function, .paren => true\n",
       "  | .function, .paren | .function, .other => true\n")]),
    ("lean_stray_token_is_skipped", "lean",
     [(HEAD, "  | [.name] => .refused 1\n",
       "  | [.name] => .refused 1\n  | .other :: rest => reading kind rest\n")]),
    ("lean_refusal_points_at_the_name", "lean",
     [(HEAD, "then .opened 1 else .refused 1", "then .opened 1 else .refused 0")]),
]

if __name__ == "__main__":
    sys.exit(mutations.main())
