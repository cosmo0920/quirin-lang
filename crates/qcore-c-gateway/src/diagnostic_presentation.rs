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

//! Source evidence for human-readable diagnostics. It never participates in a verdict.
use crate::legacy_c::{LegacyDiagnostic, LegacyDiagnosticKind, OriginFile, SourceLineMap};
use serde::{Deserialize, Serialize};

/// The space of the numeric line retained for machine readers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineSpace {
    Preprocessed,
    Reconstructed,
}

/// The site of a diagnostic, its explanation and an optional verified primary-source line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticPresentation {
    pub line_space: LineSpace,
    pub site: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

/// A source snapshot. All text comes from the analysis inputs, including for a cached report.
pub struct DiagnosticSources<'a> {
    locations: &'a SourceLineMap,
    original: Vec<&'a str>,
    preprocessed: Vec<&'a str>,
}

impl<'a> DiagnosticSources<'a> {
    pub fn new(locations: &'a SourceLineMap, raw: &'a str, preprocessed: &'a str) -> Self {
        Self {
            locations,
            original: raw.lines().collect(),
            preprocessed: preprocessed.lines().collect(),
        }
    }

    /// Only the primary source bytes are in this snapshot. A macro or a same-file
    /// numeric line marker can give different text at the mapped coordinate.
    pub fn snippet(&self, line: usize) -> Option<String> {
        let origin = self.locations.original(line)?;
        if origin.file != OriginFile::Primary {
            return None;
        }
        let raw = self.original.get(origin.line.checked_sub(1)?)?.trim();
        let analyzed = self.preprocessed.get(line.checked_sub(1)?)?.trim();
        if raw.is_empty() || raw != analyzed {
            return None;
        }
        let mut chars = raw.chars();
        const MAX_CHARS: usize = 160;
        let mut result: String = chars.by_ref().take(MAX_CHARS).map(|c| {
            let is_direction_control = matches!(c,
                '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            );
            if c.is_control() || is_direction_control {
                ' '
            } else {
                c
            }
        }).collect();
        if chars.next().is_some() {
            result.pop();
            result.push('…');
        }
        Some(result)
    }

    pub fn describe(&self, diagnostic: &LegacyDiagnostic, primary: &str) -> DiagnosticPresentation {
        let site = |line| self.locations.site(line, primary);
        let (category, description) = diagnostic_description(diagnostic, &site);
        DiagnosticPresentation {
            line_space: LineSpace::Preprocessed,
            site: site(diagnostic.line),
            description: format!("{category}: {description}"),
            snippet: self.snippet(diagnostic.line),
        }
    }
}

pub fn diagnostic_description(
    diagnostic: &LegacyDiagnostic,
    site: &impl Fn(usize) -> String,
) -> (&'static str, String) {
    match &diagnostic.kind {
        LegacyDiagnosticKind::Unsupported { description } => (
            "unsupported",
            crate::legacy_c::observation_leak::present_refusal(description, site)
                .unwrap_or_else(|| description.clone()),
        ),
        LegacyDiagnosticKind::UnknownAlias { variable } => (
            "unknown_alias",
            format!("unresolved resource identity `{variable}`"),
        ),
        LegacyDiagnosticKind::Leak { acquisition_line } => (
            "leak",
            format!("live obligation acquired at {}", site(*acquisition_line)),
        ),
        LegacyDiagnosticKind::DoubleRelease { acquisition_line } => (
            "double_release",
            format!(
                "repeated release of acquisition at {}",
                site(*acquisition_line)
            ),
        ),
        LegacyDiagnosticKind::ReleaseAfterEscape { acquisition_line } => (
            "release_after_escape",
            format!(
                "release after transfer of acquisition at {}",
                site(*acquisition_line)
            ),
        ),
        LegacyDiagnosticKind::CustodyConflict { acquisition_line } => (
            "custody_conflict",
            format!(
                "conflicting custody of acquisition at {}",
                site(*acquisition_line)
            ),
        ),
        // Card W43-LIBC-RESULT-ALIAS: the two derived-pointer violation
        // candidates. Provisional, like every other defect category here.
        LegacyDiagnosticKind::InvalidRelease { acquisition_line } => (
            "invalid_release",
            format!(
                "release of a pointer into, not the identity of, the acquisition at {}",
                site(*acquisition_line)
            ),
        ),
        LegacyDiagnosticKind::UseAfterRelease { acquisition_line } => (
            "use_after_release",
            format!(
                "use of a pointer derived from the acquisition at {} after its release",
                site(*acquisition_line)
            ),
        ),
        // Card W43-DESCRIPTOR-RESOURCE-TRACKING: the kind candidates, in the
        // same two categories, with their own wording.
        LegacyDiagnosticKind::KindMismatchedRelease {
            acquisition_line,
            acquired,
            released,
        } => (
            "invalid_release",
            format!(
                "{} release of the {} acquired at {}",
                released.spelling(),
                acquired.spelling(),
                site(*acquisition_line)
            ),
        ),
        LegacyDiagnosticKind::UseAfterClose {
            acquisition_line,
            kind,
        } => (
            "use_after_release",
            format!(
                "use of the {} acquired at {} after its release",
                kind.spelling(),
                site(*acquisition_line)
            ),
        ),
        // Card W45-FB-RETRY-LIFETIME: a refuted counted-user obligation.
        // Provisional, like every other defect category here.
        // Remap any embedded `(line <preprocessed>)` reference to the source
        // location so reports never leak raw preprocessed line numbers.
        LegacyDiagnosticKind::CountedUser { description } => {
            let mapped = if let Some(prefix_idx) = description.find("(line ")
                && let Some(rel_end) = description[prefix_idx + 6..].find(')')
                && let Ok(raw_line) =
                    description[prefix_idx + 6..prefix_idx + 6 + rel_end].parse::<usize>()
            {
                let before = &description[..prefix_idx];
                let after = &description[prefix_idx + 6 + rel_end + 1..];
                format!("{before}({}){after}", site(raw_line))
            } else {
                description.clone()
            };
            ("counted_user", mapped)
        }
        LegacyDiagnosticKind::SummaryConflict { inferred, declared } => (
            "summary_conflict",
            format!(
                "inferred custody summary {inferred:?} contradicts the declared contract \
                 {declared:?}; the declared contract governs every call site"
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::map_marked_preprocessing;

    #[test]
    fn excerpts_require_matching_primary_bytes_and_are_bounded() {
        let text = "é".repeat(200);
        let raw = format!("{text}\nMACRO\nheader text\n");
        let marked = format!(
            "# 1 \"unit.c\"\n{text}\nexpanded\n# 1 \"header.h\" 1\nheader text\n# 3 \"unit.c\" 2\n"
        );
        let preprocessed = format!("{text}\nexpanded\nheader text\n");
        let map = map_marked_preprocessing(&marked, &preprocessed);
        let sources = DiagnosticSources::new(&map, &raw, &preprocessed);
        assert_eq!(sources.snippet(1), Some(format!("{}…", "é".repeat(159))));
        assert_eq!(map.site(2, "unit.c"), "unit.c:2");
        assert_eq!(sources.snippet(2), None);
        assert_eq!(map.site(3, "unit.c"), "header.h:1");
        assert_eq!(sources.snippet(3), None);
        assert_eq!(sources.snippet(0), None);
    }

    #[test]
    fn relabelled_frame_exposes_no_source_content_or_file_name() {
        let marked = "# 1 \"unit.c\"\n# 1 \"other.c\"\nsecret\n";
        let map = map_marked_preprocessing(marked, "secret\n");
        let sources = DiagnosticSources::new(&map, "secret", "secret");
        assert_eq!(map.site(1, "unit.c"), "preprocessed line 1");
        assert_eq!(sources.snippet(1), None);
    }

    #[test]
    fn observation_leak_refusal_maps_acquisition_line_like_leak() {
        let marked = "# 1 \"header.h\" 1\nint h;\n# 1405 \"fts_values.c\" 2\nvoid *v = make();\n# 1413 \"fts_values.c\"\nreturn fail();\n";
        let preprocessed = "int h;\nvoid *v = make();\nreturn fail();\n";
        let map = map_marked_preprocessing(marked, preprocessed);
        let sources = DiagnosticSources::new(&map, "", preprocessed);
        let refusal_diag = LegacyDiagnostic {
            function: "new_integer".to_owned(),
            line: 3,
            kind: LegacyDiagnosticKind::Unsupported {
                description: crate::legacy_c::observation_leak::refusal(
                    2,
                    "__errno_location",
                    "34",
                ),
            },
        };
        let leak_diag = LegacyDiagnostic {
            function: "new_integer".to_owned(),
            line: 3,
            kind: LegacyDiagnosticKind::Leak {
                acquisition_line: 2,
            },
        };
        let presented_refusal = sources.describe(&refusal_diag, "fts_values.c");
        let presented_leak = sources.describe(&leak_diag, "fts_values.c");
        assert_eq!(presented_refusal.site, "fts_values.c:1413");
        assert_eq!(presented_refusal.site, presented_leak.site);
        assert!(
            presented_refusal
                .description
                .starts_with("unsupported: leak of the acquisition at fts_values.c:1405 rests on two uncorrelated "),
            "unexpected refusal presentation: {}",
            presented_refusal.description
        );
        assert!(
            !presented_refusal.description.contains("line 2 "),
            "preprocessed line leaked into presentation: {}",
            presented_refusal.description
        );

        // Header acquisition coordinate maps to the header file and line.
        let header_refusal = LegacyDiagnostic {
            function: "new_integer".to_owned(),
            line: 3,
            kind: LegacyDiagnosticKind::Unsupported {
                description: crate::legacy_c::observation_leak::refusal(
                    1,
                    "__errno_location",
                    "34",
                ),
            },
        };
        assert!(
            sources
                .describe(&header_refusal, "fts_values.c")
                .description
                .contains("acquisition at header.h:1 rests on two uncorrelated")
        );
    }

    #[test]
    fn observation_leak_refusal_fallback_and_non_matching_unsupported() {
        // Relabelled frame: acquisition coordinate falls back to preprocessed line,
        // exposing neither the relabelled filename nor a fabricated source line.
        let marked = "# 1 \"unit.c\"\n# 1 \"secret.c\"\nvoid *v = make();\nreturn fail();\n";
        let preprocessed = "void *v = make();\nreturn fail();\n";
        let map = map_marked_preprocessing(marked, preprocessed);
        let sources = DiagnosticSources::new(&map, "", preprocessed);
        let refusal_diag = LegacyDiagnostic {
            function: "w".to_owned(),
            line: 2,
            kind: LegacyDiagnosticKind::Unsupported {
                description: crate::legacy_c::observation_leak::refusal(
                    1,
                    "__errno_location",
                    "34",
                ),
            },
        };
        let presented = sources.describe(&refusal_diag, "unit.c");
        assert_eq!(presented.site, "preprocessed line 2");
        assert!(
            presented
                .description
                .contains("acquisition at preprocessed line 1 rests on two uncorrelated"),
            "unexpected fallback presentation: {}",
            presented.description
        );
        assert!(!presented.description.contains("secret.c"));

        // An unrelated Unsupported refusal is preserved verbatim.
        let other = LegacyDiagnostic {
            function: "w".to_owned(),
            line: 2,
            kind: LegacyDiagnosticKind::Unsupported {
                description: "call to uncontracted function `foo`".to_owned(),
            },
        };
        assert_eq!(
            sources.describe(&other, "unit.c").description,
            "unsupported: call to uncontracted function `foo`"
        );
    }
}
