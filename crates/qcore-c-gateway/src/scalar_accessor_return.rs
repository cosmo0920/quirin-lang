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

/// Built-in C scalar type keywords admitted inside a leading `(T)` cast
/// around a scalar accessor dereference. Restricting casts to built-in
/// scalar keywords guarantees that no pointer (`*`), qualifier (`volatile`),
/// `void`, or arbitrary typedef (which could alias a pointer type) is read.
pub(crate) fn is_scalar_cast_keyword(token: &str) -> bool {
    matches!(
        token,
        "signed" | "unsigned" | "char" | "short" | "int" | "long" | "_Bool" | "float" | "double"
    )
}

/// The exact read-only return operand `*F()`, optionally wrapped in redundant
/// whole-operand parentheses, unary `+`/`-`, or built-in scalar casts `(T)`.
/// Returns the index of `F`.
///
/// Nothing else may stand in the operand: no actual argument, binary
/// arithmetic, pointer cast, qualifier cast, write (`=`, `+=`, `++`, `--`),
/// second dereference, address-of, comparison, member access, subscript, or
/// comma.
pub(crate) fn callee(texts: &[&str]) -> Option<usize> {
    let mut start = 0;
    let mut end = texts.len();
    loop {
        if start >= end {
            return None;
        }
        // Strip a single leading unary `+` or `-`. Reject consecutive `+`/`-`
        // tokens so split-tokenized `++` / `--` (mutating increment/decrement)
        // are never misread as nested unary signs.
        if matches!(texts[start], "-" | "+")
            && start + 1 < end
            && !matches!(texts[start + 1], "-" | "+")
        {
            start += 1;
            continue;
        }
        if texts[start] == "(" {
            // Find the matching `)` for `texts[start]`.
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
            let close = close?;
            if close == end - 1 {
                // Redundant parentheses enclosing the entire remaining operand.
                start += 1;
                end -= 1;
                continue;
            }
            // Leading built-in scalar cast `(T) <rest>`: non-empty scalar type
            // specifiers followed by a non-empty operand.
            let cast_tokens = &texts[start + 1..close];
            if !cast_tokens.is_empty()
                && cast_tokens.iter().all(|t| is_scalar_cast_keyword(t))
                && close + 1 < end
            {
                start = close + 1;
                continue;
            }
        }
        break;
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
            ("( * __error ( ) )", true),
            ("( * _errno ( ) )", true),
            ("- ( * __errno_location ( ) )", true),
            ("- * __errno_location ( )", true),
            ("+ ( * __errno_location ( ) )", true),
            ("+ * __errno_location ( )", true),
            ("( int ) ( * __errno_location ( ) )", true),
            ("( int ) * __errno_location ( )", true),
            ("( unsigned int ) ( * __errno_location ( ) )", true),
            ("- ( int ) ( * __errno_location ( ) )", true),
            ("( int ) ( - ( * __errno_location ( ) ) )", true),
            ("( int ) - ( * slot ( ) )", true),
            ("( * slot ( p ) )", false),
            ("( * slot ( ) ) + 1", false),
            ("- ( * slot ( ) ) + 1", false),
            ("( int ) ( * slot ( ) ) + 1", false),
            ("! ( * slot ( ) )", false),
            ("( * * slot ( ) )", false),
            ("& ( * slot ( ) )", false),
            ("( int * ) ( * slot ( ) )", false),
            ("( void * ) ( * slot ( ) )", false),
            ("( volatile int ) ( * slot ( ) )", false),
            ("( my_type ) ( * slot ( ) )", false),
            ("( * slot ( ) ) = 0", false),
            ("* slot ( ) = 0", false),
            ("( * slot ( ) ) += 1", false),
            ("++ ( * slot ( ) )", false),
            ("+ + ( * slot ( ) )", false),
            ("-- ( * slot ( ) )", false),
            ("- - ( * slot ( ) )", false),
            ("( * slot ( ) ) ++", false),
            ("( * slot ( ) ) + +", false),
            ("slot ( )", false),
            ("( int ) slot ( )", false),
            ("( * slot ( ) ) , 1", false),
            ("( * slot ( ) ) = = 1", false),
            ("slot ( ) [ 0 ]", false),
            ("* slot", false),
            ("* ( slot ) ( )", false),
            ("* 1slot ( )", false),
            ("( * slot ( ) ) ( )", false),
            ("( * slot ( ) ) )", false),
            ("( int )", false),
            ("-", false),
            ("", false),
        ] {
            let tokens = text.split_whitespace().collect::<Vec<_>>();
            assert_eq!(callee(&tokens).is_some(), accepted, "{text}");
        }
    }
}
