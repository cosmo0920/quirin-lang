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

//! Card **RDHTTP-HEADER-SUMMARY-GAP** (gateway rules 13o, 13p): the
//! whole-unit typed AST index of a unit whose Clang JSON nests deeper than
//! `serde_json`'s default recursion limit.
//!
//! # The gap
//!
//! `serde_json` refuses a document nesting 128 levels or more (its default
//! recursion limit, a stack guard). Clang nests a statement two JSON levels per
//! AST level, so a deep expression or a long `else if` chain exceeds it. The
//! measured instance is librdkafka's `rdhttp.c` (224 levels: four definitions
//! calling `curl_easy_setopt`, whose GCC type-check macro from
//! `curl/typecheck-gcc.h` expands into nested conditionals). There the
//! whole-unit parse failed, the unit had no index, and
//! [`crate::typed_access_path::StatementIndex::read`] answered `None` for every
//! definition of the unit, header bodies included: `rd_malloc`'s
//! `rd_assert(p)` (glibc's `assert`, a GNU statement expression under `gnu17`,
//! rule 11g) was never read, W4 published no summary, and the unit examined
//! the body with no evidence, which kept the declaration a declared
//! assumption (rule 13g).
//!
//! # What this module decides
//!
//! * **Rule 13o.** [`from_slice`] parses as `serde_json::from_slice` does.
//!   Only when that fails is the document's nesting measured ([`depth`],
//!   counted exactly as `serde_json` counts it: each `[` or `{` outside a
//!   string one level); a document within [`ADMITTED_DEPTH`] (256, twice the
//!   default) is parsed again with the limit disabled, on a dedicated thread
//!   whose stack is sized for it ([`PARSE_STACK`]), as the typed dispatch
//!   reader and the index-extent reader already do. The text is the same and
//!   the parser is the same; the parsed value is the one the default parse
//!   would produce without its guard. Every reader then reads the unit as it
//!   reads any other: no reader's admission changes.
//! * **Rule 13p.** A document beyond the bound, a failed reparse (malformed
//!   JSON) or a thread that cannot start returns the default parse's own
//!   error: the unit keeps no index, exactly as before, and a body the unit
//!   examines without evidence stays `unvalidated` in the rule-13g fold. The
//!   fold is never told to skip a unit.
//!
//! `QCore.DeepUnitAst` states the depth scan, the admission and its
//! consequences; [`DEPTH_VECTORS`] are its shared vectors.

use serde::de::DeserializeOwned;

/// `serde_json`'s default recursion limit: a document nesting this many
/// levels or more is refused by the default parse.
pub(crate) const DEFAULT_LIMIT: usize = 128;

/// Rule 13o: the deepest whole-unit document read without the default limit.
pub(crate) const ADMITTED_DEPTH: usize = 2 * DEFAULT_LIMIT;

/// The reparse's own stack: far beyond what [`ADMITTED_DEPTH`] levels of
/// `serde_json`'s recursive descent need.
pub(crate) const PARSE_STACK: usize = 256 << 20;

/// The nesting depth of a JSON text as `serde_json` counts it: the greatest
/// number of `[` and `{` open at once, outside strings (a `\` escapes the next
/// byte inside a string).
pub(crate) fn depth(bytes: &[u8]) -> usize {
    let mut scan = DepthScan::default();
    for &byte in bytes {
        scan.feed(byte);
    }
    scan.deepest
}

/// The depth scan's state over a byte stream (`QCore.DeepUnitAst.Scan`): open
/// containers, the deepest seen, inside a string, after a `\` in a string.
#[derive(Clone, Copy, Debug, Default)]
struct DepthScan {
    open: usize,
    deepest: usize,
    in_string: bool,
    escaped: bool,
}

impl DepthScan {
    /// `QCore.DeepUnitAst.step` on one byte.
    fn feed(&mut self, byte: u8) {
        if self.in_string {
            if self.escaped {
                self.escaped = false;
            } else if byte == b'\\' {
                self.escaped = true;
            } else if byte == b'"' {
                self.in_string = false;
            }
        } else {
            match byte {
                b'"' => self.in_string = true,
                b'[' | b'{' => {
                    self.open += 1;
                    self.deepest = self.deepest.max(self.open);
                }
                b']' | b'}' => self.open = self.open.saturating_sub(1),
                _ => {}
            }
        }
    }
}

/// Card FQ-52 (rule 13r, follow-up UNBOUNDED-DEPTH-AST-READERS): the named
/// reason a depth-guarded stream refuses a document nesting beyond
/// [`ADMITTED_DEPTH`].
pub(crate) const DEPTH_REFUSAL: &str =
    "Clang AST JSON nests beyond the admitted depth of 256 levels (rule 13r)";

/// Card FQ-52 (rule 13r): a byte stream that refuses, with
/// [`DEPTH_REFUSAL`], as soon as the text read through it would nest beyond
/// [`ADMITTED_DEPTH`]. The two streaming readers that parse with
/// `serde_json`'s limit disabled (the typed dispatch census and the bounds
/// side pass) read Clang's output through it, so their parse and their
/// recursive readers never see more than rule 13o's bound: the chunk that
/// would cross it is withheld and every later read refuses too. The depth is
/// counted by the same scan as [`depth`], so one bound and one count serve
/// every transport.
pub(crate) struct DepthGuard<R> {
    inner: R,
    scan: DepthScan,
    refused: bool,
}

impl<R> DepthGuard<R> {
    pub(crate) fn new(inner: R) -> Self {
        Self {
            inner,
            scan: DepthScan::default(),
            refused: false,
        }
    }
}

impl<R: std::io::Read> std::io::Read for DepthGuard<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.refused {
            return Err(std::io::Error::other(DEPTH_REFUSAL));
        }
        let count = self.inner.read(buf)?;
        for &byte in &buf[..count] {
            self.scan.feed(byte);
            if !admitted(self.scan.deepest) {
                self.refused = true;
                return Err(std::io::Error::other(DEPTH_REFUSAL));
            }
        }
        Ok(count)
    }
}

/// Whether a parse failed because its [`DepthGuard`] refused the document.
pub(crate) fn refused_for_depth(error: &serde_json::Error) -> bool {
    error.is_io() && error.to_string().contains(DEPTH_REFUSAL)
}

/// Rule 13o: whether a document the default parse refused is read again
/// without the limit.
pub(crate) fn admitted(depth: usize) -> bool {
    depth <= ADMITTED_DEPTH
}

/// Rules 13o and 13p: `serde_json::from_slice`, and, when it fails on a
/// document within [`ADMITTED_DEPTH`], the same parse without the default
/// limit on a dedicated stack. Otherwise the default parse's error.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "reference parser for reader parity tests")
)]
pub(crate) fn from_slice<T: DeserializeOwned + Send>(bytes: &[u8]) -> Result<T, serde_json::Error> {
    let error = match serde_json::from_slice(bytes) {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    if !admitted(depth(bytes)) {
        return Err(error);
    }
    match unlimited(bytes) {
        Some(Ok(value)) => Ok(value),
        Some(Err(_)) | None => Err(error),
    }
}

/// Seekable equivalent of `from_slice`: same default error and full-document
/// retry rule, without keeping a whole raw byte buffer beside the decoded tree.
pub(crate) fn from_reader<T: DeserializeOwned + Send>(
    reader: &mut (impl std::io::Read + std::io::Seek + Send),
) -> Result<T, serde_json::Error> {
    use std::io::{BufReader, SeekFrom};
    let start = reader.stream_position().map_err(serde_json::Error::io)?;
    let error = match serde_json::from_reader(BufReader::new(&mut *reader)) {
        Ok(value) => return Ok(value),
        Err(error) => error,
    };
    reader
        .seek(SeekFrom::Start(start))
        .map_err(serde_json::Error::io)?;
    let mut scan = DepthScan::default();
    let mut chunk = [0; 64 * 1024];
    loop {
        let count = reader.read(&mut chunk).map_err(serde_json::Error::io)?;
        if count == 0 {
            break;
        }
        for &byte in &chunk[..count] {
            scan.feed(byte);
        }
    }
    let deepest = scan.deepest;
    if !admitted(deepest) {
        return Err(error);
    }
    reader
        .seek(SeekFrom::Start(start))
        .map_err(serde_json::Error::io)?;
    match on_parse_stack(|| {
        let mut deserializer = serde_json::Deserializer::from_reader(BufReader::new(reader));
        deserializer.disable_recursion_limit();
        let value = T::deserialize(&mut deserializer)?;
        deserializer.end()?;
        Ok(value)
    }) {
        Some(Ok(value)) => Ok(value),
        Some(Err(_)) | None => Err(error),
    }
}

/// The parse without the default limit, on its own stack. `None` when the
/// thread cannot start or panics.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "depth-bounded retry for the reference parser")
)]
fn unlimited<T: DeserializeOwned + Send>(bytes: &[u8]) -> Option<Result<T, serde_json::Error>> {
    on_parse_stack(|| {
        let mut deserializer = serde_json::Deserializer::from_slice(bytes);
        deserializer.disable_recursion_limit();
        let value = T::deserialize(&mut deserializer)?;
        // Trailing bytes are refused, as `from_slice` refuses them.
        deserializer.end()?;
        Ok(value)
    })
}

/// `parse` on a dedicated thread with [`PARSE_STACK`]. `None` when the thread
/// cannot start or panics. Card DEEP-AST-TRANSPORTS-AND-WALL-TIME: shared by
/// the whole-unit reparse and the stream reparse ([`values_from_slice`]).
fn on_parse_stack<T: Send>(
    parse: impl FnOnce() -> Result<T, serde_json::Error> + Send,
) -> Option<Result<T, serde_json::Error>> {
    std::thread::scope(|scope| {
        let parse = std::thread::Builder::new()
            .stack_size(PARSE_STACK)
            .spawn_scoped(scope, parse)
            .ok()?;
        parse.join().ok()
    })
}

/// Card FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET: hand each file-scope
/// declaration of a whole-unit document to `visit`, dropping it before the
/// next is read, within rule 13r's bound and on a stack sized for it.
pub(crate) fn for_each_declaration(
    reader: impl std::io::Read + Send,
    visit: impl FnMut(serde_json::Value) + Send,
) -> Result<(), serde_json::Error> {
    use serde::Deserializer;
    use serde::de::{DeserializeSeed, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};

    struct Top<F>(F);
    impl<'de, F: FnMut(serde_json::Value)> Visitor<'de> for Top<F> {
        type Value = ();
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a Clang translation-unit AST")
        }
        fn visit_map<A: MapAccess<'de>>(mut self, mut map: A) -> Result<(), A::Error> {
            while let Some(key) = map.next_key::<String>()? {
                if key == "inner" {
                    map.next_value_seed(Inner(&mut self.0))?;
                } else {
                    map.next_value::<IgnoredAny>()?;
                }
            }
            Ok(())
        }
    }
    struct Inner<'a, F>(&'a mut F);
    impl<'de, F: FnMut(serde_json::Value)> DeserializeSeed<'de> for Inner<'_, F> {
        type Value = ();
        fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
            deserializer.deserialize_seq(self)
        }
    }
    impl<'de, F: FnMut(serde_json::Value)> Visitor<'de> for Inner<'_, F> {
        type Value = ();
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("the translation unit's declarations")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
            while let Some(declaration) = seq.next_element()? {
                (self.0)(declaration);
            }
            Ok(())
        }
    }

    on_parse_stack(|| {
        let mut deserializer =
            serde_json::Deserializer::from_reader(std::io::BufReader::new(DepthGuard::new(reader)));
        deserializer.disable_recursion_limit();
        deserializer.deserialize_map(Top(visit))?;
        deserializer.end()
    })
    .unwrap_or_else(|| Err(serde_json::Error::custom("the AST reader could not run")))
}

/// Card **DEEP-AST-TRANSPORTS-AND-WALL-TIME** (rule 13q): the stream of
/// values Clang's name-filtered dump prints (`-ast-dump-filter`, one JSON
/// value per selected declaration), read as rule 13o reads a whole-unit
/// document. The stream is parsed as before (every value, under the default
/// limit, up to the first error); only when that fails is the text's nesting
/// measured ([`depth`] of the whole text: the deepest value's), and a text
/// within [`ADMITTED_DEPTH`] is parsed again without the limit on a dedicated
/// stack. Otherwise, or when the reparse fails too, the default parse's error
/// (rule 13p's shape: nothing is read).
pub(crate) fn values_from_slice<T: DeserializeOwned + Send>(
    bytes: &[u8],
) -> Result<Vec<T>, serde_json::Error> {
    let error = match default_values(bytes) {
        Ok(values) => return Ok(values),
        Err(error) => error,
    };
    if !admitted(depth(bytes)) {
        return Err(error);
    }
    match on_parse_stack(|| {
        let mut deserializer = serde_json::Deserializer::from_slice(bytes);
        deserializer.disable_recursion_limit();
        deserializer.into_iter::<T>().collect()
    }) {
        Some(Ok(values)) => Ok(values),
        Some(Err(_)) | None => Err(error),
    }
}

/// The filtered stream under the default limit, exactly as the transport
/// read it before rule 13q.
pub(crate) fn default_values<T: DeserializeOwned>(
    bytes: &[u8],
) -> Result<Vec<T>, serde_json::Error> {
    serde_json::Deserializer::from_slice(bytes)
        .into_iter::<T>()
        .collect()
}

/// Shared vectors with `QCore.DeepUnitAst.depthVectors`: a text, its depth,
/// whether the default parse reads it, and whether rule 13o reads it.
#[cfg(test)]
pub(crate) const DEPTH_VECTORS: &[(&str, usize, bool, bool)] = &[
    ("1", 0, true, true),
    ("[]", 1, true, true),
    ("{\"a\":[1,{\"b\":[]}]}", 4, true, true),
    ("\"[[[{\"", 0, true, true),
    ("[\"\\\"[\",[]]", 2, true, true),
    ("{\"s\":\"\\\\\",\"t\":[[]]}", 3, true, true),
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn nested(levels: usize) -> String {
        format!("{}{}", "[".repeat(levels), "]".repeat(levels))
    }

    /// Whether the default parse reads a document of this depth (measured
    /// against `serde_json` itself below).
    fn default_reads(depth: usize) -> bool {
        depth < DEFAULT_LIMIT
    }

    const LEAN: &str = include_str!("../../../proof/QCore/DeepUnitAst.lean");

    /// `QCore.DeepUnitAst.depthVectors` is [`DEPTH_VECTORS`], row for row, in
    /// Lean's literal spelling (the same escapes as Rust's).
    #[test]
    fn lean_depth_vectors_are_the_rust_vectors() {
        let header = "def depthVectors : List (String × Nat × Bool × Bool) := [";
        let start = LEAN.find(header).expect("the Lean list exists") + header.len();
        let body = &LEAN[start..];
        let body = &body[..body.find("\n]").expect("the Lean list closes")];
        let rows = body
            .lines()
            .map(str::trim)
            .filter(|line| line.starts_with('('))
            .map(|line| line.trim_end_matches(',').to_owned())
            .collect::<Vec<_>>();
        let expected = DEPTH_VECTORS
            .iter()
            .map(|(text, depth, default, after)| {
                let escaped = text.replace('\\', "\\\\").replace('"', "\\\"");
                format!("(\"{escaped}\", {depth}, {default}, {after})")
            })
            .collect::<Vec<_>>();
        assert_eq!(rows, expected);
    }

    /// `QCore.DeepUnitAst.band_edges`.
    #[test]
    fn band_edges_match_lean() {
        let reads = |depth: usize| default_reads(depth) || admitted(depth);
        assert!(default_reads(127) && !default_reads(128));
        assert!(reads(128) && reads(256) && !reads(257));
        assert_eq!(ADMITTED_DEPTH, 256);
        assert!(LEAN.contains("theorem band_edges"));
    }

    #[test]
    fn depth_vectors_hold() {
        for &(text, expected, default, after) in DEPTH_VECTORS {
            assert_eq!(depth(text.as_bytes()), expected, "{text}");
            assert_eq!(default_reads(expected), default, "{text}");
            assert_eq!(
                default_reads(expected) || admitted(expected),
                after,
                "{text}"
            );
            let parsed = from_slice::<Value>(text.as_bytes()).is_ok();
            assert_eq!(parsed, after, "{text}");
        }
    }

    #[test]
    fn the_default_limit_is_serde_jsons() {
        assert!(serde_json::from_str::<Value>(&nested(DEFAULT_LIMIT - 1)).is_ok());
        assert!(serde_json::from_str::<Value>(&nested(DEFAULT_LIMIT)).is_err());
        assert_eq!(depth(nested(DEFAULT_LIMIT).as_bytes()), DEFAULT_LIMIT);
    }

    #[test]
    fn a_deep_document_within_the_bound_is_the_same_value() {
        for levels in [DEFAULT_LIMIT, 224, ADMITTED_DEPTH] {
            let text = nested(levels);
            let value: Value = from_slice(text.as_bytes()).expect("admitted");
            // The same value the unguarded parser reads.
            let mut deserializer = serde_json::Deserializer::from_str(&text);
            deserializer.disable_recursion_limit();
            let unguarded =
                <Value as serde::Deserialize>::deserialize(&mut deserializer).expect("unguarded");
            assert_eq!(value, unguarded, "{levels}");
        }
    }

    /// A reader yielding `step` bytes at a time.
    struct Trickle<'a> {
        text: &'a [u8],
        step: usize,
    }

    impl std::io::Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let count = self.step.min(buf.len()).min(self.text.len());
            buf[..count].copy_from_slice(&self.text[..count]);
            self.text = &self.text[count..];
            Ok(count)
        }
    }

    fn guarded(text: &str, step: usize) -> Result<Value, serde_json::Error> {
        on_parse_stack(|| {
            let mut deserializer = serde_json::Deserializer::from_reader(std::io::BufReader::new(
                DepthGuard::new(Trickle {
                    text: text.as_bytes(),
                    step,
                }),
            ));
            deserializer.disable_recursion_limit();
            let value = <Value as serde::Deserialize>::deserialize(&mut deserializer)?;
            deserializer.end()?;
            Ok(value)
        })
        .expect("the parse thread")
    }

    /// Card FQ-52 (rule 13r): the guard counts as [`depth`] does, reads a
    /// document at the bound whole (the unguarded value), and refuses one a
    /// level beyond it by name, at every chunking of the stream.
    #[test]
    fn the_depth_guard_reads_the_bound_and_refuses_beyond_it() {
        for step in [1, 7, 64 * 1024] {
            for &(text, _, _, after) in DEPTH_VECTORS {
                assert_eq!(guarded(text, step).is_ok(), after, "{text}");
            }
            for levels in [1, DEFAULT_LIMIT, ADMITTED_DEPTH] {
                let text = nested(levels);
                let value = guarded(&text, step).expect("within the bound");
                assert_eq!(value, from_slice::<Value>(text.as_bytes()).expect("13o"));
            }
            // Brackets inside strings are not nesting.
            let quoted = format!("[\"{}\",{}]", "[".repeat(600), nested(ADMITTED_DEPTH - 1));
            assert_eq!(depth(quoted.as_bytes()), ADMITTED_DEPTH);
            assert!(guarded(&quoted, step).is_ok());
            for beyond in [nested(ADMITTED_DEPTH + 1), nested(4 * ADMITTED_DEPTH)] {
                let error = guarded(&beyond, step).expect_err("beyond the bound");
                assert!(refused_for_depth(&error), "{error}");
            }
            let malformed = format!("{}x", nested(200));
            assert!(!refused_for_depth(
                &guarded(&malformed, step).expect_err("malformed")
            ));
        }
    }

    #[test]
    fn beyond_the_bound_or_malformed_the_default_error_stands() {
        assert!(from_slice::<Value>(nested(ADMITTED_DEPTH + 1).as_bytes()).is_err());
        // Deep and malformed: the reparse fails too, and the error is the
        // default parse's.
        let malformed = format!("{}x", nested(200));
        let error = from_slice::<Value>(malformed.as_bytes()).expect_err("malformed");
        let default = serde_json::from_slice::<Value>(malformed.as_bytes()).expect_err("default");
        assert_eq!(error.to_string(), default.to_string());
        // A shallow document parses exactly as the default parse does.
        let shallow = "{\"kind\":\"TranslationUnitDecl\",\"inner\":[]}";
        assert_eq!(
            from_slice::<Value>(shallow.as_bytes()).expect("shallow"),
            serde_json::from_str::<Value>(shallow).expect("default")
        );
    }
}
