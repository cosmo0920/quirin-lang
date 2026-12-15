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

//! Canonical task digesting for the W3 obligation inventory.
//!
//! `docs/design/W3_OBLIGATIONS_EVIDENCE_V2.md` §1.1 requires a SHA-256 over
//! the canonical JSON serialization of the verification task. Open question 6
//! of that design pins the canonicalization rule rather than specifying a full
//! canonical-JSON form: every task type uses `BTreeMap`/`BTreeSet`/`Vec`, no
//! floats, and no `HashMap`, so `serde_json` emits a deterministic byte
//! string. A schema test enforces the rule on the source of this crate's task
//! modules; the serializer identity is recorded alongside the digest.
//!
//! The hash is implemented here rather than pulled from an external crate so
//! that `qcore-schemas` keeps its "serde types only, no workspace and no
//! analysis dependencies" character and remains the *only* dependency an
//! out-of-process provider needs.

/// Identifies the byte string the digest is taken over. Recorded next to a
/// task digest so a future canonicalization change is visible, not silent.
pub const CANONICAL_SERIALIZER: &str = "serde_json/compact/btree-only/v1";

const ROUND_CONSTANTS: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// SHA-256 of `bytes`, lowercase hexadecimal.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut state: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let mut message = bytes.to_vec();
    let bit_length = (bytes.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut schedule = [0_u32; 64];
        for (index, word) in block.as_chunks::<4>().0.iter().enumerate() {
            schedule[index] = u32::from_be_bytes(*word);
        }
        for index in 16..64 {
            let previous = schedule[index - 15];
            let ahead = schedule[index - 2];
            let s0 = previous.rotate_right(7) ^ previous.rotate_right(18) ^ (previous >> 3);
            let s1 = ahead.rotate_right(17) ^ ahead.rotate_right(19) ^ (ahead >> 10);
            schedule[index] = schedule[index - 16]
                .wrapping_add(s0)
                .wrapping_add(schedule[index - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(choice)
                .wrapping_add(ROUND_CONSTANTS[index])
                .wrapping_add(schedule[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut hex = String::with_capacity(64);
    for word in state {
        for byte in word.to_be_bytes() {
            hex.push_str(&format!("{byte:02x}"));
        }
    }
    hex
}

/// The one rule for a production integrity check over a checked-out text file
/// (card FQ-37, follow-up `CHECKOUT-CRLF-DIGEST-ACCEPTANCE-UNSCOPED`).
///
/// The file's raw bytes match a pin on every host. Only on Windows, where Git
/// may check pinned LF text out with CRLF, the bytes also match when removing
/// each CR that immediately precedes an LF recovers content whose SHA-256 is
/// the pin. Nothing else is relaxed: a CRLF off Windows, a lone CR and a CR at
/// the end of the file are refused. The sites that apply this rule are listed
/// in `docs/development/platform-evidence.md` ("Checkout line endings and
/// integrity digests").
///
/// Returns the content whose digest is `expected` (the raw bytes, or on
/// Windows the recovered LF content), so a caller analyses exactly the pinned
/// bytes; `None` when the bytes do not match.
#[must_use]
pub fn checkout_pinned_content<'a>(
    bytes: &'a [u8],
    expected: &str,
) -> Option<std::borrow::Cow<'a, [u8]>> {
    pinned_content_on_host(bytes, expected, cfg!(windows))
}

/// Whether checked-out `bytes` match the pinned SHA-256 `expected` under
/// [`checkout_pinned_content`]'s rule.
#[must_use]
pub fn matches_checkout_digest(bytes: &[u8], expected: &str) -> bool {
    checkout_pinned_content(bytes, expected).is_some()
}

/// The digest that identifies checked-out `bytes` when the accepted pins are
/// the digests `pinned` holds: the digest of the raw bytes, except that on
/// Windows it is the digest of the recovered LF content when only that one is
/// pinned ([`checkout_pinned_content`]'s rule).
#[must_use]
pub fn checkout_digest(bytes: &[u8], pinned: impl Fn(&str) -> bool) -> String {
    checkout_digest_on_host(bytes, pinned, cfg!(windows))
}

fn checkout_digest_on_host(bytes: &[u8], pinned: impl Fn(&str) -> bool, windows: bool) -> String {
    let raw = sha256_hex(bytes);
    if pinned(&raw) || !windows {
        return raw;
    }
    let recovered = sha256_hex(&strip_cr_before_lf(bytes));
    if pinned(&recovered) { recovered } else { raw }
}

fn pinned_content_on_host<'a>(
    bytes: &'a [u8],
    expected: &str,
    windows: bool,
) -> Option<std::borrow::Cow<'a, [u8]>> {
    if sha256_hex(bytes) == expected {
        return Some(std::borrow::Cow::Borrowed(bytes));
    }
    if !windows {
        return None;
    }
    let recovered = strip_cr_before_lf(bytes);
    (sha256_hex(&recovered) == expected).then_some(std::borrow::Cow::Owned(recovered))
}

/// `bytes` with every CR that immediately precedes an LF removed.
fn strip_cr_before_lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
            continue;
        }
        out.push(*byte);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_published_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Multi-block input exercising the length encoding past 55 bytes.
        assert_eq!(
            sha256_hex(&b"a".repeat(1000)),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
    }

    /// Card FQ-37's controls, both host arms on every host: a CR-altered file
    /// is refused off Windows; on Windows only the exact CRLF translation of
    /// the pinned LF content is accepted, and the recovered bytes are returned.
    #[test]
    fn checkout_digest_relaxes_only_the_windows_crlf_translation() {
        let pinned = sha256_hex(b"first\nsecond\n");
        for windows in [false, true] {
            assert_eq!(
                pinned_content_on_host(b"first\nsecond\n", &pinned, windows).as_deref(),
                Some(&b"first\nsecond\n"[..])
            );
            // A lone CR, a CR at the end of the file, a changed byte and an
            // added CR without its LF are refused on every host.
            for altered in [
                &b"first\rsecond\n"[..],
                b"first\nsecond\n\r",
                b"first\r\nsecond\r",
                b"first\r\nsecond\r\nx",
                b"first\r\r\nsecond\r\n",
            ] {
                assert!(pinned_content_on_host(altered, &pinned, windows).is_none());
                assert_eq!(
                    checkout_digest_on_host(altered, |d| d == pinned, windows),
                    sha256_hex(altered)
                );
            }
        }
        let translated = b"first\r\nsecond\r\n";
        assert!(pinned_content_on_host(translated, &pinned, false).is_none());
        assert_eq!(
            pinned_content_on_host(translated, &pinned, true).as_deref(),
            Some(&b"first\nsecond\n"[..])
        );
        assert_eq!(
            checkout_digest_on_host(translated, |d| d == pinned, false),
            sha256_hex(translated)
        );
        assert_eq!(
            checkout_digest_on_host(translated, |d| d == pinned, true),
            pinned
        );
        // Pinned content that itself carries CRLF matches only as its raw bytes.
        let crlf_pin = sha256_hex(translated);
        for windows in [false, true] {
            assert_eq!(
                pinned_content_on_host(translated, &crlf_pin, windows).as_deref(),
                Some(&translated[..])
            );
            assert!(pinned_content_on_host(b"first\nsecond\n", &crlf_pin, windows).is_none());
        }
        // The public entry points apply the rule of the host they run on.
        assert_eq!(matches_checkout_digest(translated, &pinned), cfg!(windows));
        assert!(!matches_checkout_digest(b"first\rsecond\n", &pinned));
    }
}
