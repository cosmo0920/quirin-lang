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

/// Card **MEMBER-PREPASS-UNREADABLE-TOKEN-UNIT**: fail-closed resource bounds
/// for the iterative deep Clang AST JSON parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DeepParseLimits {
    /// Maximum total input bytes read from the stream.
    pub(crate) max_bytes: usize,
    /// Maximum total JSON values (containers + scalars) parsed.
    pub(crate) max_nodes: usize,
    /// Maximum container nesting depth (`[` and `{`).
    pub(crate) max_depth: usize,
}

impl DeepParseLimits {
    /// Default limits for whole-unit Clang AST JSON streams: 512 MiB,
    /// 16 million JSON values, and 4096 nesting levels (far beyond real C
    /// units such as `wasm_loader.c` at ~275 and `sfparse.c` at ~345 while
    /// still failing closed on pathological inputs).
    pub(crate) const DEFAULT: Self = Self {
        max_bytes: 512 * 1024 * 1024,
        max_nodes: 16_000_000,
        max_depth: 4096,
    };
}

const DEEP_BYTE_LIMIT_REFUSAL: &str = "Clang AST JSON exceeds maximum byte limit";
const DEEP_NODE_LIMIT_REFUSAL: &str = "Clang AST JSON exceeds maximum node limit";
const DEEP_DEPTH_LIMIT_REFUSAL: &str = "Clang AST JSON exceeds maximum depth limit";

/// Iteratively drops a `serde_json::Value` tree using an explicit heap stack so
/// deeply nested AST values cannot overflow the thread stack during `Drop`.
pub(crate) fn drop_value(value: serde_json::Value) {
    let mut stack = vec![value];
    while let Some(node) = stack.pop() {
        match node {
            serde_json::Value::Array(elems) => stack.extend(elems),
            serde_json::Value::Object(map) => {
                for (_, child) in map {
                    stack.push(child);
                }
            }
            _ => {}
        }
    }
}

/// A `serde_json::Value` whose `Drop` implementation is iterative (non-recursive).
#[derive(Debug, PartialEq)]
pub(crate) struct DeepValue(Option<serde_json::Value>);

impl DeepValue {
    pub(crate) fn new(value: serde_json::Value) -> Self {
        Self(Some(value))
    }

    pub(crate) fn as_value(&self) -> &serde_json::Value {
        self.0.as_ref().expect("DeepValue is populated until Drop")
    }
}

impl std::ops::Deref for DeepValue {
    type Target = serde_json::Value;

    fn deref(&self) -> &Self::Target {
        self.as_value()
    }
}

impl Drop for DeepValue {
    fn drop(&mut self) {
        if let Some(value) = self.0.take() {
            drop_value(value);
        }
    }
}

enum ParseFrame {
    Array(Vec<serde_json::Value>),
    Object {
        map: serde_json::Map<String, serde_json::Value>,
        pending_key: String,
    },
}

/// Heap stack of open containers whose `Drop` iteratively frees any partial
/// `serde_json::Value` subtrees so error/unwind paths never overflow the stack.
struct FrameStack(Vec<ParseFrame>);

impl Drop for FrameStack {
    fn drop(&mut self) {
        let mut values = Vec::new();
        for frame in self.0.drain(..) {
            match frame {
                ParseFrame::Array(elems) => values.extend(elems),
                ParseFrame::Object { map, .. } => {
                    for (_, child) in map {
                        values.push(child);
                    }
                }
            }
        }
        while let Some(node) = values.pop() {
            match node {
                serde_json::Value::Array(elems) => values.extend(elems),
                serde_json::Value::Object(map) => {
                    for (_, child) in map {
                        values.push(child);
                    }
                }
                _ => {}
            }
        }
    }
}

enum SkipFrame {
    Array,
    Object,
}

struct ByteScanner<R> {
    reader: R,
    bytes_read: usize,
    nodes: usize,
    limits: DeepParseLimits,
}

impl<R: std::io::BufRead> ByteScanner<R> {
    fn new(reader: R, limits: DeepParseLimits) -> Self {
        Self {
            reader,
            bytes_read: 0,
            nodes: 0,
            limits,
        }
    }

    fn peek(&mut self) -> Result<Option<u8>, serde_json::Error> {
        let buf = self.reader.fill_buf().map_err(serde_json::Error::io)?;
        Ok(buf.first().copied())
    }

    fn bump(&mut self) -> Result<Option<u8>, serde_json::Error> {
        use serde::de::Error as _;
        let buf = self.reader.fill_buf().map_err(serde_json::Error::io)?;
        let Some(&byte) = buf.first() else {
            return Ok(None);
        };
        if self.bytes_read >= self.limits.max_bytes {
            return Err(serde_json::Error::custom(DEEP_BYTE_LIMIT_REFUSAL));
        }
        self.bytes_read += 1;
        self.reader.consume(1);
        Ok(Some(byte))
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), serde_json::Error> {
        use serde::de::Error as _;
        match self.bump()? {
            Some(byte) if byte == expected => Ok(()),
            Some(other) => Err(serde_json::Error::custom(format!(
                "expected '{}', found byte 0x{other:02x}",
                expected as char
            ))),
            None => Err(serde_json::Error::custom(format!(
                "EOF while expecting '{}'",
                expected as char
            ))),
        }
    }

    fn skip_ws(&mut self) -> Result<(), serde_json::Error> {
        use serde::de::Error as _;
        loop {
            let buf = self.reader.fill_buf().map_err(serde_json::Error::io)?;
            if buf.is_empty() {
                return Ok(());
            }
            let buf_len = buf.len();
            let ws_len = buf
                .iter()
                .take_while(|&&b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
                .count();
            if ws_len == 0 {
                return Ok(());
            }
            let remaining = self.limits.max_bytes.saturating_sub(self.bytes_read);
            if ws_len > remaining {
                self.bytes_read = self.limits.max_bytes;
                return Err(serde_json::Error::custom(DEEP_BYTE_LIMIT_REFUSAL));
            }
            self.bytes_read += ws_len;
            self.reader.consume(ws_len);
            if ws_len < buf_len {
                return Ok(());
            }
        }
    }

    fn count_node(&mut self) -> Result<(), serde_json::Error> {
        use serde::de::Error as _;
        self.nodes += 1;
        if self.nodes > self.limits.max_nodes {
            return Err(serde_json::Error::custom(DEEP_NODE_LIMIT_REFUSAL));
        }
        Ok(())
    }

    fn check_depth(&self, depth: usize) -> Result<(), serde_json::Error> {
        use serde::de::Error as _;
        if depth > self.limits.max_depth {
            return Err(serde_json::Error::custom(DEEP_DEPTH_LIMIT_REFUSAL));
        }
        Ok(())
    }

    fn parse_string(&mut self) -> Result<String, serde_json::Error> {
        use serde::de::Error as _;
        self.expect_byte(b'"')?;
        let mut buf = vec![b'"'];
        loop {
            match self.bump()? {
                Some(b'\\') => {
                    buf.push(b'\\');
                    match self.bump()? {
                        Some(escaped) => buf.push(escaped),
                        None => {
                            return Err(serde_json::Error::custom(
                                "EOF while parsing a string escape",
                            ));
                        }
                    }
                }
                Some(b'"') => {
                    buf.push(b'"');
                    break;
                }
                Some(byte) => buf.push(byte),
                None => return Err(serde_json::Error::custom("EOF while parsing a string")),
            }
        }
        serde_json::from_slice(&buf)
    }

    fn parse_number(&mut self) -> Result<serde_json::Number, serde_json::Error> {
        let mut buf = Vec::with_capacity(24);
        while let Some(byte) = self.peek()? {
            if matches!(byte, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') {
                self.bump()?;
                buf.push(byte);
            } else {
                break;
            }
        }
        serde_json::from_slice(&buf)
    }

    fn parse_literal(&mut self, expected: &[u8]) -> Result<(), serde_json::Error> {
        use serde::de::Error as _;
        for &want in expected {
            match self.bump()? {
                Some(byte) if byte == want => {}
                Some(_) => return Err(serde_json::Error::custom("expected JSON literal")),
                None => return Err(serde_json::Error::custom("EOF while parsing JSON literal")),
            }
        }
        Ok(())
    }

    fn parse_value(&mut self, base_depth: usize) -> Result<DeepValue, serde_json::Error> {
        use serde::de::Error as _;
        let mut stack = FrameStack(Vec::new());
        loop {
            self.skip_ws()?;
            let mut completed = match self.peek()? {
                Some(b'[') => {
                    self.bump()?;
                    self.count_node()?;
                    self.check_depth(base_depth + stack.0.len() + 1)?;
                    self.skip_ws()?;
                    if self.peek()? == Some(b']') {
                        self.bump()?;
                        serde_json::Value::Array(Vec::new())
                    } else {
                        stack.0.push(ParseFrame::Array(Vec::new()));
                        continue;
                    }
                }
                Some(b'{') => {
                    self.bump()?;
                    self.count_node()?;
                    self.check_depth(base_depth + stack.0.len() + 1)?;
                    self.skip_ws()?;
                    if self.peek()? == Some(b'}') {
                        self.bump()?;
                        serde_json::Value::Object(serde_json::Map::new())
                    } else {
                        let key = self.parse_string()?;
                        self.skip_ws()?;
                        self.expect_byte(b':')?;
                        stack.0.push(ParseFrame::Object {
                            map: serde_json::Map::new(),
                            pending_key: key,
                        });
                        continue;
                    }
                }
                Some(b'"') => {
                    self.count_node()?;
                    serde_json::Value::String(self.parse_string()?)
                }
                Some(b't') => {
                    self.count_node()?;
                    self.parse_literal(b"true")?;
                    serde_json::Value::Bool(true)
                }
                Some(b'f') => {
                    self.count_node()?;
                    self.parse_literal(b"false")?;
                    serde_json::Value::Bool(false)
                }
                Some(b'n') => {
                    self.count_node()?;
                    self.parse_literal(b"null")?;
                    serde_json::Value::Null
                }
                Some(b'-' | b'0'..=b'9') => {
                    self.count_node()?;
                    serde_json::Value::Number(self.parse_number()?)
                }
                Some(other) => {
                    return Err(serde_json::Error::custom(format!(
                        "unexpected byte 0x{other:02x} while expecting JSON value"
                    )));
                }
                None => {
                    return Err(serde_json::Error::custom("EOF while expecting JSON value"));
                }
            };

            loop {
                match stack.0.last_mut() {
                    None => return Ok(DeepValue::new(completed)),
                    Some(ParseFrame::Array(elems)) => {
                        elems.push(completed);
                        self.skip_ws()?;
                        match self.bump()? {
                            Some(b',') => break,
                            Some(b']') => {
                                let Some(ParseFrame::Array(elems)) = stack.0.pop() else {
                                    unreachable!();
                                };
                                completed = serde_json::Value::Array(elems);
                            }
                            Some(_) => {
                                return Err(serde_json::Error::custom(
                                    "expected ',' or ']' in array",
                                ));
                            }
                            None => {
                                return Err(serde_json::Error::custom("EOF while parsing array"));
                            }
                        }
                    }
                    Some(ParseFrame::Object { map, pending_key }) => {
                        let key = std::mem::take(pending_key);
                        map.insert(key, completed);
                        self.skip_ws()?;
                        match self.bump()? {
                            Some(b',') => {
                                self.skip_ws()?;
                                let next_key = self.parse_string()?;
                                self.skip_ws()?;
                                self.expect_byte(b':')?;
                                *pending_key = next_key;
                                break;
                            }
                            Some(b'}') => {
                                let Some(ParseFrame::Object { map, .. }) = stack.0.pop() else {
                                    unreachable!();
                                };
                                completed = serde_json::Value::Object(map);
                            }
                            Some(_) => {
                                return Err(serde_json::Error::custom(
                                    "expected ',' or '}' in object",
                                ));
                            }
                            None => {
                                return Err(serde_json::Error::custom("EOF while parsing object"));
                            }
                        }
                    }
                }
            }
        }
    }

    fn skip_value(&mut self, base_depth: usize) -> Result<(), serde_json::Error> {
        use serde::de::Error as _;
        let mut stack: Vec<SkipFrame> = Vec::new();
        loop {
            self.skip_ws()?;
            match self.peek()? {
                Some(b'[') => {
                    self.bump()?;
                    self.count_node()?;
                    self.check_depth(base_depth + stack.len() + 1)?;
                    self.skip_ws()?;
                    if self.peek()? == Some(b']') {
                        self.bump()?;
                    } else {
                        stack.push(SkipFrame::Array);
                        continue;
                    }
                }
                Some(b'{') => {
                    self.bump()?;
                    self.count_node()?;
                    self.check_depth(base_depth + stack.len() + 1)?;
                    self.skip_ws()?;
                    if self.peek()? == Some(b'}') {
                        self.bump()?;
                    } else {
                        let _ = self.parse_string()?;
                        self.skip_ws()?;
                        self.expect_byte(b':')?;
                        stack.push(SkipFrame::Object);
                        continue;
                    }
                }
                Some(b'"') => {
                    self.count_node()?;
                    let _ = self.parse_string()?;
                }
                Some(b't') => {
                    self.count_node()?;
                    self.parse_literal(b"true")?;
                }
                Some(b'f') => {
                    self.count_node()?;
                    self.parse_literal(b"false")?;
                }
                Some(b'n') => {
                    self.count_node()?;
                    self.parse_literal(b"null")?;
                }
                Some(b'-' | b'0'..=b'9') => {
                    self.count_node()?;
                    let _ = self.parse_number()?;
                }
                Some(other) => {
                    return Err(serde_json::Error::custom(format!(
                        "unexpected byte 0x{other:02x} while expecting JSON value"
                    )));
                }
                None => {
                    return Err(serde_json::Error::custom("EOF while expecting JSON value"));
                }
            }

            loop {
                match stack.last() {
                    None => return Ok(()),
                    Some(SkipFrame::Array) => {
                        self.skip_ws()?;
                        match self.bump()? {
                            Some(b',') => break,
                            Some(b']') => {
                                stack.pop();
                            }
                            Some(_) => {
                                return Err(serde_json::Error::custom(
                                    "expected ',' or ']' in array",
                                ));
                            }
                            None => {
                                return Err(serde_json::Error::custom("EOF while parsing array"));
                            }
                        }
                    }
                    Some(SkipFrame::Object) => {
                        self.skip_ws()?;
                        match self.bump()? {
                            Some(b',') => {
                                self.skip_ws()?;
                                let _ = self.parse_string()?;
                                self.skip_ws()?;
                                self.expect_byte(b':')?;
                                break;
                            }
                            Some(b'}') => {
                                stack.pop();
                            }
                            Some(_) => {
                                return Err(serde_json::Error::custom(
                                    "expected ',' or '}' in object",
                                ));
                            }
                            None => {
                                return Err(serde_json::Error::custom("EOF while parsing object"));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Card **MEMBER-PREPASS-UNREADABLE-TOKEN-UNIT**: iteratively parse any JSON
/// value from `reader` using an explicit heap stack, enforcing `limits` and
/// rejecting malformed JSON or trailing tokens. The returned [`DeepValue`]
/// drops iteratively.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "iterative whole-value parser for deep JSON tests")
)]
pub(crate) fn parse_value_deep(
    reader: impl std::io::Read,
    limits: DeepParseLimits,
) -> Result<DeepValue, serde_json::Error> {
    use serde::de::Error as _;
    let mut scanner = ByteScanner::new(std::io::BufReader::new(reader), limits);
    let value = scanner.parse_value(0)?;
    scanner.skip_ws()?;
    if scanner.peek()?.is_some() {
        return Err(serde_json::Error::custom(
            "trailing characters after JSON value",
        ));
    }
    Ok(value)
}

/// Card **MEMBER-PREPASS-UNREADABLE-TOKEN-UNIT**: iteratively stream each
/// top-level declaration of a Clang `TranslationUnitDecl` JSON document to
/// `visit`, dropping each declaration iteratively before reading the next.
///
/// Unlike [`from_reader`] and [`for_each_declaration`] (which enforce rule
/// 13o/13r's 256-level bound), this parser uses an explicit heap stack for
/// both parsing and dropping so deeply nested Clang ASTs (e.g., 400+ levels)
/// never hit `serde_json`'s recursion limit or overflow the thread stack.
/// Malformed JSON, non-`TranslationUnitDecl` roots, missing/non-array
/// `"inner"`, trailing tokens, and inputs exceeding `limits` all fail closed.
pub(crate) fn for_each_translation_unit_declaration_deep<S>(
    reader: impl std::io::Read,
    limits: DeepParseLimits,
    state: &mut S,
    mut reset: impl FnMut(&mut S),
    mut visit: impl FnMut(&mut S, &serde_json::Value),
) -> Result<(), serde_json::Error> {
    use serde::de::Error as _;
    let mut scanner = ByteScanner::new(std::io::BufReader::new(reader), limits);
    scanner.skip_ws()?;
    scanner.expect_byte(b'{')?;
    scanner.count_node()?;
    scanner.check_depth(1)?;

    let mut seen_inner = false;
    let mut root_kind: Option<String> = None;

    scanner.skip_ws()?;
    if scanner.peek()? == Some(b'}') {
        scanner.bump()?;
    } else {
        loop {
            scanner.skip_ws()?;
            let key = scanner.parse_string()?;
            scanner.skip_ws()?;
            scanner.expect_byte(b':')?;
            scanner.skip_ws()?;

            match key.as_str() {
                "kind" => {
                    let val = scanner.parse_value(1)?;
                    root_kind = val.as_str().map(str::to_owned);
                }
                "inner" => {
                    // A duplicate `"inner"` key replaces earlier declarations,
                    // matching `serde_json::Value` map semantics.
                    if seen_inner {
                        reset(state);
                    }
                    seen_inner = true;
                    scanner.expect_byte(b'[')?;
                    scanner.count_node()?;
                    scanner.check_depth(2)?;
                    scanner.skip_ws()?;
                    if scanner.peek()? == Some(b']') {
                        scanner.bump()?;
                    } else {
                        loop {
                            let decl = scanner.parse_value(2)?;
                            visit(state, &decl);
                            drop(decl);
                            scanner.skip_ws()?;
                            match scanner.bump()? {
                                Some(b',') => continue,
                                Some(b']') => break,
                                Some(_) => {
                                    return Err(serde_json::Error::custom(
                                        "expected ',' or ']' in translation unit declarations",
                                    ));
                                }
                                None => {
                                    return Err(serde_json::Error::custom(
                                        "EOF while parsing translation unit declarations",
                                    ));
                                }
                            }
                        }
                    }
                }
                _ => {
                    scanner.skip_value(1)?;
                }
            }

            scanner.skip_ws()?;
            match scanner.bump()? {
                Some(b',') => continue,
                Some(b'}') => break,
                Some(_) => {
                    return Err(serde_json::Error::custom(
                        "expected ',' or '}' in translation unit object",
                    ));
                }
                None => {
                    return Err(serde_json::Error::custom(
                        "EOF while parsing translation unit object",
                    ));
                }
            }
        }
    }

    scanner.skip_ws()?;
    if scanner.peek()?.is_some() {
        return Err(serde_json::Error::custom(
            "trailing characters after translation unit JSON",
        ));
    }

    if root_kind.as_deref() != Some("TranslationUnitDecl") {
        return Err(serde_json::Error::custom(
            "expected Clang TranslationUnitDecl",
        ));
    }
    if !seen_inner {
        return Err(serde_json::Error::custom("no declaration array"));
    }
    Ok(())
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

    /// Card MEMBER-PREPASS-UNREADABLE-TOKEN-UNIT: the iterative parser handles
    /// 512+ nesting levels (well past 256 and 345) on a modest thread stack,
    /// and its `DeepValue` / `drop_value` drops without stack overflow.
    #[test]
    fn iterative_deep_parser_handles_deep_nesting_and_iterative_drop() {
        let handle = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                for levels in [0, 1, 128, 256, 345, 400, 600, 1024] {
                    let text = if levels == 0 {
                        "42".to_owned()
                    } else {
                        nested(levels)
                    };
                    assert_eq!(depth(text.as_bytes()), levels);
                    let parsed = parse_value_deep(text.as_bytes(), DeepParseLimits::DEFAULT)
                        .expect("deep parse succeeds");
                    // Walk iteratively to verify exact depth.
                    let mut cur = parsed.as_value();
                    let mut seen = 0;
                    while let Some(arr) = cur.as_array() {
                        seen += 1;
                        if let Some(first) = arr.first() {
                            cur = first;
                        } else {
                            break;
                        }
                    }
                    assert_eq!(seen, levels);
                    drop(parsed);
                }
            })
            .expect("spawn small-stack thread");
        handle.join().expect("no stack overflow on parse or drop");
    }

    /// Parity with `serde_json` on diverse JSON shapes (strings, escapes,
    /// surrogates, numbers, booleans, nulls, empty/nested objects and arrays,
    /// duplicate keys).
    #[test]
    fn iterative_deep_parser_matches_serde_json_on_valid_documents() {
        let cases = [
            "null",
            "true",
            "false",
            "0",
            "-42",
            "18446744073709551615",
            "3.25e-2",
            "\"hello\\n\\\"world\\\"\\\\\\u0041\\uD83D\\uDE00\"",
            "[]",
            "{}",
            "[1, true, false, null, \"x\", [], {}]",
            "{\"a\":1,\"a\":2,\"b\":[{\"c\":[]}]}",
        ];
        for case in cases {
            let expected: Value = serde_json::from_str(case).expect("serde_json");
            let actual = parse_value_deep(case.as_bytes(), DeepParseLimits::DEFAULT).expect("deep");
            assert_eq!(actual.as_value(), &expected, "{case}");
        }
    }

    /// Malformed JSON and over-cap inputs fail closed cleanly without stack
    /// overflow (even when an error occurs deep inside a partial tree).
    #[test]
    fn iterative_deep_parser_fails_closed_on_malformed_and_over_cap_inputs() {
        let malformed = [
            "",
            "   ",
            "{",
            "[",
            "[1,]",
            "{\"a\":1,}",
            "{\"a\" 1}",
            "[}",
            "{]",
            "{1:2}",
            "{\"a\":}",
            "tru",
            "true1",
            "01",
            "1.",
            "\"unterminated",
            "\"bad\\qescape\"",
            "\"raw\nnewline\"",
            "{} trailing",
            "[] []",
        ];
        for bad in malformed {
            assert!(
                parse_value_deep(bad.as_bytes(), DeepParseLimits::DEFAULT).is_err(),
                "must fail closed: {bad:?}"
            );
        }

        // Deeply nested malformed input (mismatched closing delimiter and
        // unclosed nesting) must fail closed and drop its partial FrameStack
        // iteratively without overflowing a small stack.
        let deep_mismatched = format!("{}{}}}", "[".repeat(600), "]".repeat(599));
        let deep_unclosed = "[".repeat(600);
        let handle = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || {
                assert!(
                    parse_value_deep(deep_mismatched.as_bytes(), DeepParseLimits::DEFAULT).is_err()
                );
                assert!(
                    parse_value_deep(deep_unclosed.as_bytes(), DeepParseLimits::DEFAULT).is_err()
                );
            })
            .expect("spawn");
        handle.join().expect("no stack overflow on malformed drop");

        // Byte cap: exact boundary succeeds, +1 fails closed.
        let doc = "[1,2,3]";
        let at_byte_cap = DeepParseLimits {
            max_bytes: doc.len(),
            ..DeepParseLimits::DEFAULT
        };
        assert!(parse_value_deep(doc.as_bytes(), at_byte_cap).is_ok());
        let under_byte_cap = DeepParseLimits {
            max_bytes: doc.len() - 1,
            ..DeepParseLimits::DEFAULT
        };
        let err = parse_value_deep(doc.as_bytes(), under_byte_cap).expect_err("byte cap");
        assert!(err.to_string().contains(DEEP_BYTE_LIMIT_REFUSAL), "{err}");

        // Node cap: `[1,2,3]` has 4 nodes (1 array + 3 numbers).
        let at_node_cap = DeepParseLimits {
            max_nodes: 4,
            ..DeepParseLimits::DEFAULT
        };
        assert!(parse_value_deep(doc.as_bytes(), at_node_cap).is_ok());
        let under_node_cap = DeepParseLimits {
            max_nodes: 3,
            ..DeepParseLimits::DEFAULT
        };
        let err = parse_value_deep(doc.as_bytes(), under_node_cap).expect_err("node cap");
        assert!(err.to_string().contains(DEEP_NODE_LIMIT_REFUSAL), "{err}");

        // Depth cap: exact boundary succeeds, +1 fails closed.
        let deep_10 = nested(10);
        let at_depth_cap = DeepParseLimits {
            max_depth: 10,
            ..DeepParseLimits::DEFAULT
        };
        assert!(parse_value_deep(deep_10.as_bytes(), at_depth_cap).is_ok());
        let under_depth_cap = DeepParseLimits {
            max_depth: 9,
            ..DeepParseLimits::DEFAULT
        };
        let err = parse_value_deep(deep_10.as_bytes(), under_depth_cap).expect_err("depth cap");
        assert!(err.to_string().contains(DEEP_DEPTH_LIMIT_REFUSAL), "{err}");
    }

    /// `for_each_translation_unit_declaration_deep` enforces `TranslationUnitDecl`,
    /// array `"inner"`, duplicate `"inner"` reset, skipped extra fields, and
    /// fails closed on malformed or over-cap inputs.
    #[test]
    fn deep_translation_unit_streamer_validates_root_and_streams_declarations() {
        let valid = r#"{"id":"0x1","extra":{"nested":[1,2,3]},"kind":"TranslationUnitDecl","inner":[{"kind":"EmptyDecl"},{"kind":"FunctionDecl","name":"f"}]}"#;
        let mut kinds = Vec::new();
        for_each_translation_unit_declaration_deep(
            valid.as_bytes(),
            DeepParseLimits::DEFAULT,
            &mut kinds,
            Vec::clear,
            |kinds, decl| {
                if let Some(k) = decl["kind"].as_str() {
                    kinds.push(k.to_owned());
                }
            },
        )
        .expect("valid TU");
        assert_eq!(kinds, vec!["EmptyDecl", "FunctionDecl"]);

        // Duplicate `"inner"` resets earlier declarations.
        let dup =
            r#"{"kind":"TranslationUnitDecl","inner":[{"kind":"Old"}],"inner":[{"kind":"New"}]}"#;
        let mut kinds = Vec::new();
        for_each_translation_unit_declaration_deep(
            dup.as_bytes(),
            DeepParseLimits::DEFAULT,
            &mut kinds,
            Vec::clear,
            |kinds, decl| kinds.push(decl["kind"].as_str().unwrap_or("").to_owned()),
        )
        .expect("duplicate inner");
        assert_eq!(kinds, vec!["New"]);

        // Wrong kind, missing inner, non-array inner, trailing data all fail closed.
        for bad in [
            r#"{"kind":"OtherDecl","inner":[]}"#,
            r#"{"kind":123,"inner":[]}"#,
            r#"{"inner":[]}"#,
            r#"{"kind":"TranslationUnitDecl"}"#,
            r#"{"kind":"TranslationUnitDecl","inner":null}"#,
            r#"{"kind":"TranslationUnitDecl","inner":{}}"#,
            r#"{"kind":"TranslationUnitDecl","inner":[]} extra"#,
            r#"[]"#,
        ] {
            let mut unit = ();
            assert!(
                for_each_translation_unit_declaration_deep(
                    bad.as_bytes(),
                    DeepParseLimits::DEFAULT,
                    &mut unit,
                    |_| {},
                    |_, _| {},
                )
                .is_err(),
                "must refuse: {bad}"
            );
        }
    }
}
