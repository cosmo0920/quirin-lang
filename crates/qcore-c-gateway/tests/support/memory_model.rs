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

//! Card MEMORY-MODEL-COMPAT-LAYER: the one fragment that absorbs the LP64
//! (Linux, macOS) versus LLP64 (64-bit Windows) difference in test fixtures.
//!
//! * [`model_types!`] emits the model-dependent C typedefs a synthetic
//!   prelude needs, each exactly one line and spelled through Clang's
//!   predefined macros (`__SIZE_TYPE__`, `__PTRDIFF_TYPE__`) or a type of one
//!   width on both models (`long long`, `unsigned int`). The emitted text is
//!   byte-identical on every model, so the lines after it are the same lines
//!   on Linux and on Windows. No `cfg` branch reaches the C text.
//! * [`Model`] is the Rust side: Clang's spelling of those types under a
//!   given data model, for the signature constraints a test states.
//! * [`recorded_target`] reads a pinned fixture's recorded target. Pinned
//!   production text was preprocessed under one target, so it is analysed
//!   under that target on every host (an explicit `--target=`, which the
//!   gateway admits only when LP64 and Clang must accept, or the run fails).
//!
//! Include it with `#[path = "support/memory_model.rs"] mod memory_model;`
//! from an integration test, or `#[path = "../support/memory_model.rs"]`
//! from a `tests/unit/` module, then `use memory_model::model_types;` and
//! invoke `model_types!(..)` unqualified (it expands through its own name).

#![allow(dead_code, unused_macros, unused_imports)]

/// The model-dependent C typedefs, one line each, in the order named:
/// `size_t`, `ssize_t`, `ptrdiff_t`, `off_t` (both signed sizes as
/// `__PTRDIFF_TYPE__`), `uint64_t` / `int64_t` (`long long`, 64 bits on both
/// models; never plain `long`), `enum NAME` (an enumeration spelled as the
/// `unsigned int` typedef `NAME`, which LP64 and the MSVC ABI read alike) and
/// `offsetof` (Clang's builtin, in place of `<stddef.h>`, whose preprocessed
/// text is target-branched: `max_align_t` is six lines on LP64 Linux and one
/// under the MSVC target, which moves every later preprocessed line).
macro_rules! model_types {
    ($($name:ident $($tag:ident)?),* $(,)?) => {
        concat!($(model_types!(@ $name $($tag)?)),*)
    };
    (@ size_t) => { "typedef __SIZE_TYPE__ size_t;\n" };
    (@ ssize_t) => { "typedef __PTRDIFF_TYPE__ ssize_t;\n" };
    (@ ptrdiff_t) => { "typedef __PTRDIFF_TYPE__ ptrdiff_t;\n" };
    (@ off_t) => { "typedef __PTRDIFF_TYPE__ off_t;\n" };
    (@ uint64_t) => { "typedef unsigned long long uint64_t;\n" };
    (@ int64_t) => { "typedef long long int64_t;\n" };
    (@ enum $tag:ident) => { concat!("typedef unsigned int ", stringify!($tag), ";\n") };
    (@ offsetof) => { "#define offsetof(type, member) __builtin_offsetof(type, member)\n" };
}
pub(crate) use model_types;

/// A 64-bit data model, as Clang spells its predefined types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// `long` 64 bits (Linux, macOS, the BSDs).
    Lp64,
    /// `long` 32 bits (64-bit Windows, `x86_64-pc-windows-msvc`).
    Llp64,
}

impl Model {
    /// The model of the configured Clang's default target, which is the
    /// host's on every CI runner. Only this Rust constant branches on the
    /// host; the C text never does.
    pub const HOST: Self = if cfg!(windows) {
        Self::Llp64
    } else {
        Self::Lp64
    };

    /// Clang's spelling of `__SIZE_TYPE__`.
    pub const fn size_type(self) -> &'static str {
        match self {
            Self::Lp64 => "unsigned long",
            Self::Llp64 => "unsigned long long",
        }
    }

    /// Clang's spelling of `__PTRDIFF_TYPE__`.
    pub const fn ptrdiff_type(self) -> &'static str {
        match self {
            Self::Lp64 => "long",
            Self::Llp64 => "long long",
        }
    }
}

/// The recorded target of Fluent Bit `046accf6`'s pinned preprocessed text
/// (`tests/fixtures/fb_046accf6/`), a sibling record of the verbatim
/// fixtures, which cannot carry it themselves without changing their bytes.
pub const FB_046ACCF6_TARGET: &str = include_str!("../fixtures/fb_046accf6/TARGET");

/// The triple a pinned fixture's target record names: exactly one line, one
/// word (a checkout's CRLF line end is accepted). Anything else refuses, so
/// a damaged record never reads as "no target" and silently falls back to
/// the host's.
pub fn recorded_target(record: &str) -> Result<&str, String> {
    let line = record
        .strip_suffix("\r\n")
        .or_else(|| record.strip_suffix('\n'))
        .ok_or("a target record ends in one newline")?;
    if line.is_empty() || line.contains(char::is_whitespace) {
        return Err(format!("malformed target record {record:?}"));
    }
    Ok(line)
}
