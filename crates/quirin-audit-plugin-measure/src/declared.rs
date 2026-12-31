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

//! The impact declaration (`--declared PREDICTION.md`) and its check against
//! the measured moves (plan seam A, "Impact declaration").
//!
//! A prediction stays prose for people; the tool reads one fenced block of it,
//! tagged `measure-prediction`:
//!
//! ````text
//! ```measure-prediction
//! route corpus
//! move cJSON_DetachItemFromArray Unknown -> Safe
//! move librdkafka::cJSON.c::cJSON_DeleteItemFromArray Unknown -> Safe
//! delta Safe +2
//! delta Unknown -2
//! route system
//! none
//! ```
//! ````
//!
//! * `route NAME` opens a route's declarations; a measured route the block
//!   does not name predicts no move.
//! * `move SELECTOR BEFORE -> AFTER`: a function row selected by `function`,
//!   `file::function` or `library::file::function` changes status. `*` is any
//!   status; `absent` is a row that does not exist on that side.
//! * `delta STATUS ±N`: the route's total of rows with that status moves by
//!   exactly N (re-derived from both runs, never from the declared moves).
//! * `none`: the route predicts no move.
//! * blank lines and lines starting with `#` are ignored.
//!
//! Every measured move no declaration covers is **unpredicted**; every
//! declared move no measured move matches is **missing**; both are named in
//! the record, row by row. A missing block, an unknown directive or a
//! malformed line refuses the check (fail-closed), never an empty prediction.
//!
//! ## Multiple blocks (revisions and post-landing records)
//!
//! A document with a single unqualified ```` ```measure-prediction ```` block
//! is read as the active declaration. Multiple `measure-prediction` blocks are
//! accepted **only** when every block's role is explicitly marked without
//! ambiguity via a single qualifier on the opening fence:
//!
//! * ```` ```measure-prediction ```` — the initial (primary) prediction block.
//! * ```` ```measure-prediction revision ```` or
//!   ```` ```measure-prediction revision=<id> ```` — an explicit revision that
//!   supersedes the preceding active prediction.
//! * ```` ```measure-prediction record ```` or
//!   ```` ```measure-prediction for-the-record ```` — a post-landing or
//!   historical record block; syntax-checked, never selected as active.
//! * ```` ```measure-prediction superseded ```` — an explicitly superseded
//!   predecessor block; must appear before the active prediction.
//!
//! Unmarked duplicate blocks, unknown qualifiers, out-of-order blocks (such as
//! a `revision` before any predecessor or after a `record` block), or a
//! document with no active block are all refused fail-closed.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

/// The fence tag.
pub const TAG: &str = "measure-prediction";

/// The role of a fenced `measure-prediction` block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlockKind {
    /// Unqualified ```` ```measure-prediction ````.
    Initial,
    /// ```` ```measure-prediction revision ```` or `revision=<id>`.
    Revision,
    /// ```` ```measure-prediction record ```` or `for-the-record`.
    Record,
    /// ```` ```measure-prediction superseded ````.
    Superseded,
}

struct Block<'a> {
    open_line: usize,
    kind: BlockKind,
    lines: Vec<(usize, &'a str)>,
}

fn parse_fence_kind(info: &str, line: usize) -> Result<Option<BlockKind>, String> {
    let mut parts = info.split_whitespace();
    let Some(tag) = parts.next() else {
        return Ok(None);
    };
    if tag != TAG {
        return Ok(None);
    }
    let qualifier = parts.next();
    if parts.next().is_some() {
        return Err(format!(
            "line {line}: unexpected extra tokens on `{TAG}` fence: `{info}`"
        ));
    }
    match qualifier {
        None => Ok(Some(BlockKind::Initial)),
        Some("revision") => Ok(Some(BlockKind::Revision)),
        Some(q) if q.starts_with("revision=") => {
            if q.len() == "revision=".len() {
                return Err(format!(
                    "line {line}: empty revision identifier on `{TAG}` fence: `{info}`"
                ));
            }
            Ok(Some(BlockKind::Revision))
        }
        Some("record" | "for-the-record") => Ok(Some(BlockKind::Record)),
        Some("superseded") => Ok(Some(BlockKind::Superseded)),
        Some(other) => Err(format!(
            "line {line}: unknown `{TAG}` block qualifier `{other}` \
             (expected `revision`, `revision=<id>`, `record`, `for-the-record`, or `superseded`)"
        )),
    }
}

/// Select the index of the single active block, refusing any ambiguous,
/// unmarked-duplicate, or out-of-order block sequence fail-closed.
fn select_active_block(blocks: &[Block<'_>]) -> Result<usize, String> {
    #[derive(Clone, Copy)]
    enum State {
        Start,
        SawSuperseded,
        Active(usize),
        AfterRecord(usize),
    }

    let mut state = State::Start;
    for (index, block) in blocks.iter().enumerate() {
        let line = block.open_line;
        state = match (state, block.kind) {
            (State::Start, BlockKind::Initial) => State::Active(index),
            (State::Start, BlockKind::Superseded) => State::SawSuperseded,
            (State::Start, BlockKind::Revision) => {
                return Err(format!(
                    "line {line}: `{TAG} revision` cannot be the first `{TAG}` block"
                ));
            }
            (State::Start | State::SawSuperseded, BlockKind::Record) => {
                return Err(format!(
                    "line {line}: `{TAG} record` cannot appear before an active `{TAG}` block"
                ));
            }
            (State::SawSuperseded, BlockKind::Superseded) => State::SawSuperseded,
            (State::SawSuperseded, BlockKind::Initial | BlockKind::Revision) => {
                State::Active(index)
            }
            (State::Active(_), BlockKind::Revision) => State::Active(index),
            (State::Active(active), BlockKind::Record) => State::AfterRecord(active),
            (State::Active(_) | State::AfterRecord(_), BlockKind::Initial) => {
                return Err(format!(
                    "line {line}: {} `{TAG}` blocks; unmarked duplicate block \
                     (mark subsequent blocks as `revision` or `record`)",
                    blocks.len()
                ));
            }
            (State::Active(_) | State::AfterRecord(_), BlockKind::Superseded) => {
                return Err(format!(
                    "line {line}: `{TAG} superseded` cannot follow an active `{TAG}` block"
                ));
            }
            (State::AfterRecord(active), BlockKind::Record) => State::AfterRecord(active),
            (State::AfterRecord(_), BlockKind::Revision) => {
                return Err(format!(
                    "line {line}: `{TAG} revision` cannot follow a `{TAG} record` block"
                ));
            }
        };
    }

    match state {
        State::Start => Err(format!("no fenced `{TAG}` block")),
        State::SawSuperseded => Err(format!(
            "every `{TAG}` block is marked `superseded`; no active prediction block"
        )),
        State::Active(active) | State::AfterRecord(active) => Ok(active),
    }
}

fn parse_block(lines: &[(usize, &str)]) -> Result<Declaration, String> {
    let mut declaration = Declaration::new();
    let mut route: Option<String> = None;
    let mut current_property: Option<String> = None;
    let mut seen_properties: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for &(number, line) in lines {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let fail = |why: &str| format!("line {number}: {why}: `{line}`");
        match words.as_slice() {
            ["route", name] => {
                if declaration.contains_key(*name) {
                    return Err(fail("route declared twice"));
                }
                declaration.insert((*name).to_owned(), DeclaredRoute::default());
                seen_properties.insert((*name).to_owned(), BTreeSet::new());
                route = Some((*name).to_owned());
                current_property = None;
            }
            ["property", prop] => {
                let name = route
                    .as_ref()
                    .ok_or_else(|| fail("no `route` line before"))?;
                let seen = seen_properties.get_mut(name).expect("opened above");
                if !seen.insert((*prop).to_owned()) {
                    return Err(fail("property declared twice"));
                }
                if *prop == crate::rows::PROPERTY {
                    let entry = declaration.get(name).expect("opened above");
                    if !entry.moves.is_empty() || !entry.deltas.is_empty() || entry.none {
                        return Err(fail("property declared twice"));
                    }
                    current_property = None;
                } else {
                    let entry = declaration.get_mut(name).expect("opened above");
                    entry
                        .properties
                        .insert((*prop).to_owned(), DeclaredProperty::default());
                    current_property = Some((*prop).to_owned());
                }
            }
            [directive, ..] => {
                let name = route
                    .as_ref()
                    .ok_or_else(|| fail("no `route` line before"))?;
                let entry = declaration.get_mut(name).expect("opened above");
                let (moves, deltas, none) = match &current_property {
                    None => (&mut entry.moves, &mut entry.deltas, &mut entry.none),
                    Some(prop) => {
                        let sub = entry.properties.get_mut(prop).expect("opened above");
                        (&mut sub.moves, &mut sub.deltas, &mut sub.none)
                    }
                };
                match (*directive, &words[1..]) {
                    ("move", [selector, before, "->", after]) => {
                        moves.push(DeclaredMove {
                            line: number,
                            selector: (*selector).to_owned(),
                            before: (*before).to_owned(),
                            after: (*after).to_owned(),
                        });
                    }
                    ("delta", [status, amount]) => {
                        let value: i64 = amount
                            .strip_prefix('+')
                            .unwrap_or(amount)
                            .parse()
                            .map_err(|_| fail("a delta needs a signed integer"))?;
                        if deltas.insert((*status).to_owned(), value).is_some() {
                            return Err(fail("delta declared twice"));
                        }
                    }
                    ("none", []) => *none = true,
                    _ => return Err(fail("unknown or malformed directive")),
                }
                if *none && !moves.is_empty() {
                    return Err(fail("`none` beside a `move`"));
                }
            }
            [] => {}
        }
    }
    Ok(declaration)
}

/// One declared move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredMove {
    pub line: usize,
    pub selector: String,
    pub before: String,
    pub after: String,
}

/// A secondary property's declarations within a route.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeclaredProperty {
    pub moves: Vec<DeclaredMove>,
    pub deltas: BTreeMap<String, i64>,
    pub none: bool,
}

/// A route's declarations.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeclaredRoute {
    pub moves: Vec<DeclaredMove>,
    pub deltas: BTreeMap<String, i64>,
    pub none: bool,
    /// Declarations scoped to secondary published properties (e.g.
    /// `c.null.deref.v1`).
    pub properties: BTreeMap<String, DeclaredProperty>,
}

impl DeclaredRoute {
    /// Declared moves for `property` (`resource-custody.v1` uses the route's
    /// default moves; secondary properties use their explicit `property`
    /// section, never falling back to custody).
    #[must_use]
    pub fn moves_for_property(&self, property: &str) -> &[DeclaredMove] {
        if property == crate::rows::PROPERTY {
            &self.moves
        } else {
            self.properties
                .get(property)
                .map_or(&[], |prop| prop.moves.as_slice())
        }
    }

    /// The explicit declaration section for a secondary property, if any.
    #[must_use]
    pub fn property(&self, property: &str) -> Option<&DeclaredProperty> {
        self.properties.get(property)
    }
}

/// The parsed block.
pub type Declaration = BTreeMap<String, DeclaredRoute>;

/// Parse the active `measure-prediction` block of a prediction document.
///
/// # Errors
///
/// No active block, an ambiguous or unmarked duplicate block, an unknown fence
/// qualifier, an unclosed fence, or a malformed line (named with its number).
pub fn parse(text: &str) -> Result<Declaration, String> {
    let mut blocks = Vec::new();
    let mut current: Option<Block<'_>> = None;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let trimmed = line.trim();
        match &mut current {
            None if trimmed.starts_with("```") => {
                let info = trimmed.trim_start_matches('`').trim();
                if let Some(kind) = parse_fence_kind(info, number)? {
                    current = Some(Block {
                        open_line: number,
                        kind,
                        lines: Vec::new(),
                    });
                }
            }
            Some(_) if trimmed.starts_with("```") => {
                if let Some(block) = current.take() {
                    blocks.push(block);
                }
            }
            Some(block) => block.lines.push((number, trimmed)),
            None => {}
        }
    }
    if current.is_some() {
        return Err(format!("the `{TAG}` block is not closed"));
    }
    let active = select_active_block(&blocks)?;
    // Validate every `measure-prediction` block so malformed directives in
    // superseded or record blocks never slip past silently.
    let mut active_declaration = None;
    for (index, block) in blocks.iter().enumerate() {
        let parsed = parse_block(&block.lines)?;
        if index == active {
            active_declaration = Some(parsed);
        }
    }
    Ok(active_declaration.expect("selected active index is in range"))
}

/// Whether a selector names a row.
#[must_use]
pub fn selects(selector: &str, library: &str, file: &str, function: &str) -> bool {
    let parts: Vec<&str> = selector.split("::").collect();
    match parts.as_slice() {
        [name] => *name == function,
        [unit, name] => *name == function && (*unit == file || file.ends_with(&format!("/{unit}"))),
        [lib, unit, name] => *lib == library && *unit == file && *name == function,
        _ => false,
    }
}

fn status_matches(declared: &str, measured: &str) -> bool {
    declared == "*" || declared == measured
}

/// A measured move, as the check reads it.
#[derive(Clone, Debug)]
pub struct MeasuredMove {
    pub key: String,
    pub library: String,
    pub file: String,
    pub function: String,
    pub before: String,
    pub after: String,
}

fn check_moves(
    is_declared: bool,
    declared_moves: &[DeclaredMove],
    declared_deltas: &BTreeMap<String, i64>,
    measured: &[MeasuredMove],
    deltas: &BTreeMap<String, i64>,
) -> Value {
    let mut used = vec![false; declared_moves.len()];
    let mut unpredicted = Vec::new();
    for movement in measured {
        let mut covered = false;
        for (index, declaration) in declared_moves.iter().enumerate() {
            if selects(
                &declaration.selector,
                &movement.library,
                &movement.file,
                &movement.function,
            ) && status_matches(&declaration.before, &movement.before)
                && status_matches(&declaration.after, &movement.after)
            {
                used[index] = true;
                covered = true;
            }
        }
        if !covered {
            unpredicted.push(json!({"row": movement.key, "before": movement.before,
                                    "after": movement.after}));
        }
    }
    let missing: Vec<Value> = declared_moves
        .iter()
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|(declaration, _)| {
            json!({"line": declaration.line, "selector": declaration.selector,
                   "before": declaration.before, "after": declaration.after})
        })
        .collect();
    let delta_mismatches: Vec<Value> = declared_deltas
        .iter()
        .filter(|(status, value)| deltas.get(*status).copied().unwrap_or(0) != **value)
        .map(|(status, value)| {
            json!({"status": status, "declared": value,
                   "measured": deltas.get(status).copied().unwrap_or(0)})
        })
        .collect();
    let matched = unpredicted.is_empty() && missing.is_empty() && delta_mismatches.is_empty();
    json!({
        "declared": is_declared,
        "result": if matched { "match" } else { "mismatch" },
        "unpredicted": unpredicted,
        "missing": missing,
        "delta_mismatches": delta_mismatches,
    })
}

/// Check one route's measured moves and total deltas against its
/// declarations (`None`: the route is not declared, so it predicts no move).
#[must_use]
pub fn check_route(
    declared: Option<&DeclaredRoute>,
    measured: &[MeasuredMove],
    deltas: &BTreeMap<String, i64>,
) -> Value {
    let empty = DeclaredRoute::default();
    let declared_route = declared.unwrap_or(&empty);
    check_moves(
        declared.is_some(),
        &declared_route.moves,
        &declared_route.deltas,
        measured,
        deltas,
    )
}

/// Check one secondary property's measured moves and total deltas against its
/// declarations (`None`: the property is not declared, so it predicts no move).
#[must_use]
pub fn check_property(
    declared: Option<&DeclaredProperty>,
    measured: &[MeasuredMove],
    deltas: &BTreeMap<String, i64>,
) -> Value {
    let empty = DeclaredProperty::default();
    let declared_prop = declared.unwrap_or(&empty);
    check_moves(
        declared.is_some(),
        &declared_prop.moves,
        &declared_prop.deltas,
        measured,
        deltas,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "# Prediction\n\nprose\n\n```measure-prediction\nroute corpus\n\
        move cJSON_DetachItemFromArray Unknown -> Safe\nmove l::cJSON.c::cJSON_Delete * -> Safe\n\
        delta Safe +2\ndelta Unknown -2\n# comment\nroute system\nnone\n```\n";

    fn movement(function: &str, before: &str, after: &str) -> MeasuredMove {
        MeasuredMove {
            key: format!("l::cJSON.c::unit#0::{function}#0"),
            library: "l".into(),
            file: "cJSON.c".into(),
            function: function.into(),
            before: before.into(),
            after: after.into(),
        }
    }

    #[test]
    fn the_block_parses() {
        let declaration = parse(DOC).unwrap();
        assert_eq!(declaration["corpus"].moves.len(), 2);
        assert_eq!(declaration["corpus"].deltas["Unknown"], -2);
        assert!(declaration["system"].none);
    }

    #[test]
    fn malformed_or_missing_blocks_refuse() {
        assert!(parse("no block").unwrap_err().contains("no fenced"));
        assert!(
            parse("```measure-prediction\nmove a b -> c\n```")
                .unwrap_err()
                .contains("no `route`")
        );
        assert!(
            parse("```measure-prediction\nroute a\nmove a b c\n```")
                .unwrap_err()
                .contains("malformed")
        );
        assert!(
            parse("```measure-prediction\nroute a\n")
                .unwrap_err()
                .contains("not closed")
        );
        assert!(parse("```measure-prediction\nroute a\nnone\nmove x A -> B\n```").is_err());
    }

    #[test]
    fn unpredicted_missing_and_delta_mismatches_are_named() {
        let declaration = parse(DOC).unwrap();
        let deltas = BTreeMap::from([("Safe".to_owned(), 2), ("Unknown".to_owned(), -2)]);
        let exact = [
            movement("cJSON_DetachItemFromArray", "Unknown", "Safe"),
            movement("cJSON_Delete", "Unknown", "Safe"),
        ];
        let result = check_route(declaration.get("corpus"), &exact, &deltas);
        assert_eq!(result["result"], "match");
        let extra = [exact[0].clone(), movement("other", "Safe", "Unknown")];
        let result = check_route(declaration.get("corpus"), &extra, &BTreeMap::new());
        assert_eq!(result["result"], "mismatch");
        assert_eq!(
            result["unpredicted"][0]["row"],
            "l::cJSON.c::unit#0::other#0"
        );
        assert_eq!(result["missing"][0]["selector"], "l::cJSON.c::cJSON_Delete");
        assert_eq!(result["delta_mismatches"].as_array().unwrap().len(), 2);
        let undeclared = check_route(None, &exact[..1], &BTreeMap::new());
        assert_eq!(undeclared["declared"], false);
        assert_eq!(undeclared["result"], "mismatch");
    }

    #[test]
    fn selectors_qualify_by_file_and_library() {
        assert!(selects("f", "l", "src/a.c", "f"));
        assert!(selects("a.c::f", "l", "src/a.c", "f"));
        assert!(!selects("b.c::f", "l", "src/a.c", "f"));
        assert!(selects("l::src/a.c::f", "l", "src/a.c", "f"));
        assert!(!selects("m::src/a.c::f", "l", "src/a.c", "f"));
    }

    #[test]
    fn explicit_revision_and_record_blocks_select_active_prediction() {
        let with_revision = "\
# Prediction

```measure-prediction
route corpus
move old_fn Unknown -> Safe
```

## Revision 1

```measure-prediction revision
route corpus
move mid_fn Unknown -> Safe
```

## Revision 2

```measure-prediction revision=2
route corpus
move final_fn Unknown -> Safe
delta Safe +1
```

## Post-landing record

```measure-prediction for-the-record
route corpus
move post_landing_fn Unknown -> Safe
```
";
        let declaration = parse(with_revision).unwrap();
        assert_eq!(declaration["corpus"].moves.len(), 1);
        assert_eq!(declaration["corpus"].moves[0].selector, "final_fn");
        assert_eq!(declaration["corpus"].deltas["Safe"], 1);

        let initial_with_record = "\
```measure-prediction
route corpus
move initial_fn Unknown -> Safe
```

```measure-prediction record
route corpus
move observed_fn Unknown -> Safe
```
";
        let declaration = parse(initial_with_record).unwrap();
        assert_eq!(declaration["corpus"].moves.len(), 1);
        assert_eq!(declaration["corpus"].moves[0].selector, "initial_fn");

        let superseded_then_active = "\
```measure-prediction superseded
route corpus
move stale_fn Unknown -> Safe
```

```measure-prediction revision=r2
route corpus
move active_fn Unknown -> Safe
```
";
        let declaration = parse(superseded_then_active).unwrap();
        assert_eq!(declaration["corpus"].moves.len(), 1);
        assert_eq!(declaration["corpus"].moves[0].selector, "active_fn");

        let superseded_then_unqualified = "\
```measure-prediction superseded
route corpus
move stale_fn Unknown -> Safe
```

```measure-prediction
route corpus
move active_fn Unknown -> Safe
```
";
        let declaration = parse(superseded_then_unqualified).unwrap();
        assert_eq!(declaration["corpus"].moves.len(), 1);
        assert_eq!(declaration["corpus"].moves[0].selector, "active_fn");
    }

    #[test]
    fn ambiguous_unmarked_or_out_of_order_multi_blocks_refuse_fail_closed() {
        // Two unmarked blocks: refused.
        let unmarked_dup = "\
```measure-prediction
route corpus
move f Unknown -> Safe
```

```measure-prediction
route corpus
move g Unknown -> Safe
```
";
        let err = parse(unmarked_dup).unwrap_err();
        assert!(err.contains("unmarked duplicate"), "{err}");

        // Unmarked block after an explicit revision: refused.
        let unmarked_after_rev = "\
```measure-prediction
route corpus
move f Unknown -> Safe
```

```measure-prediction revision
route corpus
move g Unknown -> Safe
```

```measure-prediction
route corpus
move h Unknown -> Safe
```
";
        assert!(
            parse(unmarked_after_rev)
                .unwrap_err()
                .contains("unmarked duplicate")
        );

        // Revision as the first block: refused.
        let rev_first = "```measure-prediction revision\nroute corpus\nnone\n```\n";
        assert!(
            parse(rev_first)
                .unwrap_err()
                .contains("cannot be the first")
        );

        // Record alone or before an active block: refused.
        let record_only = "```measure-prediction record\nroute corpus\nnone\n```\n";
        assert!(
            parse(record_only)
                .unwrap_err()
                .contains("cannot appear before an active")
        );

        // Revision after record: refused.
        let rev_after_record = "\
```measure-prediction
route corpus
none
```

```measure-prediction record
route corpus
none
```

```measure-prediction revision
route corpus
none
```
";
        assert!(
            parse(rev_after_record)
                .unwrap_err()
                .contains("cannot follow a `measure-prediction record`")
        );

        // Superseded after active block: refused.
        let superseded_after_active = "\
```measure-prediction
route corpus
none
```

```measure-prediction superseded
route corpus
none
```
";
        assert!(
            parse(superseded_after_active)
                .unwrap_err()
                .contains("cannot follow an active")
        );

        // Only superseded blocks: refused.
        let only_superseded = "```measure-prediction superseded\nroute corpus\nnone\n```\n";
        assert!(
            parse(only_superseded)
                .unwrap_err()
                .contains("no active prediction block")
        );

        // Unknown qualifier, empty revision id, extra tokens: refused.
        assert!(
            parse("```measure-prediction draft\nroute corpus\nnone\n```\n")
                .unwrap_err()
                .contains("unknown `measure-prediction` block qualifier")
        );
        assert!(
            parse("```measure-prediction revision=\nroute corpus\nnone\n```\n")
                .unwrap_err()
                .contains("empty revision identifier")
        );
        assert!(
            parse("```measure-prediction revision extra\nroute corpus\nnone\n```\n")
                .unwrap_err()
                .contains("unexpected extra tokens")
        );

        // Malformed directive inside a non-active record block is still refused.
        let malformed_record = "\
```measure-prediction
route corpus
none
```

```measure-prediction record
route corpus
bogus directive
```
";
        assert!(
            parse(malformed_record)
                .unwrap_err()
                .contains("unknown or malformed directive")
        );
    }

    #[test]
    fn property_scoped_predictions_isolate_secondary_properties_from_custody() {
        let doc = "\
```measure-prediction
route corpus
move custody_fn Unknown -> Safe
delta Safe +1
property c.null.deref.v1
move null_fn Unknown -> Safe
delta Safe +1
delta Unknown -1
```
";
        let declaration = parse(doc).unwrap();
        let route = &declaration["corpus"];
        assert_eq!(route.moves_for_property(crate::rows::PROPERTY).len(), 1);
        assert_eq!(
            route.moves_for_property(crate::rows::PROPERTY)[0].selector,
            "custody_fn"
        );
        assert_eq!(
            route.moves_for_property(crate::rows::NULL_PROPERTY).len(),
            1
        );
        assert_eq!(
            route.moves_for_property(crate::rows::NULL_PROPERTY)[0].selector,
            "null_fn"
        );
        assert!(route.moves_for_property("c.other.prop.v1").is_empty());

        let null_move = MeasuredMove {
            key: "l::a.c::unit#0::c.null.deref.v1::l::null_fn#0".into(),
            library: "l".into(),
            file: "a.c".into(),
            function: "null_fn".into(),
            before: "Unknown".into(),
            after: "Safe".into(),
        };
        let deltas = BTreeMap::from([("Safe".to_owned(), 1), ("Unknown".to_owned(), -1)]);
        let matched = check_property(
            route.property(crate::rows::NULL_PROPERTY),
            std::slice::from_ref(&null_move),
            &deltas,
        );
        assert_eq!(matched["result"], "match");
        assert_eq!(matched["declared"], true);

        // Undeclared property fails closed when a move occurs.
        let unpredicted = check_property(None, &[null_move], &deltas);
        assert_eq!(unpredicted["result"], "mismatch");
        assert_eq!(unpredicted["declared"], false);
        assert_eq!(unpredicted["unpredicted"].as_array().unwrap().len(), 1);

        // Duplicate property section in one route is refused.
        let dup = "\
```measure-prediction
route corpus
property c.null.deref.v1
none
property c.null.deref.v1
none
```
";
        assert!(parse(dup).unwrap_err().contains("property declared twice"));
    }
}
