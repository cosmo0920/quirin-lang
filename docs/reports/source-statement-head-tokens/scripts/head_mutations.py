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
"""Mutation check for SOURCE-STATEMENT-HEAD-TOKENS-UNREAD, through the harness of
mutex-fact-use-after-open-write/scripts/mutations.py: one mutation or more for each
reader of a statement head, and for the Lean table.

Usage (repository root, toolchain on PATH): python3 head_mutations.py [NAME...]
"""

import sys
from pathlib import Path

REPORTS = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPORTS / "mutex-fact-use-after-open-write/scripts"))

import mutations  # noqa: E402

SRC = "crates/qcore-frontend/src/"
FRONT, BODY = SRC + "frontend.rs", SRC + "declaration_body.rs"
DRIVER = "crates/qcore-verification/src/driver.rs"
SUMMARY = "crates/qcore-verification/src/driver/loop_summary.rs"
MODEL = "proof/QCore/DeclarationBody.lean"
mutations.TESTS = [["-p", "qcore-compiler", "--test", "declaration_body"],
                   ["-p", "qcore-compiler", "--test", "statement_heads"]]
mutations.MODULES = ["QCore.Vectors.DeclarationBodyVectors"]


def searched(form, first):
    """The head is skipped up to its first block, as the routes read it."""
    return (f"{form.lower()}_head_is_not_read", "rust",
            [(FRONT, f"self.head(declaration_body::{form}, start + {first})?",
              f"self.head_block(start + {first}, limit)?")])


def ignored(name, path, before, call):
    """A route does not refuse what the parser read and the statement drops."""
    return (f"{name}_is_not_refused", "rust",
            [(path, before + call, before + call.replace("{", "&& false {"))])


CLAUSE = "if let Some(clause) = source.scope_clause({}) {{"
PATH = "if let Some(path) = source.released_path({}) {{"
WHOLE = "self.whole_binding({})?;\n                    "

mutations.MUTATIONS = [
    searched("LOOP", 1), searched("BODY", 1), searched("SCOPE", 2), searched("LOCK", 2),
    searched("REGION", 2),
    *((f"{form.lower()}_statement_is_not_read", "rust",
       [(FRONT, f'            ("{form.lower()}", declaration_body::{form}),\n', "")])
      for form in ("DROP", "MOVE", "DISCHARGE")),
    ("a_statement_may_begin_with_any_token", "rust",
     [(FRONT, "        self.simple_form(declaration_body::STATEMENT, start, limit)?;\n", "")]),
    ("a_later_block_may_be_the_body", "rust",
     [(FRONT, "            if self.symbol(cursor, Symbol::LeftBrace) {\n                return Ok(cursor);\n",
       "            if self.symbol(cursor, Symbol::LeftBrace)\n"
       "                && !(self.close(cursor)? + 2 < limit\n"
       "                    && self.symbol(self.close(cursor)? + 2, Symbol::LeftBrace))\n"
       "            {\n                return Ok(cursor);\n")]),
    ignored("the_mutex_entry_clause", SRC + "source_mutex.rs", "    ",
            CLAUSE.format("scope_statement.span")),
    ignored("the_mutex_drop_path", SRC + "source_mutex.rs", "", PATH.format("span")),
    ignored("the_task_mutex_scope_clause", SRC + "source_task_mutex.rs", "",
            CLAUSE.format("span")),
    ignored("the_epoch_worker_clause", SRC + "source_epoch.rs", "", CLAUSE.format("span")),
    ignored("the_epoch_row_clause", SRC + "source_epoch_tasks.rs", "", CLAUSE.format("span")),
    ignored("the_composed_region_drop_path", SRC + "source_epoch_tasks.rs", "",
            PATH.format("body_statement.span")),
    ignored("the_writing_scope_clause", SRC + "source_bitfield_concurrency.rs", "",
            CLAUSE.format("statement.span")),
    ("the_writing_statements_are_not_read", "rust",
     [(SRC + "source_bitfield_concurrency.rs",
       "                source\n                    .read_task_local(statement.span, expression.span)\n"
       "                    .map_err(|(span, message)| diagnostic(span, message))?;\n", "")]),
    ("the_task_mutex_spawn_is_not_read", "rust",
     [(SRC + "source_task_mutex.rs",
       "    source\n        .read_task_local(span, expression.span)\n"
       "        .map_err(|(span, message)| failure(span, message))?;\n", "")]),
    ("a_child_scope_refusal_points_at_the_statement", "rust",
     [(SRC + "source_mutex.rs", "header.get(extra).map_or(span, |token| token.span)", "span")]),
    *((f"the_sequential_{name}_path_is_not_refused", "rust",
       [(path, before + WHOLE.format(span) + after, before + after)])
      for name, path, before, span, after in (
          ("drop", DRIVER, "StatementKind::Drop { place: Some(place) } => {\n                    ",
           "statement.span", "let resource"),
          ("move", DRIVER, "StatementKind::Move { place: Some(place) } => {\n                    ",
           "statement.span", "let resource"),
          ("region_drop", DRIVER, "", "body_statement.span", "let Some(index)"),
          ("summary_drop", SUMMARY, "", "span", "let local"))),
    ("an_epoch_clause_may_be_repeated", "rust",
     [(BODY, "(W::ScopeClause, I::Epoch) => Take(vec![]),",
       "(W::ScopeClause, I::Epoch) => Take(vec![W::ScopeClause]),")]),
    ("a_task_expression_may_be_missing", "rust",
     [(BODY, "    Want::One(Item::Equals),\n    Want::One(Item::Task),\n",
       "    Want::One(Item::Equals),\n")]),
    ("lean_two_bodies_are_read", "lean",
     [(MODEL, "  | .block => [.one .body]\n", "  | .block => [.one .body, .one .body]\n")]),
    ("lean_loop_bound_is_any_item", "lean",
     [(MODEL, "  | .bound, item => nameStep item []\n", "  | .bound, _ => .take []\n")]),
    ("lean_scope_words_read_a_body", "lean",
     [(MODEL, "  | .scopeWords, .integer => .take [.scopeWords]\n",
       "  | .scopeWords, .integer | .scopeWords, .body => .take [.scopeWords]\n")]),
    ("lean_path_needs_no_name", "lean",
     [(MODEL, "  | .path, .dot => .take [.name, .path]\n", "  | .path, .dot => .take [.path]\n")]),
    ("lean_statement_may_be_an_integer", "lean",
     [(MODEL, "  | .statement, item => nameStep item []\n",
       "  | .statement, .integer => .take []\n  | .statement, item => nameStep item []\n")]),
    ("lean_task_is_optional", "lean",
     [(MODEL, "[.name, .one .equals, .one .task, .one .semicolon]",
       "[.name, .one .equals, .one .semicolon]")]),
]

if __name__ == "__main__":
    sys.exit(mutations.main())
