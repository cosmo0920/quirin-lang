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

//! Cards **FQ-26** (`BARE-CONNECTIVE-NULL-LEAF-REFINEMENT`, rule 5h amended)
//! and `BARE-CONNECTIVE-NULL-LEAF-LOOP-POSITIONS`: the admission of a
//! call-free `if`/`while`/`for`/`do`-`while` connective's plan.
//!
//! A call-free controlling expression the whole-condition route admits as
//! neutral (`supported_expression`, both edges kept, nothing refined) and
//! that is no single null or distinct test may be lowered through rule 5h's
//! edges instead, so a null leaf refines its pointer on each edge it decides.
//! The plan is kept only when every premise holds; otherwise the neutral
//! reading stands byte for byte. `QCore.BareConnectiveNullLeaf.admit` is this
//! function; its vector is bound below.

/// Whether a call-free connective's desugared plan replaces the neutral
/// whole-condition reading.
///
/// * `supported`: the whole-condition route admitted the expression as a
///   custody-neutral `Decides` operand (the reading this plan refines);
/// * `whole_test`: the whole expression is already a single null or distinct
///   test, which keeps its own route;
/// * `pure`: no call, assignment, increment, decrement, comma or brace;
/// * `all_null_or_neutral`: every plan node is a `BranchOnNull` or a `NoOp`;
/// * `some_null`: at least one node is a `BranchOnNull`.
pub(crate) fn admit(
    supported: bool,
    whole_test: bool,
    pure: bool,
    all_null_or_neutral: bool,
    some_null: bool,
) -> bool {
    supported && !whole_test && pure && all_null_or_neutral && some_null
}

/// The lexical purity premise over a controlling expression's token texts
/// (the gateway's tokens are single punctuators): no brace, comma, increment,
/// decrement or assignment. An `=` is admitted only as the second character
/// of `==`, `!=`, `<=` or `>=`; `<<=` and `>>=` refuse. Over-refusing costs
/// only precision.
pub(crate) fn pure(texts: &[&str]) -> bool {
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "{" | "}" | "," | ";" => return false,
            "+" | "-" if texts.get(index + 1) == Some(text) => return false,
            "=" => {
                let previous = index.checked_sub(1).map(|i| texts[i]);
                let next = texts.get(index + 1).copied();
                if next == Some("=") {
                    // The first `=` of `==`.
                    continue;
                }
                let comparison = match previous {
                    Some("=" | "!") => true,
                    Some(shift @ ("<" | ">")) => {
                        index.checked_sub(2).map(|i| texts[i]) != Some(shift)
                    }
                    _ => false,
                };
                if !comparison {
                    return false;
                }
            }
            _ => {}
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{admit, pure};

    #[test]
    fn admission_matches_all_lean_vectors() {
        let proof = include_str!("../../../proof/QCore/BareConnectiveNullLeaf.lean");
        let expected = (0..32)
            .map(|bits: u32| bits == 0b10111)
            .map(|b| b.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        assert!(
            proof.contains(&format!("def vectors : List Bool := [{expected}]")),
            "the Lean vector differs from {expected}"
        );
        for bits in 0..32u32 {
            let decided = admit(
                bits & 16 != 0,
                bits & 8 != 0,
                bits & 4 != 0,
                bits & 2 != 0,
                bits & 1 != 0,
            );
            assert_eq!(decided, bits == 0b10111, "{bits:05b}");
        }
    }

    #[test]
    fn purity_admits_comparisons_and_refuses_effects() {
        let split = |text: &str| -> Vec<String> { text.chars().map(String::from).collect() };
        for admitted in [
            "!p&&n",
            "p==0||n",
            "p!=0&&n<=3",
            "n>=2&&!p",
            "n?!p:!q",
            "!(p&&n)",
        ] {
            let tokens = split(admitted);
            let texts = tokens.iter().map(String::as_str).collect::<Vec<_>>();
            assert!(pure(&texts), "{admitted}");
        }
        for refused in [
            "!p&&(n=1)",
            "!p&&n++",
            "!p&&n--",
            "!p&&(n<<=1)",
            "!p&&(n>>=1)",
            "!p&&(n+=1)",
            "!p&&(n,1)",
            "!p&&({1;})",
        ] {
            let tokens = split(refused);
            let texts = tokens.iter().map(String::as_str).collect::<Vec<_>>();
            assert!(!pure(&texts), "{refused}");
        }
    }
}
