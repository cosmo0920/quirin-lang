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

//! FQ-18 (follow-up AG3-ERRNO-RETURN): the scalar observation of an external
//! zero-argument accessor as a whole scalar `return` value, `return errno;`
//! after glibc's preprocessing (`return (*__errno_location ());`).
//!
//! The same admission as W48-BOTTOM-UP-BATCH3's condition route
//! (`scalar_accessor_condition`), at a second position, plus one more fact:
//! the enclosing function returns a scalar. No value, pointer identity,
//! nullness or summary fact is inferred from the returned scalar; the ordinary
//! checked call is retained before an exit that escapes nothing.
//! Faithful extraction and Rust/Lean correspondence remain boundary28
//! premises. `QCore.ScalarAccessorReturn` is the model.

/// The pure admission mirrored by `QCore.ScalarAccessorReturn.eligible`.
pub(crate) fn eligible(
    scalar_result: bool,
    external: bool,
    scalar: bool,
    empty: bool,
    none: bool,
    identity: bool,
) -> bool {
    scalar_result
        && crate::scalar_accessor_condition::eligible(external, scalar, empty, none, identity)
}

/// The exact return operand `*F()` or `(*F())`, with any number of redundant
/// whole-operand parentheses. Returns the index of `F`. Nothing else may
/// stand in the operand: no actual, arithmetic, cast, second dereference,
/// address, member access, subscript or comma.
pub(crate) fn callee(texts: &[&str]) -> Option<usize> {
    let mut start = 0;
    let mut end = texts.len();
    while texts.get(start) == Some(&"(") && end > start + 1 && texts[end - 1] == ")" {
        // Strip only a pair that encloses the whole remaining operand.
        let mut depth = 0usize;
        let mut close = None;
        for (i, text) in texts.iter().enumerate().take(end).skip(start) {
            match *text {
                "(" => depth += 1,
                ")" => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        close = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        if close != Some(end - 1) {
            break;
        }
        start += 1;
        end -= 1;
    }
    let ["*", name, "(", ")"] = &texts[start..end] else {
        return None;
    };
    let mut chars = name.chars();
    if !chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    Some(start + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eligibility_matches_every_lean_vector() {
        let proof = include_str!("../../../proof/QCore/ScalarAccessorReturn.lean");
        let mut expected = vec!["false"; 63];
        expected.push("true");
        let line = format!("def vectors : List Bool := [{}]", expected.join(", "));
        assert!(proof.contains(&line), "Lean vectors differ from Rust");
        for bits in 0..64 {
            assert_eq!(
                eligible(
                    bits & 32 != 0,
                    bits & 16 != 0,
                    bits & 8 != 0,
                    bits & 4 != 0,
                    bits & 2 != 0,
                    bits & 1 != 0
                ),
                bits == 63
            );
        }
    }

    #[test]
    fn only_the_whole_dereferenced_accessor_is_extracted() {
        for (text, accepted) in [
            ("( * __errno_location ( ) )", true),
            ("* __errno_location ( )", true),
            ("( ( * slot ( ) ) )", true),
            ("( * slot ( p ) )", false),
            ("( * slot ( ) ) + 1", false),
            ("- ( * slot ( ) )", false),
            ("! ( * slot ( ) )", false),
            ("( * * slot ( ) )", false),
            ("& ( * slot ( ) )", false),
            ("( int ) ( * slot ( ) )", false),
            ("( * slot ( ) ) , 1", false),
            ("( * slot ( ) ) = = 1", false),
            ("slot ( ) [ 0 ]", false),
            ("* slot", false),
            ("* ( slot ) ( )", false),
            ("* 1slot ( )", false),
            ("( * slot ( ) ) ( )", false),
            ("( * slot ( ) ) )", false),
            ("", false),
        ] {
            let tokens = text.split_whitespace().collect::<Vec<_>>();
            assert_eq!(callee(&tokens).is_some(), accepted, "{text}");
        }
    }
}
