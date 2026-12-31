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

//! The layout of an imported C struct, read by the recorded compiler (card
//! `W48-QR-C-STRUCT-IMPORT`, `source.ffi.v1`).
//!
//! A `.qr` file's `struct! { type T = c"struct TAG" from "H"; fields { … } }`
//! never states a layout. This module asks the compiler for one:
//!
//! 1. The header reference resolves against the declaring source file's own
//!    directory — one candidate path, no search, no fallback (the
//!    `HEADER-CLI-RELATIVE` precedent) — and its bytes are digested.
//! 2. The running Clang must be the **recorded** compiler: the first line of
//!    its `--version` equal to the recorded target's `compiler`, and its
//!    `-dumpmachine` equal to the recorded `triple` (the P-RECORDED-COMPILER
//!    discipline). Otherwise nothing is read.
//! 3. A probe translation unit includes the header by its resolved path and
//!    declares one probe object of each §G02t C11 spelling. The typed AST
//!    (`-ast-dump=json`, filtered to names containing the tag) gives the
//!    record's members, their written and canonical types, and every
//!    attribute; `-fdump-record-layouts-complete` gives the offsets, the size
//!    and the alignment. The two readings must name the same members in the
//!    same order.
//!
//! Every shape this reader does not state is refused rather than
//! approximated: no complete definition of `struct TAG` (an unknown tag), a
//! union, a bit-field, a flexible array member, an anonymous member, and any
//! attribute on the record or a member other than the admitted layout
//! attributes (`PackedAttr`, `AlignedAttr`, `#pragma pack`'s
//! `MaxFieldAlignmentAttr`, card `W48-QR-FFI-LAYOUT-ATTRIBUTES`). A member of
//! a type with no §G02t equivalent is **read**, with an empty equivalence list:
//! the `.qr` side may leave it unlisted, as opaque bytes, and the core refuses
//! it only if listed.
//!
//! Premises stated, not proved (trust boundary 28): P-RECORDED-COMPILER (the
//! compiler at the discovered path with the recorded version reports the
//! layout it uses when it compiles the emitted C) and that the header on disk
//! when the C is built is the one read here — the second is discharged at
//! build time by the emitted `_Static_assert`s, not here.

use std::path::Path;
use std::process::Stdio;

use qcore_core::ffi::{CFieldFact, CFieldShape, CStructFacts, parse_c_struct_spelling};
use qcore_core::scalar_types::{self as st, ScalarType};
use serde_json::Value;

/// Record- and member-level layout attributes whose resulting byte offsets,
/// size, and alignment are stated by Clang's record-layout dump (card
/// `W48-QR-FFI-LAYOUT-ATTRIBUTES`).
const ADMITTED_LAYOUT_ATTRS: &[&str] = &["PackedAttr", "AlignedAttr", "MaxFieldAlignmentAttr"];

fn is_packing_attr(attr_kind: &str) -> bool {
    matches!(attr_kind, "PackedAttr" | "MaxFieldAlignmentAttr")
}

/// One struct to read.
#[derive(Clone, Debug)]
pub struct StructLayoutRequest<'a> {
    pub tag: &'a str,
    /// The header reference exactly as the source wrote it.
    pub header: &'a str,
    /// The directory of the source file that declared the import.
    pub source_directory: &'a Path,
    /// The recorded target's `compiler` and `triple`.
    pub recorded_compiler: &'a str,
    pub recorded_triple: &'a str,
}

/// Why no layout was read. Every variant is a `Q063` refusal: the header or
/// its compile context does not resolve, or the struct is outside what this
/// reader states.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayoutReadRefusal(pub String);

impl std::fmt::Display for LayoutReadRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn refuse(message: impl Into<String>) -> LayoutReadRefusal {
    LayoutReadRefusal(message.into())
}

fn probe_name(tag: &str, ty: ScalarType) -> String {
    format!("{tag}__qcore_ffi_probe_{}", ty.name())
}

fn elem_probe_name(tag: &str, field: &str) -> String {
    format!("{tag}__qcore_ffi_elem_{field}")
}

/// Parse a single-dimensional constant array spelling such as `uint8_t[4]` or
/// `unsigned char [4]`. Multi-dimensional arrays (`T[2][4]`) and flexible
/// arrays (`T[]`) return `None`.
fn parse_c_constant_array(ty: &str) -> Option<(&str, u64)> {
    let trimmed = ty.trim();
    let without_close = trimmed.strip_suffix(']')?;
    let (elem, len_str) = without_close.rsplit_once('[')?;
    if elem.contains('[') || elem.contains(']') || len_str.is_empty() {
        return None;
    }
    if !len_str.chars().all(|ch| ch.is_ascii_digit()) {
        return None;
    }
    let len = len_str.parse::<u64>().ok()?;
    Some((elem.trim(), len))
}

/// Run the discovered Clang over `source` on standard input with `flags`,
/// from `directory`.
fn clang(directory: &Path, flags: &[&str], source: &str) -> Result<String, LayoutReadRefusal> {
    use std::io::Write;
    let mut command = crate::clang::command().map_err(refuse)?;
    command
        .current_dir(directory)
        .args(["-x", "c", "-std=c11", "-fsyntax-only"])
        .args(flags)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| refuse(format!("the recorded compiler could not be run: {error}")))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| refuse("Clang stdin unavailable"))?;
    let output = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(source.as_bytes()));
        let output = child.wait_with_output();
        let written = writer
            .join()
            .map_err(|_| refuse("Clang input writer panicked"))?;
        written.map_err(|error| refuse(format!("Clang input failed: {error}")))?;
        output.map_err(|error| refuse(format!("Clang failed: {error}")))
    })?;
    if !output.status.success() {
        return Err(refuse(format!(
            "the recorded compiler rejected the header's compile context: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    String::from_utf8(output.stdout)
        .map_err(|error| refuse(format!("Clang output is not text: {error}")))
}

/// The canonical spelling of a typed-AST node's type.
fn canonical(node: &Value) -> Option<(String, String)> {
    let ty = node.get("type")?;
    let written = ty.get("qualType")?.as_str()?.to_owned();
    let canonical = ty
        .get("desugaredQualType")
        .and_then(Value::as_str)
        .map_or_else(|| written.clone(), str::to_owned);
    Some((written, canonical))
}

fn kind(node: &Value) -> &str {
    node.get("kind").and_then(Value::as_str).unwrap_or("")
}

fn inner(node: &Value) -> &[Value] {
    node.get("inner")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// One record's layout as the dump states it: `(name, offset)` of each direct
/// member in order, the size and the alignment.
type DumpedLayout = (Vec<(String, u64)>, u64, u64);

/// Direct members of `struct TAG` from Clang's record-layout dump:
/// `(name, offset)` in order, and `(size, align)`.
fn parse_layout(dump: &str, tag: &str) -> Result<DumpedLayout, LayoutReadRefusal> {
    let header = format!("struct {tag}");
    let mut found = None;
    for section in dump.split("*** Dumping AST Record Layout").skip(1) {
        let mut lines = section.lines().filter(|line| !line.trim().is_empty());
        let Some(first) = lines.next() else {
            continue;
        };
        if first.split_once('|').map(|(_, rest)| rest.trim()) != Some(header.as_str()) {
            continue;
        }
        if found.is_some() {
            return Err(refuse(format!(
                "the recorded compiler dumps two layouts of `{header}`"
            )));
        }
        let mut members = Vec::new();
        let mut size_align = None;
        for line in lines {
            let (offset, rest) = line
                .split_once('|')
                .ok_or_else(|| refuse(format!("unreadable layout line `{line}`")))?;
            if let Some(tail) = rest.trim().strip_prefix("[sizeof=") {
                let mut parts = tail.trim_end_matches(']').split(", ");
                let size = parts.next().and_then(|part| part.parse::<u64>().ok());
                let align = parts
                    .find_map(|part| part.strip_prefix("align="))
                    .and_then(|part| part.trim_end_matches(']').parse::<u64>().ok());
                size_align = size.zip(align);
                break;
            }
            let rest = rest
                .strip_prefix(' ')
                .ok_or_else(|| refuse(format!("unreadable layout line `{line}`")))?;
            // A direct member is indented by exactly two spaces.
            if !(rest.starts_with("  ") && !rest.starts_with("   ")) {
                continue;
            }
            let offset = offset.trim();
            let offset: u64 = offset.parse().map_err(|_| {
                refuse(format!(
                    "`{header}` has a member at `{offset}`, a bit position this reader does not state"
                ))
            })?;
            let name = rest
                .split_whitespace()
                .last()
                .ok_or_else(|| refuse(format!("unreadable layout line `{line}`")))?;
            members.push((name.to_owned(), offset));
        }
        let (size, align) =
            size_align.ok_or_else(|| refuse(format!("the layout of `{header}` states no size")))?;
        found = Some((members, size, align));
    }
    found.ok_or_else(|| {
        refuse(format!(
            "the recorded compiler lays out no complete `{header}`"
        ))
    })
}

/// The running Clang's `(first --version line, -dumpmachine)`: what a builder
/// records as the target's `compiler` and `triple` when this Clang is the one
/// that builds the emitted C.
///
/// # Errors
///
/// When no Clang is discoverable.
pub fn running_compiler() -> Result<(String, String), String> {
    let identity = crate::clang::ClangIdentity::capture()?;
    Ok((
        identity
            .version()
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_owned(),
        identity.target().to_owned(),
    ))
}

/// Read `struct TAG`'s layout from `H` under the recorded compiler.
///
/// # Errors
///
/// A [`LayoutReadRefusal`] for every header, compile context or struct shape
/// this reader cannot state.
pub fn read_struct_layout(
    request: &StructLayoutRequest<'_>,
) -> Result<CStructFacts, LayoutReadRefusal> {
    let tag = request.tag;
    let header = request.source_directory.join(request.header);
    let bytes = std::fs::read(&header).map_err(|error| {
        refuse(format!(
            "the header `{}` does not resolve: `{}` is unreadable ({error}); a header resolves against the importing file's own directory, with no search",
            request.header,
            header.display()
        ))
    })?;
    let header_path = header.canonicalize().map_err(|error| {
        refuse(format!(
            "the header `{}` does not resolve: {error}",
            request.header
        ))
    })?;
    let directory = header_path
        .parent()
        .ok_or_else(|| refuse("the header has no directory"))?
        .to_owned();
    let path_text = header_path
        .to_str()
        .ok_or_else(|| refuse("the header path is not UTF-8"))?
        .to_owned();
    // Header names do not interpret C string escapes. Windows Clang accepts
    // native backslashes, including the resolved verbatim path prefix. Keep
    // that spelling so the probe and retained identity refer to the same path.
    if path_text.contains(['"', '\r', '\n']) || (!cfg!(windows) && path_text.contains('\\')) {
        return Err(refuse("the header path cannot be spelled in an `#include`"));
    }
    let identity = crate::clang::ClangIdentity::capture()
        .map_err(|error| refuse(format!("the recorded compiler is unavailable: {error}")))?;
    let running = identity.version().lines().next().unwrap_or("").trim();
    if running != request.recorded_compiler.trim()
        || identity.target() != request.recorded_triple.trim()
    {
        return Err(refuse(format!(
            "the running compiler is `{running}` for `{}`, not the recorded `{}` for `{}`; a layout is read only by the recorded compiler",
            identity.target(),
            request.recorded_compiler,
            request.recorded_triple
        )));
    }
    let mut probe =
        String::from("#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n");
    probe.push_str(&format!("#include \"{path_text}\"\n"));
    // Card `W48-QR-FLOATING-POINT` + `W48-QRLIB-LONG-SPELLING`: floats and
    // `c_long`/`c_ulong` are probed too.
    for ty in st::ALL.into_iter().chain(st::FLOATS).chain(st::C_LONG) {
        probe.push_str(&format!(
            "extern {} {};\n",
            st::c_type(ty),
            probe_name(tag, ty)
        ));
    }
    let include = directory
        .to_str()
        .ok_or_else(|| refuse("the header directory is not UTF-8"))?;
    let ast = clang(
        &directory,
        &[
            "-I",
            include,
            "-Xclang",
            "-ast-dump=json",
            "-Xclang",
            "-ast-dump-filter",
            "-Xclang",
            tag,
        ],
        &probe,
    )?;
    let dump = clang(
        &directory,
        &["-I", include, "-Xclang", "-fdump-record-layouts-complete"],
        &probe,
    )?;
    let mut nodes = Vec::new();
    let mut stream = serde_json::Deserializer::from_str(&ast).into_iter::<Value>();
    for node in &mut stream {
        nodes.push(node.map_err(|error| refuse(format!("unsupported Clang AST JSON: {error}")))?);
    }
    // The canonical type of every §G02t spelling under this compiler.
    let mut spellings = Vec::new();
    for ty in st::ALL.into_iter().chain(st::FLOATS).chain(st::C_LONG) {
        let name = probe_name(tag, ty);
        let node = nodes
            .iter()
            .find(|node| {
                kind(node) == "VarDecl" && node.get("name").and_then(Value::as_str) == Some(&name)
            })
            .ok_or_else(|| {
                refuse(format!(
                    "the probe for `{ty}` is missing from the typed AST"
                ))
            })?;
        let (_, canonical_type) =
            canonical(node).ok_or_else(|| refuse(format!("the probe for `{ty}` has no type")))?;
        spellings.push((ty, canonical_type));
    }
    let records: Vec<&Value> = nodes
        .iter()
        .filter(|node| {
            kind(node) == "RecordDecl" && node.get("name").and_then(Value::as_str) == Some(tag)
        })
        .collect();
    let Some(record) = records
        .iter()
        .find(|node| node.get("completeDefinition").and_then(Value::as_bool) == Some(true))
    else {
        return Err(refuse(format!(
            "`struct {tag}` has no complete definition in `{}` under the recorded compiler: an unknown or incomplete tag",
            request.header
        )));
    };
    if record.get("tagUsed").and_then(Value::as_str) != Some("struct") {
        return Err(refuse(format!(
            "`{tag}` is a union, not a struct: a union has no field-by-field layout to import"
        )));
    }
    let mut members = Vec::new();
    let mut packed = false;
    for node in inner(record) {
        match kind(node) {
            "FieldDecl" => {
                let Some(name) = node.get("name").and_then(Value::as_str) else {
                    return Err(refuse(format!(
                        "`struct {tag}` has an anonymous member, which this reader does not state"
                    )));
                };
                if node.get("isBitfield").and_then(Value::as_bool) == Some(true) {
                    return Err(refuse(format!(
                        "`struct {tag}` has a bit-field `{name}`, whose storage this reader does not state"
                    )));
                }
                for child in inner(node) {
                    let attr = kind(child);
                    if attr.ends_with("Attr") {
                        if ADMITTED_LAYOUT_ATTRS.contains(&attr) {
                            if is_packing_attr(attr) {
                                packed = true;
                            }
                        } else {
                            return Err(refuse(format!(
                                "member `{name}` of `struct {tag}` carries `{attr}`, an attribute this reader does not state"
                            )));
                        }
                    }
                }
                let (written, canonical_type) = canonical(node).ok_or_else(|| {
                    refuse(format!("member `{name}` of `struct {tag}` has no type"))
                })?;
                if canonical_type.ends_with("[]") {
                    return Err(refuse(format!(
                        "`struct {tag}` has a flexible array member `{name}`, whose extent is not part of the layout"
                    )));
                }
                let scalars = spellings
                    .iter()
                    .filter(|(_, spelling)| *spelling == canonical_type)
                    .map(|(ty, _)| *ty)
                    .collect();
                members.push((name.to_owned(), written, canonical_type, scalars));
            }
            // A nested type definition is a type, not a member.
            "RecordDecl" | "EnumDecl" => {}
            "IndirectFieldDecl" => {
                return Err(refuse(format!(
                    "`struct {tag}` has an anonymous member, which this reader does not state"
                )));
            }
            other if other.ends_with("Attr") => {
                if ADMITTED_LAYOUT_ATTRS.contains(&other) {
                    if is_packing_attr(other) {
                        packed = true;
                    }
                } else {
                    return Err(refuse(format!(
                        "`struct {tag}` carries `{other}`, an attribute this reader does not state"
                    )));
                }
            }
            other => {
                return Err(refuse(format!(
                    "`struct {tag}` contains `{other}`, which this reader does not state"
                )));
            }
        }
    }
    let (layout, size, align) = parse_layout(&dump, tag)?;
    if layout.len() != members.len()
        || layout
            .iter()
            .zip(&members)
            .any(|((laid, _), (member, ..))| laid != member)
    {
        return Err(refuse(format!(
            "the typed AST and the record layout of `struct {tag}` name different members"
        )));
    }
    // Card `W48-QR-FFI-NESTED-AND-ARRAY-FIELDS`: resolve canonical element
    // types for any fixed-length C array members via one follow-up Clang probe.
    let array_fields: Vec<(String, u64)> = members
        .iter()
        .filter_map(|(name, _, canonical_type, _)| {
            parse_c_constant_array(canonical_type)
                .filter(|(_, len)| *len > 0)
                .map(|(_, len)| (name.clone(), len))
        })
        .collect();
    let mut array_elem_canonical: std::collections::BTreeMap<String, String> =
        std::collections::BTreeMap::new();
    if !array_fields.is_empty() {
        let mut elem_probe =
            String::from("#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n");
        elem_probe.push_str(&format!("#include \"{path_text}\"\n"));
        for (field_name, _) in &array_fields {
            elem_probe.push_str(&format!(
                "extern __typeof__(((struct {tag} *)0)->{field_name}[0]) {};\n",
                elem_probe_name(tag, field_name)
            ));
        }
        let filter = format!("{tag}__qcore_ffi_elem_");
        let elem_ast = clang(
            &directory,
            &[
                "-I",
                include,
                "-Xclang",
                "-ast-dump=json",
                "-Xclang",
                "-ast-dump-filter",
                "-Xclang",
                &filter,
            ],
            &elem_probe,
        )?;
        let mut elem_nodes = Vec::new();
        let mut elem_stream = serde_json::Deserializer::from_str(&elem_ast).into_iter::<Value>();
        for node in &mut elem_stream {
            elem_nodes.push(
                node.map_err(|error| refuse(format!("unsupported Clang AST JSON: {error}")))?,
            );
        }
        for (field_name, _) in &array_fields {
            let probe_id = elem_probe_name(tag, field_name);
            if let Some(node) = elem_nodes.iter().find(|node| {
                kind(node) == "VarDecl"
                    && node.get("name").and_then(Value::as_str) == Some(probe_id.as_str())
            }) && let Some((_, elem_canon)) = canonical(node)
            {
                array_elem_canonical.insert(field_name.clone(), elem_canon);
            }
        }
    }
    let fields = members
        .into_iter()
        .zip(layout)
        .map(
            |((name, written_type, canonical_type, scalars), (_, offset))| {
                let shape = if let Some(nested_tag) = parse_c_struct_spelling(&canonical_type) {
                    if let Ok((_, nested_size, _)) = parse_layout(&dump, nested_tag) {
                        CFieldShape::NestedStruct {
                            tag: nested_tag.to_owned(),
                            size: nested_size,
                        }
                    } else {
                        CFieldShape::ScalarOrOpaque
                    }
                } else if let Some((_, length)) = parse_c_constant_array(&canonical_type) {
                    if length == 0 {
                        CFieldShape::FixedArray {
                            element_scalars: Vec::new(),
                            length: 0,
                        }
                    } else {
                        let element_scalars = array_elem_canonical
                            .get(&name)
                            .map(|elem_canon| {
                                spellings
                                    .iter()
                                    .filter(|(_, spelling)| spelling == elem_canon)
                                    .map(|(ty, _)| *ty)
                                    .collect()
                            })
                            .unwrap_or_default();
                        CFieldShape::FixedArray {
                            element_scalars,
                            length,
                        }
                    }
                } else {
                    CFieldShape::ScalarOrOpaque
                };
                CFieldFact {
                    name,
                    offset,
                    written_type,
                    canonical_type,
                    scalars,
                    shape,
                }
            },
        )
        .collect();
    Ok(CStructFacts {
        tag: tag.to_owned(),
        size,
        align,
        fields,
        header: request.header.to_owned(),
        header_path: path_text,
        header_directory: include.to_owned(),
        header_sha256: qcore_schemas::digest::sha256_hex(&bytes),
        compiler: running.to_owned(),
        triple: identity.target().to_owned(),
        packed,
    })
}

// ---------------------------------------------------------------------------
// Card W48-QRLIB-HEADER-DECLARATIONS: C function declaration probe for .qrlib
// ---------------------------------------------------------------------------

/// One explicit external C function declaration read from a manifest header by
/// the recorded compiler's typed AST.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeaderFunctionDecl {
    pub name: String,
    /// Return type spelling from Clang's AST.
    pub return_type: String,
    /// Parameter type spellings from Clang's AST, in order.
    pub parameter_types: Vec<String>,
    /// Whether the declaration is variadic (`...`).
    pub variadic: bool,
    /// Whether the declaration has a C prototype (`false` for K&R `T f()`).
    pub has_prototype: bool,
    /// Full function type spelling from Clang's AST.
    pub signature: String,
}

/// One bound contract's expected C signature, projected from QCore §G02t /
/// struct types via `EntryType::c_spelling()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedCFunction<'a> {
    pub symbol: &'a str,
    pub parameters: Vec<String>,
    pub result: String,
}

/// Why a manifest header's C declarations do not agree with the bound
/// contracts (card `W48-QRLIB-HEADER-DECLARATIONS`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderDeclRefusal {
    /// The recorded compiler is unavailable/mismatched or could not parse the
    /// header.
    UnreadableHeader { header: String, reason: String },
    /// A bound function has no explicit external `FunctionDecl` in the header.
    MissingDeclaration { symbol: String, header: String },
    /// A bound function is declared without a C prototype (e.g. `int f()`).
    UnprototypedDeclaration { symbol: String, header: String },
    /// A bound function is variadic in the header; contracts are non-variadic.
    VariadicMismatch { symbol: String, header: String },
    /// The header's parameter count disagrees with the contract.
    ParameterCountMismatch {
        symbol: String,
        header: String,
        header_count: usize,
        contract_count: usize,
    },
    /// The header's return type disagrees with the contract.
    ReturnTypeMismatch {
        symbol: String,
        header: String,
        header_type: String,
        contract_type: String,
    },
    /// A parameter type in the header disagrees with the contract.
    ParameterTypeMismatch {
        symbol: String,
        header: String,
        index: usize,
        header_type: String,
        contract_type: String,
    },
    /// The header's C11 function signature disagrees with the contract.
    SignatureMismatch {
        symbol: String,
        header: String,
        header_signature: String,
        contract_signature: String,
    },
}

impl std::fmt::Display for HeaderDeclRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnreadableHeader { header, reason } => {
                write!(f, "header `{header}` cannot be read: {reason}")
            }
            Self::MissingDeclaration { symbol, header } => {
                write!(f, "`{symbol}` is not declared in header `{header}`")
            }
            Self::UnprototypedDeclaration { symbol, header } => write!(
                f,
                "`{symbol}` is declared without a C prototype in header `{header}`"
            ),
            Self::VariadicMismatch { symbol, header } => write!(
                f,
                "`{symbol}` is variadic in header `{header}`, but the contract is non-variadic"
            ),
            Self::ParameterCountMismatch {
                symbol,
                header,
                header_count,
                contract_count,
            } => write!(
                f,
                "`{symbol}` takes {header_count} parameter(s) in header `{header}`, but the contract declares {contract_count}"
            ),
            Self::ReturnTypeMismatch {
                symbol,
                header,
                header_type,
                contract_type,
            } => write!(
                f,
                "`{symbol}` returns `{header_type}` in header `{header}`, but the contract expects `{contract_type}`"
            ),
            Self::ParameterTypeMismatch {
                symbol,
                header,
                index,
                header_type,
                contract_type,
            } => write!(
                f,
                "`{symbol}` parameter {index} has type `{header_type}` in header `{header}`, but the contract expects `{contract_type}`"
            ),
            Self::SignatureMismatch {
                symbol,
                header,
                header_signature,
                contract_signature,
            } => write!(
                f,
                "`{symbol}` has signature `{header_signature}` in header `{header}`, but the contract expects `{contract_signature}`"
            ),
        }
    }
}

impl std::error::Error for HeaderDeclRefusal {}

struct TempHeaderDir(std::path::PathBuf);

impl Drop for TempHeaderDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct HeaderProbeContext {
    include_line: String,
    directory: std::path::PathBuf,
    include_dir: Option<String>,
    _temp_guard: Option<TempHeaderDir>,
}

fn prepare_header_probe_context(
    header_reference: &str,
    header_bytes: &[u8],
    includes: &[(&str, &[u8])],
) -> Result<HeaderProbeContext, HeaderDeclRefusal> {
    let unreadable = |reason: String| HeaderDeclRefusal::UnreadableHeader {
        header: header_reference.to_owned(),
        reason,
    };

    // System header form: `<math.h>`, `<sys/types.h>`, etc.
    if let Some(inner_name) = header_reference
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix('>'))
    {
        if inner_name.is_empty()
            || inner_name.contains(['<', '>', '"', '\r', '\n'])
            || (!cfg!(windows) && inner_name.contains('\\'))
        {
            return Err(unreadable(
                "the system header reference cannot be spelled in an `#include`".into(),
            ));
        }
        let directory = std::env::current_dir()
            .map_err(|error| unreadable(format!("cannot determine working directory: {error}")))?;
        return Ok(HeaderProbeContext {
            include_line: format!("#include <{inner_name}>\n"),
            directory,
            include_dir: None,
            _temp_guard: None,
        });
    }

    // Existing file on disk (absolute or relative to current directory): include
    // by canonical path with its parent directory on `-I` so sibling includes
    // resolve identically to a real build.
    let path = Path::new(header_reference);
    if path.is_file() {
        let canonical_path = path
            .canonicalize()
            .map_err(|error| unreadable(format!("header path does not resolve: {error}")))?;
        let directory = canonical_path
            .parent()
            .ok_or_else(|| unreadable("the header has no parent directory".into()))?
            .to_owned();
        let path_text = canonical_path
            .to_str()
            .ok_or_else(|| unreadable("the header path is not UTF-8".into()))?
            .to_owned();
        if path_text.contains(['"', '\r', '\n']) || (!cfg!(windows) && path_text.contains('\\')) {
            return Err(unreadable(
                "the header path cannot be spelled in an `#include`".into(),
            ));
        }
        let include_dir = directory
            .to_str()
            .ok_or_else(|| unreadable("the header directory is not UTF-8".into()))?
            .to_owned();
        return Ok(HeaderProbeContext {
            include_line: format!("#include \"{path_text}\"\n"),
            directory,
            include_dir: Some(include_dir),
            _temp_guard: None,
        });
    }

    // In-memory or non-CWD-relative header bytes: materialize to a private
    // temporary file so Clang parses the exact digested bytes (including
    // `#pragma once`) without touching the workspace.
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);
    let temp_dir = std::env::temp_dir().join(format!(
        "qcore-hdr-probe-{}-{}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&temp_dir)
        .map_err(|error| unreadable(format!("failed to create header probe directory: {error}")))?;
    let guard = TempHeaderDir(temp_dir.clone());
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| {
            !name.is_empty()
                && !name.contains(['/', '\\', '"', '\r', '\n'])
                && *name != "."
                && *name != ".."
        })
        .unwrap_or("header.h");
    let temp_file = temp_dir.join(file_name);
    std::fs::write(&temp_file, header_bytes)
        .map_err(|error| unreadable(format!("failed to write header probe file: {error}")))?;
    for (spelling, inc_bytes) in includes {
        if let Some(rel) = spelling
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .filter(|rel| {
                !rel.is_empty()
                    && !rel.starts_with('/')
                    && !rel.contains('\\')
                    && !rel.split('/').any(|seg| seg == "..")
            })
        {
            let target = temp_dir.join(rel);
            if let Some(parent) = target.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(&target, inc_bytes).map_err(|error| {
                unreadable(format!(
                    "failed to write header include probe file: {error}"
                ))
            })?;
        }
    }
    let canonical_file = temp_file
        .canonicalize()
        .map_err(|error| unreadable(format!("header probe path does not resolve: {error}")))?;
    let directory = canonical_file
        .parent()
        .ok_or_else(|| unreadable("the header probe file has no parent directory".into()))?
        .to_owned();
    let path_text = canonical_file
        .to_str()
        .ok_or_else(|| unreadable("the header probe path is not UTF-8".into()))?
        .to_owned();
    if path_text.contains(['"', '\r', '\n']) || (!cfg!(windows) && path_text.contains('\\')) {
        return Err(unreadable(
            "the header probe path cannot be spelled in an `#include`".into(),
        ));
    }
    let include_dir = directory
        .to_str()
        .ok_or_else(|| unreadable("the header probe directory is not UTF-8".into()))?
        .to_owned();
    Ok(HeaderProbeContext {
        include_line: format!("#include \"{path_text}\"\n"),
        directory,
        include_dir: Some(include_dir),
        _temp_guard: Some(guard),
    })
}

fn collect_function_decls(
    nodes: &[Value],
    wanted: &std::collections::BTreeSet<&str>,
    out: &mut std::collections::BTreeMap<String, HeaderFunctionDecl>,
) {
    for node in nodes {
        match kind(node) {
            "LinkageSpecDecl" => {
                collect_function_decls(inner(node), wanted, out);
            }
            "FunctionDecl" => {
                if node.get("isImplicit").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                if node.get("storageClass").and_then(Value::as_str) == Some("static") {
                    continue;
                }
                let Some(name) = node.get("name").and_then(Value::as_str) else {
                    continue;
                };
                if !wanted.contains(name) {
                    continue;
                }
                let Some((qual_type, _)) = canonical(node) else {
                    continue;
                };
                let variadic = node
                    .get("variadic")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mut parameter_types = Vec::new();
                for child in inner(node) {
                    if kind(child) == "ParmVarDecl"
                        && let Some((_, canon_ty)) = canonical(child)
                    {
                        parameter_types.push(canon_ty);
                    }
                }
                let has_prototype = if !parameter_types.is_empty() || variadic {
                    true
                } else {
                    // In C11, `T f(void)` has a prototype while `T f()` is
                    // unprototyped (K&R).
                    !qual_type.trim_end().ends_with("()")
                };
                let return_type = qual_type.split_once('(').map_or_else(
                    || qual_type.trim().to_owned(),
                    |(ret, _)| ret.trim().to_owned(),
                );
                let decl = HeaderFunctionDecl {
                    name: name.to_owned(),
                    return_type,
                    parameter_types,
                    variadic,
                    has_prototype,
                    signature: qual_type,
                };
                match out.get_mut(name) {
                    Some(existing) => {
                        let merged_variadic = existing.variadic || decl.variadic;
                        if decl.has_prototype || !existing.has_prototype {
                            *existing = decl;
                        }
                        existing.variadic = merged_variadic;
                    }
                    None => {
                        out.insert(name.to_owned(), decl);
                    }
                }
            }
            _ => {}
        }
    }
}

fn is_simple_c_type_for_pointer_probe(ty: &str) -> bool {
    !ty.is_empty() && !ty.contains(['(', ')', '[', ']'])
}

/// Read every bound function's C declaration from `header_reference` /
/// `header_bytes` using the recorded compiler's typed AST, and verify
/// fail-closed that each bound contract's C signature agrees with the header.
///
/// # Errors
///
/// A [`HeaderDeclRefusal`] when the recorded compiler is unavailable or
/// mismatched, the header cannot be parsed, or any bound function is absent,
/// unprototyped, variadic, or disagrees in parameter count, return type, or
/// parameter types.
pub fn verify_header_declarations(
    header_reference: &str,
    header_bytes: &[u8],
    recorded_compiler: &str,
    recorded_triple: &str,
    expected: &[ExpectedCFunction<'_>],
) -> Result<Vec<HeaderFunctionDecl>, HeaderDeclRefusal> {
    verify_header_declarations_with_includes(
        header_reference,
        header_bytes,
        &[],
        recorded_compiler,
        recorded_triple,
        expected,
    )
}

/// Like [`verify_header_declarations`], additionally materializing declared
/// `#include` files (e.g. export-visibility macro headers) alongside an
/// in-memory header before invoking Clang.
pub fn verify_header_declarations_with_includes(
    header_reference: &str,
    header_bytes: &[u8],
    includes: &[(&str, &[u8])],
    recorded_compiler: &str,
    recorded_triple: &str,
    expected: &[ExpectedCFunction<'_>],
) -> Result<Vec<HeaderFunctionDecl>, HeaderDeclRefusal> {
    let unreadable = |reason: String| HeaderDeclRefusal::UnreadableHeader {
        header: header_reference.to_owned(),
        reason,
    };

    let identity = crate::clang::ClangIdentity::capture()
        .map_err(|error| unreadable(format!("the recorded compiler is unavailable: {error}")))?;
    let running = identity.version().lines().next().unwrap_or("").trim();
    if running != recorded_compiler.trim() || identity.target() != recorded_triple.trim() {
        return Err(unreadable(format!(
            "the running compiler is `{running}` for `{}`, not the recorded `{recorded_compiler}` for `{recorded_triple}`; header declarations are read only by the recorded compiler",
            identity.target()
        )));
    }

    let ctx = prepare_header_probe_context(header_reference, header_bytes, includes)?;

    // Pass 1: parse the header and inspect every explicit FunctionDecl in the
    // typed JSON AST.
    let mut probe =
        String::from("#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n");
    probe.push_str(&ctx.include_line);
    let mut pass1_flags: Vec<&str> = Vec::new();
    if let Some(inc) = ctx.include_dir.as_deref() {
        pass1_flags.extend(["-I", inc]);
    }
    pass1_flags.extend(["-Xclang", "-ast-dump=json"]);
    let ast_json = clang(&ctx.directory, &pass1_flags, &probe).map_err(|err| unreadable(err.0))?;
    let tu: Value = serde_json::from_str(&ast_json)
        .map_err(|error| unreadable(format!("unsupported Clang AST JSON: {error}")))?;

    let wanted: std::collections::BTreeSet<&str> = expected.iter().map(|e| e.symbol).collect();
    let mut found_decls: std::collections::BTreeMap<String, HeaderFunctionDecl> =
        std::collections::BTreeMap::new();
    collect_function_decls(inner(&tu), &wanted, &mut found_decls);

    // Structural checks: presence, prototype, variadic status, arity.
    let mut matched_decls = Vec::with_capacity(expected.len());
    for exp in expected {
        let Some(decl) = found_decls.get(exp.symbol) else {
            return Err(HeaderDeclRefusal::MissingDeclaration {
                symbol: exp.symbol.to_owned(),
                header: header_reference.to_owned(),
            });
        };
        if !decl.has_prototype {
            return Err(HeaderDeclRefusal::UnprototypedDeclaration {
                symbol: exp.symbol.to_owned(),
                header: header_reference.to_owned(),
            });
        }
        if decl.variadic {
            return Err(HeaderDeclRefusal::VariadicMismatch {
                symbol: exp.symbol.to_owned(),
                header: header_reference.to_owned(),
            });
        }
        if decl.parameter_types.len() != exp.parameters.len() {
            return Err(HeaderDeclRefusal::ParameterCountMismatch {
                symbol: exp.symbol.to_owned(),
                header: header_reference.to_owned(),
                header_count: decl.parameter_types.len(),
                contract_count: exp.parameters.len(),
            });
        }
        matched_decls.push(decl.clone());
    }

    if expected.is_empty() {
        return Ok(matched_decls);
    }

    // Pass 2: verify canonical C11 type agreement using `_Generic` evaluated by
    // the recorded Clang. This handles typedefs, fixed-width aliases (`int` vs
    // `int32_t`, `size_t` vs `uintptr_t`), pointers, `const`, and structs with
    // exact C11 compatibility semantics while reporting the first disagreeing
    // component (return type or parameter index).
    let mut check_probe =
        String::from("#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n");
    check_probe.push_str(&ctx.include_line);
    check_probe.push_str("enum {\n");
    for (idx, (exp, decl)) in expected.iter().zip(&matched_decls).enumerate() {
        let exp_params = if exp.parameters.is_empty() {
            "void".to_owned()
        } else {
            exp.parameters.join(", ")
        };
        check_probe.push_str(&format!(
            "  __qcore_hdr_chk_sig_{idx} = _Generic(&{}, {} (*)({exp_params}): 1, default: 0),\n",
            exp.symbol, exp.result
        ));
        if is_simple_c_type_for_pointer_probe(&decl.return_type) {
            check_probe.push_str(&format!(
                "  __qcore_hdr_chk_ret_{idx} = _Generic(({} *)0, {} *: 1, default: 0),\n",
                decl.return_type, exp.result
            ));
        }
        for (p_idx, (hdr_param, exp_param)) in
            decl.parameter_types.iter().zip(&exp.parameters).enumerate()
        {
            if is_simple_c_type_for_pointer_probe(hdr_param) {
                check_probe.push_str(&format!(
                    "  __qcore_hdr_chk_param_{idx}_{p_idx} = _Generic(({hdr_param} *)0, {exp_param} *: 1, default: 0),\n"
                ));
            }
        }
    }
    check_probe.push_str("};\n");

    let mut pass2_flags: Vec<&str> = Vec::new();
    if let Some(inc) = ctx.include_dir.as_deref() {
        pass2_flags.extend(["-I", inc]);
    }
    pass2_flags.extend([
        "-Xclang",
        "-ast-dump=json",
        "-Xclang",
        "-ast-dump-filter",
        "-Xclang",
        "__qcore_hdr_chk_",
    ]);
    let check_ast =
        clang(&ctx.directory, &pass2_flags, &check_probe).map_err(|err| unreadable(err.0))?;

    let mut results: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let stream = serde_json::Deserializer::from_str(&check_ast).into_iter::<Value>();
    for node in stream {
        let node = node.map_err(|error| {
            unreadable(format!(
                "unsupported Clang AST JSON in signature probe: {error}"
            ))
        })?;
        if kind(&node) == "EnumConstantDecl"
            && let Some(name) = node.get("name").and_then(Value::as_str)
            && let Some(val) = inner(&node)
                .iter()
                .find(|child| kind(child) == "ConstantExpr")
                .and_then(|ce| ce.get("value"))
                .and_then(Value::as_str)
        {
            results.insert(name.to_owned(), val.to_owned());
        }
    }

    for (idx, (exp, decl)) in expected.iter().zip(&matched_decls).enumerate() {
        let sig_key = format!("__qcore_hdr_chk_sig_{idx}");
        if results.get(&sig_key).map(String::as_str) == Some("1") {
            continue;
        }
        let ret_key = format!("__qcore_hdr_chk_ret_{idx}");
        if results.get(&ret_key).map(String::as_str) == Some("0") {
            return Err(HeaderDeclRefusal::ReturnTypeMismatch {
                symbol: exp.symbol.to_owned(),
                header: header_reference.to_owned(),
                header_type: decl.return_type.clone(),
                contract_type: exp.result.clone(),
            });
        }
        for (p_idx, (hdr_param, exp_param)) in
            decl.parameter_types.iter().zip(&exp.parameters).enumerate()
        {
            let param_key = format!("__qcore_hdr_chk_param_{idx}_{p_idx}");
            if results.get(&param_key).map(String::as_str) == Some("0") {
                return Err(HeaderDeclRefusal::ParameterTypeMismatch {
                    symbol: exp.symbol.to_owned(),
                    header: header_reference.to_owned(),
                    index: p_idx,
                    header_type: hdr_param.clone(),
                    contract_type: exp_param.clone(),
                });
            }
        }
        let exp_params = if exp.parameters.is_empty() {
            "void".to_owned()
        } else {
            exp.parameters.join(", ")
        };
        return Err(HeaderDeclRefusal::SignatureMismatch {
            symbol: exp.symbol.to_owned(),
            header: header_reference.to_owned(),
            header_signature: decl.signature.clone(),
            contract_signature: format!("{} ({exp_params})", exp.result),
        });
    }

    Ok(matched_decls)
}
