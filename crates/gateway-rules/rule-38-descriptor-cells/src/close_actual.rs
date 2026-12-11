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

//! Gateway rule 38d (`docs/agents/rules/38d.md`; card
//! CELL-PROTOCOL-CLOSE-ACTUAL, registered by MK-EVENT-CELL-CROSS-FUNCTION).
//! USER DECISION 2026-11-02 (verbatim): "B as recommended"; its Q3: a close
//! of a declared cell member is that cell's `#stale`.
//!
//! Rule 38c reads `close(r->CELL)` of a declared protocol cell as that cell's
//! `#stale`, but the access gate refused the integer member actual at
//! `close`'s custody position first (W44-INDIRECT-CALL-ARGUMENT-ACCESS
//! premise 1). This module holds the two decisions that narrow that refusal,
//! and nothing else: which statement, callee, position, kind and actual the
//! gate admits ([`admits`]: exactly [`ADMITTED`]), and what rule 38c's close
//! makes of an admitted actual on one path ([`reading`]: the cell's `#stale`
//! when it names a live identity, otherwise a refusal, never a silent
//! release). Which statement is rule 38c's close, which callee is in force and
//! which actual is the member read stay the host's. The Lean model is
//! `QCore.CellProtocolCloseActual`, bound by
//! `tests/vectors/cell_protocol_close_actual.vectors.json` and
//! [`READING_VECTORS`].

use crate::cells::{JOINED, Refusal, Status};

/// The statement the access gate refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Statement {
    /// Exactly rule 38c's close: `close(r->CELL);` with `r` declared a
    /// pointer to a record whose declared protocol names the one-segment
    /// `CELL` among its cells.
    ProtocolClose,
    /// Anything else: an undeclared record, a member that is not a cell, a
    /// multi-segment path, a copied number (Q4), a used result.
    Other,
}

/// The declaration in force for the callee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Callee {
    /// A function-map (direct) contract.
    FunctionMap,
    /// A withheld declaration or an inferred lifetime summary (rule 12t).
    Withheld,
    /// No contract.
    Uncontracted,
}

/// The actual's position in that contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    /// A `resource_released` position.
    Release,
    /// Any other custody-taking position (`owned`, `consumed`, `out`,
    /// `stored`, `removed`).
    OtherCustody,
    /// A `resource_borrowed` position (W44's own admission, not this rule's).
    Borrowed,
    /// Beyond the declared parameter vector.
    Beyond,
}

/// The kind the contract declares at that position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Descriptor,
    /// Heap or any other kind.
    Other,
}

/// The actual itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Actual {
    /// The integer member read `r->CELL` (or `r->CELL[K]`, a constant
    /// in-bounds element of an integer array member) of the step's own root
    /// and cell, its only base `r`.
    CellRead,
    /// Anything else.
    Other,
}

/// One refused statement, as the host reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Site {
    /// Whether rule 38 is in force (`38` not in `QCORE_GATEWAY_RULES_OFF`).
    pub rule_on: bool,
    pub statement: Statement,
    pub callee: Callee,
    pub position: Position,
    pub kind: Kind,
    pub actual: Actual,
}

/// The one site the gate admits.
pub const ADMITTED: Site = Site {
    rule_on: true,
    statement: Statement::ProtocolClose,
    callee: Callee::FunctionMap,
    position: Position::Release,
    kind: Kind::Descriptor,
    actual: Actual::CellRead,
};

/// Whether the access gate admits the actual, condition by condition; the
/// set is exactly [`ADMITTED`] (`QCore.CellProtocolCloseActual`'s
/// `the_admission_set_is_exactly_the_stated_one`). Every other site keeps
/// the gate's refusal byte for byte.
#[must_use]
pub fn admits(site: Site) -> bool {
    site.rule_on
        && site.statement == Statement::ProtocolClose
        && site.callee == Callee::FunctionMap
        && site.position == Position::Release
        && site.kind == Kind::Descriptor
        && site.actual == Actual::CellRead
}

/// What one path's table says of the closed cell, after its pending name is
/// adopted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Recorded live under one identity.
    Live,
    /// Live under the identity a join of two disagreeing paths gave.
    JoinedLive,
    /// May be live (a class no witness decided).
    Maybe,
    /// Released through some name.
    Stale,
    /// Not recorded.
    Absent,
}

impl Cell {
    /// The view of a table entry.
    #[must_use]
    pub fn of(entry: Option<(u64, Status)>) -> Self {
        match entry {
            Some((identity, Status::Live)) if identity == JOINED => Self::JoinedLive,
            Some((_, Status::Live)) => Self::Live,
            Some((_, Status::Maybe)) => Self::Maybe,
            Some((_, Status::Stale)) => Self::Stale,
            None => Self::Absent,
        }
    }
}

/// What rule 38c's close makes of an admitted actual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The cell's identity is released once: every name of it is stale
    /// (Q3), the record's pending names of it too.
    Stale,
    /// Rule 38c reads nothing here (no fact of a caller's record on this
    /// path): the gate's own refusal stands.
    Gate,
    /// Rule 38c refuses.
    Refused(Refusal),
}

/// Rule 38c's reading of an admitted close: `fact` says whether the path
/// holds a fact of a caller's record for the step's root. Only a live,
/// single identity is released; never a silent release.
#[must_use]
pub fn reading(fact: bool, cell: Cell) -> Reading {
    if !fact {
        return Reading::Gate;
    }
    match cell {
        Cell::Live => Reading::Stale,
        Cell::Stale => Reading::Refused(Refusal::DoubleRelease),
        Cell::JoinedLive | Cell::Maybe | Cell::Absent => Reading::Refused(Refusal::Undecided),
    }
}

/// [`reading`]'s table, shared with
/// `QCore.CellProtocolCloseActual.readingVectors` entry for entry.
pub const READING_VECTORS: &[(bool, Cell, Reading)] = &[
    (true, Cell::Live, Reading::Stale),
    (true, Cell::Stale, Reading::Refused(Refusal::DoubleRelease)),
    (true, Cell::JoinedLive, Reading::Refused(Refusal::Undecided)),
    (true, Cell::Maybe, Reading::Refused(Refusal::Undecided)),
    (true, Cell::Absent, Reading::Refused(Refusal::Undecided)),
    (false, Cell::Live, Reading::Gate),
    (false, Cell::Stale, Reading::Gate),
    (false, Cell::JoinedLive, Reading::Gate),
    (false, Cell::Maybe, Reading::Gate),
    (false, Cell::Absent, Reading::Gate),
];

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    const VECTORS_JSON: &str =
        include_str!("../tests/vectors/cell_protocol_close_actual.vectors.json");

    #[derive(Debug)]
    enum JsonValue {
        Bool(bool),
        Nat(u64),
        Str(String),
        Array(Vec<JsonValue>),
        Object(BTreeMap<String, JsonValue>),
    }

    struct JsonParser<'a> {
        bytes: &'a [u8],
        pos: usize,
    }

    impl<'a> JsonParser<'a> {
        fn new(text: &'a str) -> Self {
            Self {
                bytes: text.as_bytes(),
                pos: 0,
            }
        }

        fn skip_ws(&mut self) {
            while let Some(&b) = self.bytes.get(self.pos) {
                if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        fn peek(&mut self) -> Option<u8> {
            self.skip_ws();
            self.bytes.get(self.pos).copied()
        }

        fn expect_byte(&mut self, expected: u8) -> Result<(), String> {
            self.skip_ws();
            match self.bytes.get(self.pos).copied() {
                Some(b) if b == expected => {
                    self.pos += 1;
                    Ok(())
                }
                other => Err(format!(
                    "byte {}: expected `{}` got {:?}",
                    self.pos, expected as char, other
                )),
            }
        }

        fn parse_value(&mut self) -> Result<JsonValue, String> {
            match self.peek() {
                Some(b'{') => self.parse_object().map(JsonValue::Object),
                Some(b'[') => self.parse_array().map(JsonValue::Array),
                Some(b'"') => self.parse_string().map(JsonValue::Str),
                Some(b't') => self.parse_literal(b"true", JsonValue::Bool(true)),
                Some(b'f') => self.parse_literal(b"false", JsonValue::Bool(false)),
                Some(b'0'..=b'9') => self.parse_nat().map(JsonValue::Nat),
                other => Err(format!(
                    "byte {}: unexpected JSON token {:?}",
                    self.pos, other
                )),
            }
        }

        fn parse_literal(&mut self, lit: &[u8], value: JsonValue) -> Result<JsonValue, String> {
            self.skip_ws();
            if self.bytes[self.pos..].starts_with(lit) {
                self.pos += lit.len();
                Ok(value)
            } else {
                Err(format!("byte {}: invalid literal", self.pos))
            }
        }

        fn parse_nat(&mut self) -> Result<u64, String> {
            self.skip_ws();
            let start = self.pos;
            while let Some(&b) = self.bytes.get(self.pos) {
                if b.is_ascii_digit() {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let slice = std::str::from_utf8(&self.bytes[start..self.pos])
                .map_err(|e| format!("byte {start}: utf8 error: {e}"))?;
            slice
                .parse::<u64>()
                .map_err(|e| format!("byte {start}: invalid nat `{slice}`: {e}"))
        }

        fn parse_string(&mut self) -> Result<String, String> {
            self.expect_byte(b'"')?;
            let mut out = String::new();
            while let Some(&b) = self.bytes.get(self.pos) {
                self.pos += 1;
                match b {
                    b'"' => return Ok(out),
                    b'\\' => {
                        let esc = *self
                            .bytes
                            .get(self.pos)
                            .ok_or_else(|| "unterminated escape".to_owned())?;
                        self.pos += 1;
                        match esc {
                            b'"' => out.push('"'),
                            b'\\' => out.push('\\'),
                            b'/' => out.push('/'),
                            b'n' => out.push('\n'),
                            b'r' => out.push('\r'),
                            b't' => out.push('\t'),
                            other => {
                                return Err(format!(
                                    "byte {}: unsupported escape `\\{}`",
                                    self.pos, other as char
                                ));
                            }
                        }
                    }
                    0x00..=0x1F => {
                        return Err(format!("byte {}: unescaped control byte {b}", self.pos));
                    }
                    byte if byte.is_ascii() => out.push(byte as char),
                    _ => return Err(format!("byte {}: non-ASCII byte in string", self.pos)),
                }
            }
            Err("unterminated string".to_owned())
        }

        fn parse_array(&mut self) -> Result<Vec<JsonValue>, String> {
            self.expect_byte(b'[')?;
            let mut items = Vec::new();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(items);
            }
            loop {
                items.push(self.parse_value()?);
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b']') => {
                        self.pos += 1;
                        return Ok(items);
                    }
                    other => {
                        return Err(format!(
                            "byte {}: expected `,` or `]` in array, got {:?}",
                            self.pos, other
                        ));
                    }
                }
            }
        }

        fn parse_object(&mut self) -> Result<BTreeMap<String, JsonValue>, String> {
            self.expect_byte(b'{')?;
            let mut map = BTreeMap::new();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(map);
            }
            loop {
                let key = self.parse_string()?;
                self.expect_byte(b':')?;
                let val = self.parse_value()?;
                if map.insert(key.clone(), val).is_some() {
                    return Err(format!("duplicate JSON key `{key}`"));
                }
                match self.peek() {
                    Some(b',') => self.pos += 1,
                    Some(b'}') => {
                        self.pos += 1;
                        return Ok(map);
                    }
                    other => {
                        return Err(format!(
                            "byte {}: expected `,` or `}}` in object, got {:?}",
                            self.pos, other
                        ));
                    }
                }
            }
        }
    }

    fn parse_json(text: &str) -> Result<JsonValue, String> {
        let mut parser = JsonParser::new(text);
        let value = parser.parse_value()?;
        parser.skip_ws();
        if parser.pos != parser.bytes.len() {
            return Err(format!("byte {}: trailing content after JSON", parser.pos));
        }
        Ok(value)
    }

    fn expect_object<'a>(
        value: &'a JsonValue,
        ctx: &str,
    ) -> Result<&'a BTreeMap<String, JsonValue>, String> {
        match value {
            JsonValue::Object(map) => Ok(map),
            _ => Err(format!("{ctx}: expected JSON object")),
        }
    }

    fn expect_array<'a>(value: &'a JsonValue, ctx: &str) -> Result<&'a [JsonValue], String> {
        match value {
            JsonValue::Array(items) => Ok(items),
            _ => Err(format!("{ctx}: expected JSON array")),
        }
    }

    fn expect_str<'a>(value: &'a JsonValue, ctx: &str) -> Result<&'a str, String> {
        match value {
            JsonValue::Str(s) => Ok(s.as_str()),
            _ => Err(format!("{ctx}: expected JSON string")),
        }
    }

    fn expect_bool(value: &JsonValue, ctx: &str) -> Result<bool, String> {
        match value {
            JsonValue::Bool(b) => Ok(*b),
            _ => Err(format!("{ctx}: expected JSON bool")),
        }
    }

    fn expect_nat(value: &JsonValue, ctx: &str) -> Result<u64, String> {
        match value {
            JsonValue::Nat(n) => Ok(*n),
            _ => Err(format!("{ctx}: expected JSON nat")),
        }
    }

    fn check_exact_keys(
        map: &BTreeMap<String, JsonValue>,
        expected: &[&str],
        ctx: &str,
    ) -> Result<(), String> {
        let expected_set: BTreeSet<&str> = expected.iter().copied().collect();
        let actual_set: BTreeSet<&str> = map.keys().map(String::as_str).collect();
        if actual_set != expected_set {
            let missing: Vec<&str> = expected_set.difference(&actual_set).copied().collect();
            let extra: Vec<&str> = actual_set.difference(&expected_set).copied().collect();
            return Err(format!(
                "{ctx}: key mismatch (missing={missing:?}, extra={extra:?})"
            ));
        }
        Ok(())
    }

    fn decode_statement(s: &str, id: &str) -> Result<Statement, String> {
        match s {
            "protocolClose" => Ok(Statement::ProtocolClose),
            "other" => Ok(Statement::Other),
            other => Err(format!("vector `{id}`: unknown Statement `{other}`")),
        }
    }

    fn decode_callee(s: &str, id: &str) -> Result<Callee, String> {
        match s {
            "functionMap" => Ok(Callee::FunctionMap),
            "withheld" => Ok(Callee::Withheld),
            "uncontracted" => Ok(Callee::Uncontracted),
            other => Err(format!("vector `{id}`: unknown Callee `{other}`")),
        }
    }

    fn decode_position(s: &str, id: &str) -> Result<Position, String> {
        match s {
            "release" => Ok(Position::Release),
            "otherCustody" => Ok(Position::OtherCustody),
            "borrowed" => Ok(Position::Borrowed),
            "beyond" => Ok(Position::Beyond),
            other => Err(format!("vector `{id}`: unknown Position `{other}`")),
        }
    }

    fn decode_kind(s: &str, id: &str) -> Result<Kind, String> {
        match s {
            "descriptor" => Ok(Kind::Descriptor),
            "other" => Ok(Kind::Other),
            other => Err(format!("vector `{id}`: unknown Kind `{other}`")),
        }
    }

    fn decode_actual(s: &str, id: &str) -> Result<Actual, String> {
        match s {
            "cellRead" => Ok(Actual::CellRead),
            "other" => Ok(Actual::Other),
            other => Err(format!("vector `{id}`: unknown Actual `{other}`")),
        }
    }

    fn parse_admission_vectors(text: &str) -> Result<Vec<(String, Site, bool)>, String> {
        let root_val = parse_json(text)?;
        let root = expect_object(&root_val, "root")?;
        check_exact_keys(
            root,
            &[
                "schema_version",
                "module",
                "lean_module",
                "lean_audit",
                "tables",
            ],
            "root",
        )?;
        if expect_nat(&root["schema_version"], "root.schema_version")? != 1 {
            return Err("unsupported schema_version".to_owned());
        }
        if expect_str(&root["module"], "root.module")? != "cell_protocol_close_actual" {
            return Err("unexpected module name".to_owned());
        }
        if expect_str(&root["lean_module"], "root.lean_module")? != "QCore.CellProtocolCloseActual"
        {
            return Err("unexpected lean_module".to_owned());
        }
        if expect_str(&root["lean_audit"], "root.lean_audit")?
            != "AuditCellProtocolCloseActual.lean"
        {
            return Err("unexpected lean_audit".to_owned());
        }

        let tables = expect_array(&root["tables"], "root.tables")?;
        if tables.len() != 1 {
            return Err(format!("expected 1 table, found {}", tables.len()));
        }
        let table = expect_object(&tables[0], "tables[0]")?;
        check_exact_keys(
            table,
            &[
                "name",
                "call_style",
                "lean_fn",
                "lean_input_type",
                "lean_output_type",
                "output_kind",
                "fields",
                "vectors",
            ],
            "tables[0]",
        )?;
        if expect_str(&table["name"], "tables[0].name")? != "admission" {
            return Err("expected table `admission`".to_owned());
        }
        if expect_str(&table["call_style"], "tables[0].call_style")? != "struct" {
            return Err("expected call_style `struct`".to_owned());
        }
        if expect_str(&table["lean_fn"], "tables[0].lean_fn")? != "admits" {
            return Err("expected lean_fn `admits`".to_owned());
        }
        if expect_str(&table["lean_input_type"], "tables[0].lean_input_type")? != "Site" {
            return Err("expected lean_input_type `Site`".to_owned());
        }
        if expect_str(&table["lean_output_type"], "tables[0].lean_output_type")? != "Bool" {
            return Err("expected lean_output_type `Bool`".to_owned());
        }
        if expect_str(&table["output_kind"], "tables[0].output_kind")? != "bool" {
            return Err("expected output_kind `bool`".to_owned());
        }

        let vectors = expect_array(&table["vectors"], "tables[0].vectors")?;
        if vectors.is_empty() {
            return Err("tables[0].vectors must not be empty".to_owned());
        }
        let mut seen_ids = BTreeSet::new();
        let mut out = Vec::with_capacity(vectors.len());
        for (idx, row_val) in vectors.iter().enumerate() {
            let ctx = format!("vectors[{idx}]");
            let row = expect_object(row_val, &ctx)?;
            check_exact_keys(row, &["id", "input", "expected"], &ctx)?;
            let id = expect_str(&row["id"], &format!("{ctx}.id"))?;
            if !seen_ids.insert(id.to_owned()) {
                return Err(format!("duplicate vector id `{id}`"));
            }
            let input = expect_object(&row["input"], &format!("{ctx}.input"))?;
            check_exact_keys(
                input,
                &[
                    "rule_on",
                    "statement",
                    "callee",
                    "position",
                    "kind",
                    "actual",
                ],
                &format!("{ctx}.input"),
            )?;
            let site = Site {
                rule_on: expect_bool(&input["rule_on"], &format!("{ctx}.input.rule_on"))?,
                statement: decode_statement(
                    expect_str(&input["statement"], &format!("{ctx}.input.statement"))?,
                    id,
                )?,
                callee: decode_callee(
                    expect_str(&input["callee"], &format!("{ctx}.input.callee"))?,
                    id,
                )?,
                position: decode_position(
                    expect_str(&input["position"], &format!("{ctx}.input.position"))?,
                    id,
                )?,
                kind: decode_kind(
                    expect_str(&input["kind"], &format!("{ctx}.input.kind"))?,
                    id,
                )?,
                actual: decode_actual(
                    expect_str(&input["actual"], &format!("{ctx}.input.actual"))?,
                    id,
                )?,
            };
            let expected = expect_bool(&row["expected"], &format!("{ctx}.expected"))?;
            out.push((id.to_owned(), site, expected));
        }
        Ok(out)
    }

    fn fields_differing_from_admitted(site: Site) -> usize {
        usize::from(site.rule_on != ADMITTED.rule_on)
            + usize::from(site.statement != ADMITTED.statement)
            + usize::from(site.callee != ADMITTED.callee)
            + usize::from(site.position != ADMITTED.position)
            + usize::from(site.kind != ADMITTED.kind)
            + usize::from(site.actual != ADMITTED.actual)
    }

    #[test]
    fn admission_vectors_hold() {
        let rows = parse_admission_vectors(VECTORS_JSON)
            .unwrap_or_else(|err| panic!("invalid cell_protocol_close_actual.vectors.json: {err}"));
        assert_eq!(rows.len(), 10, "expected ADMITTED + 9 single departures");
        assert_eq!(rows[0].0, "admitted");
        assert_eq!(rows[0].1, ADMITTED);
        assert!(rows[0].2);
        for (idx, (id, site, expected)) in rows.iter().enumerate() {
            assert_eq!(admits(*site), *expected, "vector `{id}` ({site:?})");
            if idx > 0 {
                assert_eq!(
                    fields_differing_from_admitted(*site),
                    1,
                    "vector `{id}` should be a single-field departure from ADMITTED"
                );
                assert!(!*expected, "departure vector `{id}` must refuse");
            }
        }
    }

    #[test]
    fn admission_vectors_reader_rejects_unknown_field() {
        let mutated = VECTORS_JSON.replacen(
            "\"statement\": \"protocolClose\"",
            "\"extra\": true, \"statement\": \"protocolClose\"",
            1,
        );
        let err = parse_admission_vectors(&mutated)
            .expect_err("unknown field in vector input must fail closed");
        assert!(err.contains("extra"), "unexpected error: {err}");
    }

    #[test]
    fn admission_vectors_reader_rejects_missing_field() {
        let mutated = VECTORS_JSON.replacen("\"rule_on\": true,\n", "", 1);
        let err = parse_admission_vectors(&mutated)
            .expect_err("missing field in vector input must fail closed");
        assert!(err.contains("rule_on"), "unexpected error: {err}");
    }

    #[test]
    fn admission_vectors_reader_rejects_unknown_enum_variant() {
        let mutated = VECTORS_JSON.replacen("\"cellRead\"", "\"unknownVariant\"", 1);
        let err =
            parse_admission_vectors(&mutated).expect_err("unknown enum variant must fail closed");
        assert!(err.contains("unknownVariant"), "unexpected error: {err}");
    }

    #[test]
    fn admission_vectors_reader_rejects_duplicate_id() {
        let mutated = VECTORS_JSON.replacen("\"departure_rule_on_false\"", "\"admitted\"", 1);
        let err =
            parse_admission_vectors(&mutated).expect_err("duplicate vector id must fail closed");
        assert!(
            err.contains("duplicate vector id"),
            "unexpected error: {err}"
        );
    }

    /// The admission set is exactly [`ADMITTED`], over every site.
    #[test]
    fn the_admission_set_is_exactly_the_stated_one() {
        for rule_on in [false, true] {
            for statement in [Statement::ProtocolClose, Statement::Other] {
                for callee in [Callee::FunctionMap, Callee::Withheld, Callee::Uncontracted] {
                    for position in [
                        Position::Release,
                        Position::OtherCustody,
                        Position::Borrowed,
                        Position::Beyond,
                    ] {
                        for kind in [Kind::Descriptor, Kind::Other] {
                            for actual in [Actual::CellRead, Actual::Other] {
                                let site = Site {
                                    rule_on,
                                    statement,
                                    callee,
                                    position,
                                    kind,
                                    actual,
                                };
                                assert_eq!(admits(site), site == ADMITTED, "{site:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn reading_vectors_hold() {
        for (fact, cell, expected) in READING_VECTORS {
            assert_eq!(reading(*fact, *cell), *expected, "{fact} {cell:?}");
        }
    }

    /// The table views every status, the join's identity apart.
    #[test]
    fn the_cell_view_is_total() {
        assert_eq!(Cell::of(Some((7, Status::Live))), Cell::Live);
        assert_eq!(Cell::of(Some((JOINED, Status::Live))), Cell::JoinedLive);
        assert_eq!(Cell::of(Some((7, Status::Maybe))), Cell::Maybe);
        assert_eq!(Cell::of(Some((7, Status::Stale))), Cell::Stale);
        assert_eq!(Cell::of(None), Cell::Absent);
    }

    /// Only a live single identity is released: no other reading of a path
    /// with a fact is `Stale`, and no path without one is.
    #[test]
    fn only_a_live_cell_is_staled() {
        for fact in [false, true] {
            for cell in [
                Cell::Live,
                Cell::JoinedLive,
                Cell::Maybe,
                Cell::Stale,
                Cell::Absent,
            ] {
                assert_eq!(
                    reading(fact, cell) == Reading::Stale,
                    fact && cell == Cell::Live
                );
            }
        }
    }
}
