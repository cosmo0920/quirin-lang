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

//! Shared Rust harness for single-source decision vectors (card TA-3, plan direction A).
//!
//! Reads canonical `decision-vectors/1` JSON files via `include_str!` (no runtime
//! directory walks), rejects unknown fields (`#[serde(deny_unknown_fields)]`),
//! validates schema invariants fail-closed, and requires every table in a vector
//! file to be exercised before `finish()`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

use serde::Deserialize;
use serde_json::Value;

const SUPPORTED_SCHEMA_VERSION: u32 = 1;

fn default_call_style() -> String {
    "struct".to_owned()
}

/// Top-level `decision-vectors/1` file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VectorFile {
    pub schema_version: u32,
    pub module: String,
    pub lean_module: String,
    pub lean_audit: String,
    pub tables: Vec<VectorTable>,
}

/// One decision table inside a `decision-vectors/1` file.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VectorTable {
    pub name: String,
    #[serde(default)]
    pub lean_fn: Option<String>,
    #[serde(default = "default_call_style")]
    pub call_style: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub lean_input_type: Option<String>,
    pub lean_output_type: String,
    pub fields: Vec<VectorField>,
    pub output_kind: String,
    #[serde(default)]
    pub output_ctor_arities: Option<BTreeMap<String, usize>>,
    #[serde(default)]
    pub expected_count: Option<usize>,
    /// How Lean decides the table (`kernel`); only the generator reads it.
    #[serde(default)]
    #[allow(dead_code)]
    pub lean_decide: Option<String>,
    pub vectors: Vec<VectorRow>,
}

/// One input field descriptor in a decision table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VectorField {
    pub name: String,
    pub lean_kind: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub lean_type: Option<String>,
    #[serde(default)]
    pub ctor_arities: Option<BTreeMap<String, usize>>,
}

/// A parsed tagged constructor value (`ctor` kind), e.g. `"stale"` or
/// `{"ctor": "refused", "args": ["doubleRelease"]}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub struct CtorValue<'a> {
    pub ctor: &'a str,
    pub args: &'a [Value],
}

impl<'a> CtorValue<'a> {
    /// Assert that this constructor carries exactly `expected` arguments.
    #[allow(dead_code)]
    pub fn expect_arity(&self, expected: usize, id: &str) {
        assert_eq!(
            self.args.len(),
            expected,
            "vector `{id}`: constructor `{}` expects {expected} arg(s), got {}",
            self.ctor,
            self.args.len()
        );
    }

    /// Read argument `index` as an enum/identifier string.
    #[allow(dead_code)]
    pub fn arg_str(&self, index: usize, id: &str) -> &'a str {
        let val = self.args.get(index).unwrap_or_else(|| {
            panic!(
                "vector `{id}`: constructor `{}` missing arg[{index}] (arity {})",
                self.ctor,
                self.args.len()
            )
        });
        val.as_str().unwrap_or_else(|| {
            panic!(
                "vector `{id}`: constructor `{}` arg[{index}] must be a string",
                self.ctor
            )
        })
    }

    /// Read argument `index` as a boolean.
    #[allow(dead_code)]
    pub fn arg_bool(&self, index: usize, id: &str) -> bool {
        let val = self.args.get(index).unwrap_or_else(|| {
            panic!(
                "vector `{id}`: constructor `{}` missing arg[{index}] (arity {})",
                self.ctor,
                self.args.len()
            )
        });
        val.as_bool().unwrap_or_else(|| {
            panic!(
                "vector `{id}`: constructor `{}` arg[{index}] must be a bool",
                self.ctor
            )
        })
    }

    /// Read argument `index` as an integer (`i128`).
    #[allow(dead_code)]
    pub fn arg_int(&self, index: usize, id: &str) -> i128 {
        let val = self.args.get(index).unwrap_or_else(|| {
            panic!(
                "vector `{id}`: constructor `{}` missing arg[{index}] (arity {})",
                self.ctor,
                self.args.len()
            )
        });
        value_as_i128(val).unwrap_or_else(|| {
            panic!(
                "vector `{id}`: constructor `{}` arg[{index}] must be an int",
                self.ctor
            )
        })
    }

    /// Read argument `index` as a nested tagged constructor.
    #[allow(dead_code)]
    pub fn arg_ctor(&self, index: usize, id: &str) -> CtorValue<'a> {
        let val = self.args.get(index).unwrap_or_else(|| {
            panic!(
                "vector `{id}`: constructor `{}` missing arg[{index}] (arity {})",
                self.ctor,
                self.args.len()
            )
        });
        parse_ctor_value(
            val,
            &format!("vector `{id}`: constructor `{}` arg[{index}]", self.ctor),
        )
    }
}

/// One test vector row inside a decision table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VectorRow {
    pub id: String,
    pub input: BTreeMap<String, Value>,
    pub expected: Value,
}

impl VectorRow {
    /// Read a required boolean input field.
    #[allow(dead_code)]
    pub fn bool(&self, field: &str) -> bool {
        self.input
            .get(field)
            .and_then(Value::as_bool)
            .unwrap_or_else(|| panic!("vector `{}`: missing or non-bool field `{field}`", self.id))
    }

    /// Read a required `option_bool` input field (`null` -> `None`, `bool` -> `Some(b)`).
    #[allow(dead_code)]
    pub fn opt_bool(&self, field: &str) -> Option<bool> {
        match self.input.get(field) {
            Some(Value::Null) => None,
            Some(Value::Bool(b)) => Some(*b),
            _ => panic!(
                "vector `{}`: missing or non-option_bool field `{field}`",
                self.id
            ),
        }
    }

    /// Read a required string (enum) input field.
    #[allow(dead_code)]
    pub fn str(&self, field: &str) -> &str {
        self.input
            .get(field)
            .and_then(Value::as_str)
            .unwrap_or_else(|| {
                panic!(
                    "vector `{}`: missing or non-string field `{field}`",
                    self.id
                )
            })
    }

    /// Read a required non-negative integer (`nat`) input field.
    #[allow(dead_code)]
    pub fn nat(&self, field: &str) -> u64 {
        self.input
            .get(field)
            .and_then(Value::as_u64)
            .unwrap_or_else(|| panic!("vector `{}`: missing or non-u64 field `{field}`", self.id))
    }

    /// Read a required signed/unsigned integer (`int`) input field into `i128`.
    #[allow(dead_code)]
    pub fn int(&self, field: &str) -> i128 {
        self.input
            .get(field)
            .and_then(value_as_i128)
            .unwrap_or_else(|| panic!("vector `{}`: missing or non-int field `{field}`", self.id))
    }

    /// Read a required `list_enum` input field (`Vec<&str>`).
    #[allow(dead_code)]
    pub fn str_list(&self, field: &str) -> Vec<&str> {
        let items = self
            .input
            .get(field)
            .and_then(Value::as_array)
            .unwrap_or_else(|| {
                panic!("vector `{}`: missing or non-array field `{field}`", self.id)
            });
        items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                item.as_str().unwrap_or_else(|| {
                    panic!(
                        "vector `{}`: field `{field}[{idx}]` must be a string",
                        self.id
                    )
                })
            })
            .collect()
    }

    /// Read a required `list_pair_bool_enum` input field (`Vec<(bool, &str)>`).
    #[allow(dead_code)]
    pub fn bool_str_pairs(&self, field: &str) -> Vec<(bool, &str)> {
        let items = self
            .input
            .get(field)
            .and_then(Value::as_array)
            .unwrap_or_else(|| {
                panic!("vector `{}`: missing or non-array field `{field}`", self.id)
            });
        items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let pair = item.as_array().unwrap_or_else(|| {
                    panic!(
                        "vector `{}`: field `{field}[{idx}]` must be a 2-element array",
                        self.id
                    )
                });
                assert_eq!(
                    pair.len(),
                    2,
                    "vector `{}`: field `{field}[{idx}]` must have 2 elements",
                    self.id
                );
                let flag = pair[0].as_bool().unwrap_or_else(|| {
                    panic!(
                        "vector `{}`: field `{field}[{idx}][0]` must be a bool",
                        self.id
                    )
                });
                let tag = pair[1].as_str().unwrap_or_else(|| {
                    panic!(
                        "vector `{}`: field `{field}[{idx}][1]` must be a string",
                        self.id
                    )
                });
                (flag, tag)
            })
            .collect()
    }

    /// Read a required `list_pair_int_bool` input field (`Vec<(i128, bool)>`).
    #[allow(dead_code)]
    pub fn int_bool_pairs(&self, field: &str) -> Vec<(i128, bool)> {
        let items = self
            .input
            .get(field)
            .and_then(Value::as_array)
            .unwrap_or_else(|| {
                panic!("vector `{}`: missing or non-array field `{field}`", self.id)
            });
        items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let pair = item.as_array().unwrap_or_else(|| {
                    panic!(
                        "vector `{}`: field `{field}[{idx}]` must be a 2-element array",
                        self.id
                    )
                });
                assert_eq!(
                    pair.len(),
                    2,
                    "vector `{}`: field `{field}[{idx}]` must have 2 elements",
                    self.id
                );
                let n = value_as_i128(&pair[0]).unwrap_or_else(|| {
                    panic!(
                        "vector `{}`: field `{field}[{idx}][0]` must be an int",
                        self.id
                    )
                });
                let flag = pair[1].as_bool().unwrap_or_else(|| {
                    panic!(
                        "vector `{}`: field `{field}[{idx}][1]` must be a bool",
                        self.id
                    )
                });
                (n, flag)
            })
            .collect()
    }

    /// Read a required `ctor` input field.
    #[allow(dead_code)]
    pub fn ctor(&self, field: &str) -> CtorValue<'_> {
        let val = self
            .input
            .get(field)
            .unwrap_or_else(|| panic!("vector `{}`: missing ctor field `{field}`", self.id));
        parse_ctor_value(val, &format!("vector `{}`: field `{field}`", self.id))
    }

    /// Read a boolean `expected` value.
    #[allow(dead_code)]
    pub fn expected_bool(&self) -> bool {
        self.expected
            .as_bool()
            .unwrap_or_else(|| panic!("vector `{}`: expected value must be a bool", self.id))
    }

    /// Read a string (enum) `expected` value.
    #[allow(dead_code)]
    pub fn expected_str(&self) -> &str {
        self.expected
            .as_str()
            .unwrap_or_else(|| panic!("vector `{}`: expected value must be a string", self.id))
    }

    /// Read a non-negative integer (`nat`) `expected` value.
    #[allow(dead_code)]
    pub fn expected_nat(&self) -> u64 {
        self.expected
            .as_u64()
            .unwrap_or_else(|| panic!("vector `{}`: expected value must be a u64", self.id))
    }

    /// Read a signed/unsigned integer (`int`) `expected` value into `i128`.
    #[allow(dead_code)]
    pub fn expected_int(&self) -> i128 {
        value_as_i128(&self.expected)
            .unwrap_or_else(|| panic!("vector `{}`: expected value must be an int", self.id))
    }

    /// Read a tagged constructor (`ctor`) `expected` value.
    #[allow(dead_code)]
    pub fn expected_ctor(&self) -> CtorValue<'_> {
        parse_ctor_value(&self.expected, &format!("vector `{}`: expected", self.id))
    }

    /// Read a `[lo, hi]` integer pair (`pair_int`) `expected` value.
    #[allow(dead_code)]
    pub fn expected_pair_int(&self) -> (i128, i128) {
        let pair = self.expected.as_array().unwrap_or_else(|| {
            panic!(
                "vector `{}`: expected value must be a 2-element int array",
                self.id
            )
        });
        assert_eq!(
            pair.len(),
            2,
            "vector `{}`: expected value must have 2 elements",
            self.id
        );
        let lo = value_as_i128(&pair[0])
            .unwrap_or_else(|| panic!("vector `{}`: expected[0] must be an int", self.id));
        let hi = value_as_i128(&pair[1])
            .unwrap_or_else(|| panic!("vector `{}`: expected[1] must be an int", self.id));
        (lo, hi)
    }
}

#[allow(dead_code)]
fn value_as_i128(v: &Value) -> Option<i128> {
    v.as_i64()
        .map(i128::from)
        .or_else(|| v.as_u64().map(i128::from))
}

const FORBIDDEN_LEAN_435_NAMES: &[&str] =
    &["given", "requires", "ensures", "recall", "monotonicity_by"];

fn assert_valid_lean_ident(s: &str, ctx: &str) {
    let mut chars = s.chars();
    let valid = match chars.next() {
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {
            chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        }
        _ => false,
    };
    assert!(valid, "{ctx}: `{s}` is not a valid Lean identifier");
    assert!(
        !FORBIDDEN_LEAN_435_NAMES.contains(&s),
        "{ctx}: `{s}` is a Lean 4.35 forbidden identifier"
    );
}

fn parse_ctor_value<'a>(v: &'a Value, ctx: &str) -> CtorValue<'a> {
    match v {
        Value::String(s) => {
            assert_valid_lean_ident(s, ctx);
            CtorValue {
                ctor: s.as_str(),
                args: &[],
            }
        }
        Value::Object(map) => {
            for key in map.keys() {
                assert!(
                    key == "ctor" || key == "args",
                    "{ctx}: unknown ctor key `{key}` (expected only `ctor` and `args`)"
                );
            }
            let ctor = map
                .get("ctor")
                .and_then(Value::as_str)
                .unwrap_or_else(|| panic!("{ctx}: ctor object must have string `ctor` key"));
            assert_valid_lean_ident(ctor, &format!("{ctx}.ctor"));
            let args = map
                .get("args")
                .and_then(Value::as_array)
                .unwrap_or_else(|| panic!("{ctx}: ctor object must have array `args` key"));
            CtorValue {
                ctor,
                args: args.as_slice(),
            }
        }
        other => panic!(
            "{ctx}: expected ctor identifier string or {{\"ctor\": ..., \"args\": [...]}} object, got {other}"
        ),
    }
}

type CtorArityMap = BTreeMap<(Vec<(String, usize)>, String), usize>;

fn validate_ctor_value(
    v: &Value,
    ctx: &str,
    nested: bool,
    parent_path: &[(String, usize)],
    seen_arities: &mut CtorArityMap,
    declared_arities: Option<&BTreeMap<String, usize>>,
) {
    let parsed = parse_ctor_value(v, ctx);
    let arity = parsed.args.len();
    if !nested && let Some(declared) = declared_arities {
        let expected_arity = declared.get(parsed.ctor).unwrap_or_else(|| {
            let keys: Vec<&str> = declared.keys().map(String::as_str).collect();
            panic!(
                "{ctx}: constructor `{}` is not in declared ctor_arities {keys:?}",
                parsed.ctor
            )
        });
        assert_eq!(
            arity, *expected_arity,
            "{ctx}: constructor `{}` expects {expected_arity} arg(s), got {arity}",
            parsed.ctor
        );
    }

    let key = (parent_path.to_vec(), parsed.ctor.to_owned());
    if let Some(&prev) = seen_arities.get(&key) {
        assert_eq!(
            arity, prev,
            "{ctx}: constructor `{}` arity mismatch (previously saw {prev} arg(s), got {arity})",
            parsed.ctor
        );
    } else {
        seen_arities.insert(key, arity);
    }

    for (idx, arg) in parsed.args.iter().enumerate() {
        let arg_ctx = format!("{ctx}.args[{idx}]");
        match arg {
            Value::Bool(_) => {}
            Value::Number(_) if value_as_i128(arg).is_some() => {}
            Value::String(_) | Value::Object(_) => {
                let mut child_path = parent_path.to_vec();
                child_path.push((parsed.ctor.to_owned(), idx));
                validate_ctor_value(arg, &arg_ctx, true, &child_path, seen_arities, None);
            }
            other => panic!(
                "{arg_ctx}: unsupported ctor arg {other} (expected enum identifier string, nested ctor object, bool, or int)"
            ),
        }
    }
}

impl VectorFile {
    /// Parse and validate a `decision-vectors/1` JSON document.
    pub fn from_json(text: &str) -> Self {
        let parsed: Self = serde_json::from_str(text)
            .unwrap_or_else(|err| panic!("invalid decision-vectors JSON: {err}"));
        assert_eq!(
            parsed.schema_version, SUPPORTED_SCHEMA_VERSION,
            "unsupported decision-vectors schema_version {}",
            parsed.schema_version
        );
        assert!(
            parsed.lean_module.starts_with("QCore."),
            "lean_module `{}` must start with `QCore.`",
            parsed.lean_module
        );
        assert!(
            parsed.lean_audit.starts_with("Audit") && parsed.lean_audit.ends_with(".lean"),
            "lean_audit `{}` must be `Audit*.lean`",
            parsed.lean_audit
        );
        assert!(
            !parsed.tables.is_empty(),
            "decision-vectors file for `{}` must contain at least one table",
            parsed.module
        );
        let mut seen_tables = BTreeSet::new();
        for table in &parsed.tables {
            assert!(
                matches!(table.call_style.as_str(), "struct" | "args" | "data"),
                "table `{}` in `{}` has unsupported call_style `{}`",
                table.name,
                parsed.module,
                table.call_style
            );
            assert!(
                !table.lean_output_type.is_empty(),
                "table `{}` in `{}` must name lean_output_type",
                table.name,
                parsed.module
            );
            if table.call_style == "data" {
                assert!(
                    table.lean_fn.is_none(),
                    "data-only table `{}` in `{}` must not specify lean_fn",
                    table.name,
                    parsed.module
                );
                assert!(
                    table.lean_input_type.is_none(),
                    "data-only table `{}` in `{}` must not specify lean_input_type",
                    table.name,
                    parsed.module
                );
            } else {
                assert!(
                    table.lean_fn.as_deref().is_some_and(|s| !s.is_empty()),
                    "table `{}` in `{}` must name lean_fn",
                    table.name,
                    parsed.module
                );
            }
            assert!(
                matches!(
                    table.output_kind.as_str(),
                    "bool" | "enum" | "ctor" | "nat" | "int" | "pair_int"
                ),
                "table `{}` in `{}` has unsupported output_kind `{}`",
                table.name,
                parsed.module,
                table.output_kind
            );
            if let Some(arities) = &table.output_ctor_arities {
                assert_eq!(
                    table.output_kind, "ctor",
                    "table `{}` in `{}`: output_ctor_arities is only valid when output_kind is `ctor`",
                    table.name, parsed.module
                );
                assert!(
                    !arities.is_empty(),
                    "table `{}` in `{}`: output_ctor_arities must be non-empty",
                    table.name,
                    parsed.module
                );
                for name in arities.keys() {
                    assert_valid_lean_ident(
                        name,
                        &format!("table `{}`.output_ctor_arities", table.name),
                    );
                }
            }
            for field in &table.fields {
                assert!(
                    matches!(
                        field.lean_kind.as_str(),
                        "bool"
                            | "option_bool"
                            | "enum"
                            | "ctor"
                            | "nat"
                            | "int"
                            | "pair_int"
                            | "string"
                            | "list_enum"
                            | "list_pair_bool_enum"
                            | "list_pair_int_bool"
                    ),
                    "table `{}` field `{}` has unsupported lean_kind `{}`",
                    table.name,
                    field.name,
                    field.lean_kind
                );
                if let Some(arities) = &field.ctor_arities {
                    assert_eq!(
                        field.lean_kind, "ctor",
                        "table `{}` field `{}`: ctor_arities is only valid when lean_kind is `ctor`",
                        table.name, field.name
                    );
                    assert!(
                        !arities.is_empty(),
                        "table `{}` field `{}`: ctor_arities must be non-empty",
                        table.name,
                        field.name
                    );
                    for name in arities.keys() {
                        assert_valid_lean_ident(
                            name,
                            &format!("table `{}` field `{}`.ctor_arities", table.name, field.name),
                        );
                    }
                }
            }
            assert!(
                seen_tables.insert(table.name.as_str()),
                "duplicate table `{}` in `{}`",
                table.name,
                parsed.module
            );
            assert!(
                !table.vectors.is_empty(),
                "table `{}` in `{}` must contain at least one vector",
                table.name,
                parsed.module
            );
            if let Some(expected_count) = table.expected_count {
                assert!(
                    expected_count > 0,
                    "table `{}` in `{}` expected_count must be positive",
                    table.name,
                    parsed.module
                );
                assert_eq!(
                    table.vectors.len(),
                    expected_count,
                    "table `{}` in `{}` expected_count mismatch",
                    table.name,
                    parsed.module
                );
            }
            let expected_fields: BTreeSet<&str> =
                table.fields.iter().map(|f| f.name.as_str()).collect();
            let mut seen_ids = BTreeSet::new();
            let mut seen_field_arities: BTreeMap<&str, CtorArityMap> = BTreeMap::new();
            let mut seen_output_arities: CtorArityMap = BTreeMap::new();
            for row in &table.vectors {
                assert!(
                    seen_ids.insert(row.id.as_str()),
                    "duplicate vector id `{}` in table `{}`",
                    row.id,
                    table.name
                );
                let actual_fields: BTreeSet<&str> = row.input.keys().map(String::as_str).collect();
                assert_eq!(
                    actual_fields, expected_fields,
                    "vector `{}` in table `{}` has field mismatch",
                    row.id, table.name
                );
                for field in &table.fields {
                    if field.lean_kind == "ctor" {
                        let seen = seen_field_arities.entry(field.name.as_str()).or_default();
                        validate_ctor_value(
                            &row.input[&field.name],
                            &format!(
                                "table `{}` vector `{}`.input.{}",
                                table.name, row.id, field.name
                            ),
                            false,
                            &[],
                            seen,
                            field.ctor_arities.as_ref(),
                        );
                    }
                }
                if table.output_kind == "ctor" {
                    validate_ctor_value(
                        &row.expected,
                        &format!("table `{}` vector `{}`.expected", table.name, row.id),
                        false,
                        &[],
                        &mut seen_output_arities,
                        table.output_ctor_arities.as_ref(),
                    );
                }
            }
        }
        parsed
    }

    /// Look up a table by name, panicking fail-closed if absent.
    #[allow(dead_code)]
    pub fn table(&self, table_name: &str) -> &VectorTable {
        self.tables
            .iter()
            .find(|t| t.name == table_name)
            .unwrap_or_else(|| {
                panic!(
                    "table `{table_name}` not found in decision-vectors file `{}`",
                    self.module
                )
            })
    }

    /// Evaluate every row of a single `table_name` without requiring every other
    /// table in the file to be exercised in the same test (for multi-consumer
    /// vector files).
    #[allow(dead_code)]
    pub fn assert_table<'a, T, E>(
        &'a self,
        table_name: &str,
        mut eval: impl FnMut(&'a VectorRow) -> T,
        mut decode_expected: impl FnMut(&'a VectorRow) -> E,
    ) -> Vec<T>
    where
        T: PartialEq<E> + Debug,
        E: Debug,
    {
        let table = self.table(table_name);
        let mut results = Vec::with_capacity(table.vectors.len());
        for row in &table.vectors {
            let actual = eval(row);
            let expected = decode_expected(row);
            assert_eq!(
                actual, expected,
                "decision vector mismatch in `{}.{}` id `{}`",
                self.module, table_name, row.id
            );
            results.push(actual);
        }
        results
    }

    /// Create an exhaustive table-checking harness for this vector file.
    #[allow(dead_code)]
    pub fn harness(&self) -> VectorHarness<'_> {
        VectorHarness {
            file: self,
            exercised: BTreeSet::new(),
        }
    }
}

/// Stateful harness ensuring every table in a `VectorFile` is checked.
#[allow(dead_code)]
pub struct VectorHarness<'a> {
    file: &'a VectorFile,
    exercised: BTreeSet<String>,
}

impl<'a> VectorHarness<'a> {
    /// Evaluate every row of `table_name`, asserting equality against the decoded
    /// expected value and returning the evaluated outputs in table order.
    #[allow(dead_code)]
    pub fn assert_table<T, E>(
        &mut self,
        table_name: &str,
        mut eval: impl FnMut(&'a VectorRow) -> T,
        mut decode_expected: impl FnMut(&'a VectorRow) -> E,
    ) -> Vec<T>
    where
        T: PartialEq<E> + Debug,
        E: Debug,
    {
        let table = self
            .file
            .tables
            .iter()
            .find(|t| t.name == table_name)
            .unwrap_or_else(|| {
                panic!(
                    "table `{table_name}` not found in decision-vectors file `{}`",
                    self.file.module
                )
            });
        assert!(
            self.exercised.insert(table_name.to_owned()),
            "table `{table_name}` in `{}` was exercised more than once",
            self.file.module
        );
        let mut results = Vec::with_capacity(table.vectors.len());
        for row in &table.vectors {
            let actual = eval(row);
            let expected = decode_expected(row);
            assert_eq!(
                actual, expected,
                "decision vector mismatch in `{}.{}` id `{}`",
                self.file.module, table_name, row.id
            );
            results.push(actual);
        }
        results
    }

    /// Assert that every table in the vector file was exercised.
    #[allow(dead_code)]
    pub fn finish(self) {
        let all_tables: BTreeSet<&str> = self.file.tables.iter().map(|t| t.name.as_str()).collect();
        let exercised: BTreeSet<&str> = self.exercised.iter().map(String::as_str).collect();
        let missed: Vec<&str> = all_tables.difference(&exercised).copied().collect();
        assert!(
            missed.is_empty(),
            "decision-vectors file `{}` has unexercised table(s): {missed:?}",
            self.file.module
        );
    }
}
