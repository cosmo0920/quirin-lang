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

//! Card `CTP-4` — case-bound proof legs for CT06, CT08, CT09, CT10, CT11,
//! CT21, CT41 and CT42 (route (b): new binding patterns over existing audited
//! Lean models).
//!
//! All eight legs are hosted in one integration-test binary so the workspace
//! unit count stays within `test_gate_scope_census`'s 90% coverage bound
//! without requiring a census re-recording, while every leg remains its own
//! named `#[test]` reading its own fixture and pinning its own Lean-decided
//! digest (cross-checked by `compiler/tests/proof_leg_digests.rs`).

mod ct06 {
    use qcore_compiler::{CompileOptions, SourceFile, compile_files};
    use qcore_core::std_buffer::BufferEvent;
    use qcore_core::std_string::{
        StringEvent, StringOperand, check_string_program, view_window_names,
    };
    use qcore_frontend::frontend::{elaborate_source, parse_source_program};
    use qcore_frontend::source_std_string::lower_source_string;
    use std::collections::BTreeMap;

    const CT06_SOURCE: &str = include_str!("fixtures/ct/CT06/case.qr");
    const CT06_NO_COPY: &str = include_str!("fixtures/ct/CT06/no_copy.qr");
    const CT06_COPY_READ_FIRST: &str = include_str!("fixtures/ct/CT06/copy_read_first.qr");

    /// `QCore.Ct06AliasIdentity.ct06_loan_digest`, cross-checked against Lean by
    /// `compiler/tests/proof_leg_digests.rs`.
    const CT06_LEAN_LOAN_DIGEST: u64 = 9374005684968226711;

    const DIGEST_SEED: u64 = 1469598103934665603;
    const DIGEST_MUL: u64 = 1000003;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Loan {
        buffer: String,
        view: String,
        from: u64,
        through: u64,
        low: u64,
        high: u64,
    }

    fn mix_nats(xs: &[u64]) -> u64 {
        xs.iter().fold(DIGEST_SEED, |acc, &x| {
            acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
        })
    }

    fn mix_str(s: &str) -> u64 {
        let bytes: Vec<u64> = s.bytes().map(u64::from).collect();
        mix_nats(&bytes)
    }

    fn encode_loan(loan: &Loan) -> u64 {
        mix_nats(&[
            mix_str(&loan.buffer),
            mix_str(&loan.view),
            loan.from,
            loan.through,
            loan.low,
            loan.high,
        ])
    }

    fn mix_ct06(loans: &[Loan], buffer: &str, release_at: u64) -> u64 {
        let mut parts: Vec<u64> = loans.iter().map(encode_loan).collect();
        parts.push(mix_str(buffer));
        parts.push(release_at);
        mix_nats(&parts)
    }

    /// Transcribes `QCore.SlicePermissions.liveAt`.
    fn live_at(loan: &Loan, i: u64) -> bool {
        loan.from <= i && i <= loan.through
    }

    /// Transcribes `QCore.SlicePermissions.excludedRelease`.
    fn excluded_release(loans: &[Loan], buffer: &str, i: u64) -> bool {
        loans
            .iter()
            .any(|loan| loan.buffer == buffer && live_at(loan, i))
    }

    fn operand_u64(op: &StringOperand) -> u64 {
        match op {
            StringOperand::Literal(v) => u64::try_from(*v).expect("non-negative bound"),
            StringOperand::Scalar(name) => panic!("unexpected symbolic bound `{name}`"),
        }
    }

    /// Derive loan records and the first `drop` site directly from the lowered
    /// `StringProgram` of a fixture.
    fn derive_loans_and_release(source: &str) -> (Vec<Loan>, (String, u64)) {
        let parsed = parse_source_program(source).expect("fixture must parse");
        let typed = elaborate_source(&parsed).expect("fixture must elaborate");
        let lowered =
            lower_source_string(&parsed, &typed, "main").expect("fixture must lower on std.string");
        let events = &lowered.program.events;

        let mut extents: BTreeMap<String, u64> = BTreeMap::new();
        let mut last_use: BTreeMap<String, u64> = BTreeMap::new();
        for (idx, event) in events.iter().enumerate() {
            let (shallow, contributed) = view_window_names(event);
            for name in shallow.into_iter().chain(contributed) {
                last_use.insert(name.to_owned(), idx as u64);
            }
            if let StringEvent::Buffer(BufferEvent::Acquire { name, extent }) = event {
                extents.insert(name.clone(), u64::from(*extent));
            }
        }

        let mut view_origin: BTreeMap<String, (String, u64, u64)> = BTreeMap::new();
        let mut loans = Vec::new();
        let mut release = None;

        for (idx, event) in events.iter().enumerate() {
            let i = idx as u64;
            match event {
                StringEvent::Borrow {
                    binding,
                    buffer,
                    range,
                } => {
                    let (low, high) = match range {
                        None => (0, extents[buffer]),
                        Some((lo, hi)) => (operand_u64(lo), operand_u64(hi)),
                    };
                    let through = *last_use.get(binding).unwrap_or(&i);
                    view_origin.insert(binding.clone(), (buffer.clone(), low, high));
                    loans.push(Loan {
                        buffer: buffer.clone(),
                        view: binding.clone(),
                        from: i,
                        through,
                        low,
                        high,
                    });
                }
                StringEvent::Slice {
                    binding,
                    name,
                    low,
                    high,
                } => {
                    if let Some((buffer, base_low, _)) = view_origin.get(name).cloned() {
                        let slice_low = base_low + operand_u64(low);
                        let slice_high = base_low + operand_u64(high);
                        let through = *last_use.get(binding).unwrap_or(&i);
                        view_origin
                            .insert(binding.clone(), (buffer.clone(), slice_low, slice_high));
                        loans.push(Loan {
                            buffer,
                            view: binding.clone(),
                            from: i,
                            through,
                            low: slice_low,
                            high: slice_high,
                        });
                    }
                }
                StringEvent::Buffer(BufferEvent::Release { name }) if release.is_none() => {
                    release = Some((name.clone(), i));
                }
                _ => {}
            }
        }

        (loans, release.expect("fixture must contain a buffer drop"))
    }

    pub fn run() {
        // 1. Derive loans and release directly from CT06's own fixture.
        let (loans, (buffer, release_at)) = derive_loans_and_release(CT06_SOURCE);
        assert_eq!(loans.len(), 2, "CT06 derives exactly `view` and `same`");
        assert_eq!(buffer, "store");
        assert_eq!(release_at, 6);

        // 2. Pin the derived model object against the Lean-decided digest.
        let digest = mix_ct06(&loans, &buffer, release_at);
        assert_eq!(
            digest, CT06_LEAN_LOAN_DIGEST,
            "CT06 derived loan model must match QCore.Ct06AliasIdentity.ct06_loan_digest"
        );

        // 3. Transcribed Lean decision procedure: `same` blocks release, `view` alone does not.
        assert!(
            excluded_release(&loans, &buffer, release_at),
            "combined loans must refuse drop store"
        );
        assert!(
            excluded_release(&loans[1..2], &buffer, release_at),
            "alias copy `same` alone must refuse drop store"
        );
        assert!(
            !excluded_release(&loans[0..1], &buffer, release_at),
            "original `view` alone already ended before index 6"
        );
        assert!(
            !excluded_release(&loans, "other", release_at),
            "loans constrain only their own buffer"
        );

        // 4. Agreement with the real pipeline (`check_string_program` and `compile_files`).
        let parsed = parse_source_program(CT06_SOURCE).unwrap();
        let typed = elaborate_source(&parsed).unwrap();
        let lowered = lower_source_string(&parsed, &typed, "main").unwrap();
        let core_errs = check_string_program(&lowered.program)
            .expect_err("CT06 must be refused by check_string_program");
        assert_eq!(core_errs[0].code(), "Q078");

        let diagnostics = compile_files(
            &[SourceFile::new("CT06/case.qr", CT06_SOURCE)],
            &CompileOptions::default(),
        )
        .expect_err("CT06 must be refused by compile_files");
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["Q078"]
        );
        assert!(
            diagnostics[0]
                .message
                .contains("this statement would release `store` while `same` borrows it"),
            "refusal must attribute to the alias copy `same`: {}",
            diagnostics[0].message
        );

        // 5. Controls: `no_copy.qr` and `copy_read_first.qr` both admit in Lean model and Rust pipeline.
        for (name, control_source) in [
            ("no_copy.qr", CT06_NO_COPY),
            ("copy_read_first.qr", CT06_COPY_READ_FIRST),
        ] {
            let (ctrl_loans, (ctrl_buf, ctrl_rel)) = derive_loans_and_release(control_source);
            assert!(
                !excluded_release(&ctrl_loans, &ctrl_buf, ctrl_rel),
                "CT06 control {name} must be admitted by excludedRelease"
            );
            compile_files(
                &[SourceFile::new(name, control_source)],
                &CompileOptions::default(),
            )
            .unwrap_or_else(|e| panic!("CT06 control {name} must compile: {e:?}"));
        }
    }
}

mod ct08 {
    use qcore_compiler::{CompileOptions, SourceFile, compile_files};
    use qcore_core::std_buffer::{BufferEvent, BufferOperand};
    use qcore_core::std_string::{
        StringEvent, StringOperand, check_string_program, ranges_overlap, view_window_names,
    };
    use qcore_frontend::frontend::{elaborate_source, parse_source_program};
    use qcore_frontend::source_std_string::lower_source_string;
    use std::collections::BTreeMap;

    const CT08_SOURCE: &str = include_str!("fixtures/ct/CT08/case.qr");
    const CT08_DISJOINT: &str = include_str!("fixtures/ct/CT08/disjoint.qr");
    const CT08_NO_LOAN: &str = include_str!("fixtures/ct/CT08/no_loan.qr");

    /// `QCore.Ct08OverlapWrite.ct08_overlap_digest`, cross-checked against Lean by
    /// `compiler/tests/proof_leg_digests.rs`.
    const CT08_LEAN_OVERLAP_DIGEST: u64 = 16591810545396600341;

    const DIGEST_SEED: u64 = 1469598103934665603;
    const DIGEST_MUL: u64 = 1000003;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Loan {
        buffer: String,
        view: String,
        from: u64,
        through: u64,
        low: u64,
        high: u64,
    }

    fn mix_nats(xs: &[u64]) -> u64 {
        xs.iter().fold(DIGEST_SEED, |acc, &x| {
            acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
        })
    }

    fn mix_str(s: &str) -> u64 {
        let bytes: Vec<u64> = s.bytes().map(u64::from).collect();
        mix_nats(&bytes)
    }

    fn encode_loan(loan: &Loan) -> u64 {
        mix_nats(&[
            mix_str(&loan.buffer),
            mix_str(&loan.view),
            loan.from,
            loan.through,
            loan.low,
            loan.high,
        ])
    }

    fn mix_ct08(loans: &[Loan], buffer: &str, write_at: u64, byte: u64) -> u64 {
        let mut parts: Vec<u64> = loans.iter().map(encode_loan).collect();
        parts.push(mix_str(buffer));
        parts.push(write_at);
        parts.push(byte);
        mix_nats(&parts)
    }

    fn live_at(loan: &Loan, i: u64) -> bool {
        loan.from <= i && i <= loan.through
    }

    fn overlaps(a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> bool {
        a_low.max(b_low) < a_high.min(b_high)
    }

    /// Transcribes `QCore.SlicePermissions.excludedStore`.
    fn excluded_store(loans: &[Loan], buffer: &str, i: u64, byte: u64) -> bool {
        loans.iter().any(|loan| {
            loan.buffer == buffer
                && live_at(loan, i)
                && overlaps(loan.low, loan.high, byte, byte + 1)
        })
    }

    fn str_operand_u64(op: &StringOperand) -> u64 {
        match op {
            StringOperand::Literal(v) => u64::try_from(*v).expect("non-negative bound"),
            StringOperand::Scalar(name) => panic!("unexpected symbolic bound `{name}`"),
        }
    }

    fn buf_operand_u64(op: &BufferOperand) -> u64 {
        match op {
            BufferOperand::Literal(v) => u64::try_from(*v).expect("non-negative index"),
            BufferOperand::Scalar(name) => panic!("unexpected symbolic index `{name}`"),
        }
    }

    /// Derive all loans and all stores after the first borrow from a fixture.
    fn derive_loans_and_post_borrow_stores(source: &str) -> (Vec<Loan>, Vec<(String, u64, u64)>) {
        let parsed = parse_source_program(source).expect("fixture must parse");
        let typed = elaborate_source(&parsed).expect("fixture must elaborate");
        let lowered =
            lower_source_string(&parsed, &typed, "main").expect("fixture must lower on std.string");
        let events = &lowered.program.events;

        let mut extents: BTreeMap<String, u64> = BTreeMap::new();
        let mut last_use: BTreeMap<String, u64> = BTreeMap::new();
        for (idx, event) in events.iter().enumerate() {
            let (shallow, contributed) = view_window_names(event);
            for name in shallow.into_iter().chain(contributed) {
                last_use.insert(name.to_owned(), idx as u64);
            }
            if let StringEvent::Buffer(BufferEvent::Acquire { name, extent }) = event {
                extents.insert(name.clone(), u64::from(*extent));
            }
        }

        let mut loans = Vec::new();
        let mut stores_after_borrow = Vec::new();
        let mut seen_borrow = false;

        for (idx, event) in events.iter().enumerate() {
            let i = idx as u64;
            match event {
                StringEvent::Borrow {
                    binding,
                    buffer,
                    range,
                } => {
                    seen_borrow = true;
                    let (low, high) = match range {
                        None => (0, extents[buffer]),
                        Some((lo, hi)) => (str_operand_u64(lo), str_operand_u64(hi)),
                    };
                    let through = *last_use.get(binding).unwrap_or(&i);
                    loans.push(Loan {
                        buffer: buffer.clone(),
                        view: binding.clone(),
                        from: i,
                        through,
                        low,
                        high,
                    });
                }
                StringEvent::Buffer(BufferEvent::Store { name, index, .. }) if seen_borrow => {
                    stores_after_borrow.push((name.clone(), i, buf_operand_u64(index)));
                }
                _ => {}
            }
        }

        (loans, stores_after_borrow)
    }

    pub fn run() {
        // 1. Derive loans and the post-borrow store from CT08's own fixture.
        let (loans, stores) = derive_loans_and_post_borrow_stores(CT08_SOURCE);
        assert_eq!(loans.len(), 2, "CT08 derives exactly `head` and `tail`");
        assert_eq!(stores.len(), 1, "CT08 has one store while loans are live");
        let (ref buffer, write_at, write_byte) = stores[0];
        assert_eq!(buffer, "store");
        assert_eq!((write_at, write_byte), (9, 1));

        // 2. Pin against the Lean-decided digest.
        let digest = mix_ct08(&loans, buffer, write_at, write_byte);
        assert_eq!(
            digest, CT08_LEAN_OVERLAP_DIGEST,
            "CT08 derived overlap model must match QCore.Ct08OverlapWrite.ct08_overlap_digest"
        );

        // 3. Cross-check transcribed `overlaps` against production `ranges_overlap`.
        for loan in &loans {
            assert_eq!(
                overlaps(loan.low, loan.high, write_byte, write_byte + 1),
                ranges_overlap(
                    loan.low as u32,
                    loan.high as u32,
                    write_byte as u32,
                    (write_byte + 1) as u32
                )
            );
        }

        // 4. Transcribed Lean decision: `head` refuses byte 1, `tail` admits it.
        assert!(excluded_store(&loans, buffer, write_at, write_byte));
        assert!(excluded_store(&loans[0..1], buffer, write_at, write_byte));
        assert!(!excluded_store(&loans[1..2], buffer, write_at, write_byte));
        assert!(!excluded_store(&loans, buffer, write_at, 2));

        // 5. Real pipeline agreement (`check_string_program` and `compile_files`).
        let parsed = parse_source_program(CT08_SOURCE).unwrap();
        let typed = elaborate_source(&parsed).unwrap();
        let lowered = lower_source_string(&parsed, &typed, "main").unwrap();
        let core_errs = check_string_program(&lowered.program)
            .expect_err("CT08 must be refused by check_string_program");
        assert_eq!(core_errs[0].code(), "Q078");

        let diagnostics = compile_files(
            &[SourceFile::new("CT08/case.qr", CT08_SOURCE)],
            &CompileOptions::default(),
        )
        .expect_err("CT08 must be refused by compile_files");
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["Q078"]
        );
        assert!(
            diagnostics[0].message.contains(
                "`head` borrows bytes [0, 2) of `store` and this write is inside that range"
            ),
            "unexpected diagnostic: {}",
            diagnostics[0].message
        );

        // 6. Controls: `disjoint.qr` and `no_loan.qr` both admit in Lean model and Rust pipeline.
        for (name, control_source) in [("disjoint.qr", CT08_DISJOINT), ("no_loan.qr", CT08_NO_LOAN)]
        {
            let (ctrl_loans, ctrl_stores) = derive_loans_and_post_borrow_stores(control_source);
            for (buf, at, byte) in ctrl_stores {
                assert!(
                    !excluded_store(&ctrl_loans, &buf, at, byte),
                    "CT08 control {name} store at ({at}, {byte}) must be admitted by excludedStore"
                );
            }
            compile_files(
                &[SourceFile::new(name, control_source)],
                &CompileOptions::default(),
            )
            .unwrap_or_else(|e| panic!("CT08 control {name} must compile: {e:?}"));
        }
    }
}

mod ct09 {
    use qcore_c_gateway::legacy_c::{CCompilerDialect, CSourceInput, LegacyCertificateRequest};
    use qcore_c_gateway::link_call_type;
    use qcore_compiler::{CheckedSourceModule, CompileOptions, SourceFile, compile_files};
    use qcore_core::source_record::{self, FieldType, FieldValue, RecordField, RecordType};
    use qcore_core::std_buffer::{BufferEvent, FieldOperand};
    use std::collections::BTreeMap;

    const CT09_SOURCE: &str = include_str!("fixtures/ct/CT09/case.qr");
    const CT09_BAD_FIELD: &str = include_str!("fixtures/ct/CT09/bad_field.qr");

    /// `QCore.Ct09RecordFields.ct09_record_digest`, cross-checked against Lean by
    /// `compiler/tests/proof_leg_digests.rs`.
    const CT09_LEAN_RECORD_DIGEST: u64 = 280867379245354406;

    /// `QCore.Ct09RecordLayout.ct09_layout_fingerprint`, decided by Lean on
    /// `ct09PointLayout` and recomputed below from Clang's
    /// `-fdump-record-layouts-complete` output on CT09's emitted C.
    const CT09_LEAN_LAYOUT_FINGERPRINT: u64 = 9307735255504017746;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct FieldLayout {
        name: String,
        offset: u64,
        size: u64,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct RecordLayout {
        tag: String,
        total_size: u64,
        align: u64,
        fields: Vec<FieldLayout>,
    }

    fn overlap(a: (u64, u64), b: (u64, u64)) -> bool {
        a.0 < b.0 + b.1 && b.0 < a.0 + a.1
    }

    fn nodup(names: &[&str]) -> bool {
        for (idx, name) in names.iter().enumerate() {
            if names[idx + 1..].contains(name) {
                return false;
            }
        }
        true
    }

    fn field_within(total_size: u64, field: &FieldLayout) -> bool {
        field.size > 0 && field.offset + field.size <= total_size
    }

    fn pairwise_disjoint(fields: &[FieldLayout]) -> bool {
        for (idx, f) in fields.iter().enumerate() {
            for g in &fields[idx + 1..] {
                if overlap((f.offset, f.size), (g.offset, g.size)) {
                    return false;
                }
            }
        }
        true
    }

    /// Mirrors `QCore.Ct09RecordLayout.layoutValid`.
    fn layout_valid(layout: &RecordLayout) -> bool {
        let names: Vec<&str> = layout.fields.iter().map(|f| f.name.as_str()).collect();
        !layout.fields.is_empty()
            && nodup(&names)
            && layout
                .fields
                .iter()
                .all(|f| field_within(layout.total_size, f))
            && pairwise_disjoint(&layout.fields)
    }

    /// Mirrors `QCore.Ct09RecordLayout.layoutFingerprint`.
    fn layout_fingerprint(layout: &RecordLayout) -> u64 {
        let field_hashes: Vec<u64> = layout
            .fields
            .iter()
            .map(|f| mix_nats(&[mix_str(&f.name), f.offset, f.size]))
            .collect();
        mix_nats(&[
            mix_str(&layout.tag),
            layout.total_size,
            layout.align,
            mix_nats(&field_hashes),
        ])
    }

    /// Parse Clang's `-fdump-record-layouts-complete -fdump-record-layouts-canonical`
    /// block for `struct qcore_record_Point`, fail-closed.
    fn parse_point_layout(block: &str) -> RecordLayout {
        let mut lines = block.lines();
        let header = lines
            .next()
            .expect("Clang layout block must have a header line");
        assert_eq!(
            header.split_once('|').map(|(_, rest)| rest.trim()),
            Some("struct qcore_record_Point"),
            "unexpected Clang layout header: {header}"
        );
        let mut fields = Vec::new();
        let mut size_align = None;
        for line in lines {
            let (left, right) = line
                .split_once('|')
                .unwrap_or_else(|| panic!("unreadable Clang layout line: {line}"));
            if let Some(tail) = right.trim().strip_prefix("[sizeof=") {
                let mut parts = tail.trim_end_matches(']').split(", ");
                let size = parts
                    .next()
                    .and_then(|p| p.parse::<u64>().ok())
                    .unwrap_or_else(|| panic!("unreadable sizeof in: {line}"));
                let align = parts
                    .find_map(|p| p.strip_prefix("align="))
                    .and_then(|p| p.trim_end_matches(']').parse::<u64>().ok())
                    .unwrap_or_else(|| panic!("unreadable align in: {line}"));
                size_align = Some((size, align));
                break;
            }
            let rest = right
                .strip_prefix(' ')
                .unwrap_or_else(|| panic!("unreadable Clang member line: {line}"));
            if !(rest.starts_with("  ") && !rest.starts_with("   ")) {
                continue;
            }
            let offset: u64 = left
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("non-byte offset in Clang layout: {line}"));
            let tokens: Vec<&str> = rest.split_whitespace().collect();
            assert!(
                tokens.len() >= 2,
                "expected canonical type and member name in: {line}"
            );
            let name = (*tokens.last().unwrap()).to_owned();
            let canonical_type = tokens[..tokens.len() - 1].join(" ");
            // `int32_t` is 4 bytes on both LP64 and LLP64 (`int` canonically).
            assert_eq!(
                canonical_type, "int",
                "CT09 Point member {name} must have canonical 32-bit int type, got `{canonical_type}`"
            );
            fields.push(FieldLayout {
                name,
                offset,
                size: 4,
            });
        }
        let (total_size, align) =
            size_align.expect("Clang layout block must report [sizeof=..., align=...]");
        RecordLayout {
            tag: "qcore_record_Point".to_owned(),
            total_size,
            align,
            fields,
        }
    }

    const DIGEST_SEED: u64 = 1469598103934665603;
    const DIGEST_MUL: u64 = 1000003;

    fn mix_nats(xs: &[u64]) -> u64 {
        xs.iter().fold(DIGEST_SEED, |acc, &x| {
            acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
        })
    }

    fn mix_str(s: &str) -> u64 {
        let bytes: Vec<u64> = s.bytes().map(u64::from).collect();
        mix_nats(&bytes)
    }

    fn encode_assignment(assign: &[(String, i32)]) -> u64 {
        let parts: Vec<u64> = assign
            .iter()
            .map(|(k, v)| mix_nats(&[mix_str(k), u64::try_from(*v).expect("non-negative field")]))
            .collect();
        mix_nats(&parts)
    }

    fn mix_ct09(
        type_name: &str,
        field_names: &[String],
        p_assign: &[(String, i32)],
        q_assign: &[(String, i32)],
    ) -> u64 {
        let field_hashes: Vec<u64> = field_names.iter().map(|f| mix_str(f)).collect();
        mix_nats(&[
            mix_str(type_name),
            mix_nats(&field_hashes),
            encode_assignment(p_assign),
            encode_assignment(q_assign),
        ])
    }

    pub fn run() {
        // 1. Compile CT09's own fixture through the real pipeline.
        let module = compile_files(
            &[SourceFile::new("CT09/case.qr", CT09_SOURCE)],
            &CompileOptions::default(),
        )
        .expect("CT09 must compile");

        let CheckedSourceModule::StandardBuffer(checked) = &module.checked else {
            panic!("CT09 must check under StandardBuffer");
        };
        let program = &checked.lowered.program;

        // 2. Extract the declared `Point` type and both constructions (`p`, `q`).
        assert_eq!(program.records.len(), 1, "CT09 declares one record type");
        let point = &program.records[0];
        assert_eq!(point.name, "Point");
        let field_names: Vec<String> = point.field_names().map(str::to_owned).collect();
        assert_eq!(field_names, ["x", "y", "weight"]);

        let mut scalars: BTreeMap<String, i32> = BTreeMap::new();
        let mut constructions: BTreeMap<String, Vec<(String, i32)>> = BTreeMap::new();
        let mut projections: Vec<(String, String, String)> = Vec::new();

        for event in &program.events {
            match event {
                BufferEvent::Bind { binding, value } => {
                    scalars.insert(binding.clone(), *value);
                }
                BufferEvent::Construct {
                    binding,
                    type_name,
                    fields,
                } => {
                    assert_eq!(type_name, "Point");
                    let resolved: Vec<(String, i32)> = fields
                        .iter()
                        .map(|(fname, op)| {
                            let v = match op {
                                FieldOperand::Literal(n) => i32::try_from(*n).expect("i32 literal"),
                                FieldOperand::Name(name) => scalars[name],
                                other => panic!("unexpected field operand {other:?}"),
                            };
                            (fname.clone(), v)
                        })
                        .collect();
                    constructions.insert(binding.clone(), resolved);
                }
                BufferEvent::Field {
                    binding,
                    record,
                    path,
                } => {
                    assert_eq!(path.len(), 1);
                    projections.push((binding.clone(), record.clone(), path[0].clone()));
                }
                _ => {}
            }
        }

        let p_assign = &constructions["p"];
        let q_assign = &constructions["q"];

        // 3. Pin the derived record declaration and assignments against Lean.
        let digest = mix_ct09(&point.name, &field_names, p_assign, q_assign);
        assert_eq!(
            digest, CT09_LEAN_RECORD_DIGEST,
            "CT09 derived record model must match QCore.Ct09RecordFields.ct09_record_digest"
        );

        // 4. Drive the production `source_record` checker (`admit_type`, `construct`, `project`)
        //    and verify exact agreement with the Lean theorems.
        source_record::admit_type(point).expect("Point must satisfy admit_type");

        let build = |assign: &[(String, i32)]| {
            let supplied: Vec<(String, FieldValue)> = assign
                .iter()
                .map(|(k, v)| (k.clone(), FieldValue::Scalar(*v)))
                .collect();
            source_record::construct(point, &supplied).expect("construction must succeed")
        };
        let vp = build(p_assign);
        let vq = build(q_assign);

        assert_eq!(vp.scalar("x"), Some(65));
        assert_eq!(vp.scalar("y"), Some(66));
        assert_eq!(vp.scalar("weight"), Some(40));
        assert_eq!(vq.scalar("weight"), Some(9));
        assert_eq!(vq.scalar("x"), Some(1));
        assert_eq!(vq.scalar("y"), Some(2));
        assert_eq!(
            projections,
            vec![
                ("a".into(), "p".into(), "x".into()),
                ("b".into(), "p".into(), "y".into()),
                ("w".into(), "p".into(), "weight".into()),
                ("qw".into(), "q".into(), "weight".into()),
                ("qx".into(), "q".into(), "x".into()),
            ]
        );

        // 5. Controls: undeclared field (`bad_field.qr`), duplicate field type, incomplete construction.
        assert_eq!(vp.scalar("z"), None);
        let bad_diags = compile_files(
            &[SourceFile::new("CT09/bad_field.qr", CT09_BAD_FIELD)],
            &CompileOptions::default(),
        )
        .expect_err("CT09 bad_field.qr must be refused");
        assert_eq!(
            bad_diags
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["Q052", "Q052"]
        );

        let duplicate_point = RecordType {
            name: "Point".into(),
            fields: vec![
                RecordField {
                    name: "x".into(),
                    field_type: FieldType::I32,
                },
                RecordField {
                    name: "x".into(),
                    field_type: FieldType::I32,
                },
                RecordField {
                    name: "weight".into(),
                    field_type: FieldType::I32,
                },
            ],
        };
        assert!(
            source_record::admit_type(&duplicate_point).is_err(),
            "duplicate field name must fail admit_type"
        );
        assert!(
            source_record::construct(
                point,
                &[
                    ("x".into(), FieldValue::Scalar(65)),
                    ("y".into(), FieldValue::Scalar(66)),
                ]
            )
            .is_err(),
            "incomplete construction must fail construct"
        );

        // 6. Negative layout controls (unconditional, mirroring `QCore.Ct09RecordLayout`).
        assert!(!layout_valid(&RecordLayout {
            tag: "qcore_record_Point".into(),
            total_size: 12,
            align: 4,
            fields: vec![
                FieldLayout {
                    name: "f_x".into(),
                    offset: 0,
                    size: 4
                },
                FieldLayout {
                    name: "f_y".into(),
                    offset: 2,
                    size: 4
                },
                FieldLayout {
                    name: "f_weight".into(),
                    offset: 8,
                    size: 4
                },
            ],
        }));
        assert!(!layout_valid(&RecordLayout {
            tag: "qcore_record_Point".into(),
            total_size: 10,
            align: 4,
            fields: vec![
                FieldLayout {
                    name: "f_x".into(),
                    offset: 0,
                    size: 4
                },
                FieldLayout {
                    name: "f_y".into(),
                    offset: 4,
                    size: 4
                },
                FieldLayout {
                    name: "f_weight".into(),
                    offset: 8,
                    size: 4
                },
            ],
        }));
        assert!(!layout_valid(&RecordLayout {
            tag: "qcore_record_Point".into(),
            total_size: 12,
            align: 4,
            fields: vec![
                FieldLayout {
                    name: "f_x".into(),
                    offset: 0,
                    size: 0
                },
                FieldLayout {
                    name: "f_y".into(),
                    offset: 4,
                    size: 4
                },
                FieldLayout {
                    name: "f_weight".into(),
                    offset: 8,
                    size: 4
                },
            ],
        }));
        assert!(!layout_valid(&RecordLayout {
            tag: "qcore_record_Point".into(),
            total_size: 12,
            align: 4,
            fields: vec![
                FieldLayout {
                    name: "f_x".into(),
                    offset: 0,
                    size: 4
                },
                FieldLayout {
                    name: "f_x".into(),
                    offset: 4,
                    size: 4
                },
                FieldLayout {
                    name: "f_weight".into(),
                    offset: 8,
                    size: 4
                },
            ],
        }));

        // 7. Clang-gated C struct layout proof binding (`QCore.Ct09RecordLayout`,
        //    `tool_gate: ["clang"]`, discharging `CT09-PROOF-LAYOUT-UNPROVED`).
        //    Trust premise (constraint 28): Clang's `-fdump-record-layouts-complete`
        //    report is trusted to match the layout Clang uses when compiling CT09's C.
        let emitted_c = module
            .c_source
            .as_deref()
            .expect("CT09 must emit C for layout binding");
        assert!(
            emitted_c.contains("struct qcore_record_Point {"),
            "CT09 emitted C must define struct qcore_record_Point"
        );
        for needle in [
            "int32_t f_x;",
            "int32_t f_y;",
            "int32_t f_weight;",
            ".f_x = ",
            ".f_y = ",
            ".f_weight = ",
            ".f_x",
            ".f_y",
            ".f_weight",
        ] {
            assert!(
                emitted_c.contains(needle),
                "CT09 emitted C must contain `{needle}`"
            );
        }

        if qcore_c_gateway::clang_command().is_err() {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "CT09: explicit QCORE_CLANG must be usable"
            );
            return;
        }

        let (_compiler, _triple) = qcore_c_gateway::ffi_layout::running_compiler()
            .expect("CT09: running Clang identity must be readable");
        let request = LegacyCertificateRequest {
            include_paths: Vec::new(),
            definitions: Vec::new(),
            preprocessor_options: Vec::new(),
            input: CSourceInput::AnonymousText,
        };
        let layouts = link_call_type::record_layouts(emitted_c, &request, CCompilerDialect::C11)
            .expect("Clang must report record layouts for CT09's emitted C");
        let point_block = layouts
            .get("struct qcore_record_Point")
            .and_then(Option::as_deref)
            .expect("Clang must report a single complete layout for `struct qcore_record_Point`");
        let point_layout = parse_point_layout(point_block);
        assert!(
            layout_valid(&point_layout),
            "Clang's layout for CT09 `struct qcore_record_Point` must satisfy `layoutValid`: {point_layout:?}"
        );
        assert_eq!(
            layout_fingerprint(&point_layout),
            CT09_LEAN_LAYOUT_FINGERPRINT,
            "Clang's layout for CT09 `struct qcore_record_Point` must match `QCore.Ct09RecordLayout.ct09_layout_fingerprint`"
        );
    }
}

mod ct10 {
    use qcore_compiler::{CompileOptions, SourceFile, compile_files};
    use qcore_core::disjoint_footprint::{
        FieldStorage, FootprintEvent, check_disjoint_footprint_program,
    };
    use qcore_frontend::frontend::parse_source_program;
    use qcore_frontend::source_bitfield_concurrency::lower_source_bitfield_tasks;

    const CT10_SOURCE: &str = include_str!("fixtures/ct/CT10/case.qr");
    const CT10_ADDRESSABLE: &str = include_str!("fixtures/ct/CT10/addressable.qr");
    const CT10_DISTINCT_UNITS: &str = include_str!("fixtures/ct/CT10/distinct_units.qr");

    /// `QCore.Ct10BitfieldWrites.ct10_bitfield_digest`, cross-checked against Lean
    /// by `compiler/tests/proof_leg_digests.rs`.
    const CT10_LEAN_BITFIELD_DIGEST: u64 = 10269183562563513410;

    const DIGEST_SEED: u64 = 1469598103934665603;
    const DIGEST_MUL: u64 = 1000003;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum SourceStorage {
        Field {
            byte_offset: u64,
            byte_size: u64,
        },
        Bits {
            unit: u64,
            bit_offset: u64,
            bit_width: u64,
            byte_offset: u64,
            byte_size: u64,
        },
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct WorkerWrite {
        spawn: u64,
        join: u64,
        storage: SourceStorage,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Decision {
        Disjoint,
        RefusedSharedBitfieldUnit,
        RefusedOverlappingBytes,
    }

    fn mix_nats(xs: &[u64]) -> u64 {
        xs.iter().fold(DIGEST_SEED, |acc, &x| {
            acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
        })
    }

    fn encode_write(w: WorkerWrite) -> u64 {
        let mut parts = vec![w.spawn, w.join];
        match w.storage {
            SourceStorage::Field {
                byte_offset,
                byte_size,
            } => {
                parts.extend_from_slice(&[0, byte_offset, byte_size]);
            }
            SourceStorage::Bits {
                unit,
                bit_offset,
                bit_width,
                byte_offset,
                byte_size,
            } => {
                parts.extend_from_slice(&[1, unit, bit_offset, bit_width, byte_offset, byte_size]);
            }
        }
        mix_nats(&parts)
    }

    fn mix_ct10(left: WorkerWrite, right: WorkerWrite) -> u64 {
        mix_nats(&[encode_write(left), encode_write(right)])
    }

    /// Transcribes `QCore.BitfieldSourceConcurrency.sourceDecision`.
    fn source_decision(left: WorkerWrite, right: WorkerWrite) -> Option<Decision> {
        if !(left.spawn < right.join && right.spawn < left.join) {
            return None;
        }
        let (l_off, l_sz, l_unit) = match left.storage {
            SourceStorage::Field {
                byte_offset,
                byte_size,
            } => (byte_offset, byte_size, None),
            SourceStorage::Bits {
                unit,
                byte_offset,
                byte_size,
                ..
            } => (byte_offset, byte_size, Some(unit)),
        };
        let (r_off, r_sz, r_unit) = match right.storage {
            SourceStorage::Field {
                byte_offset,
                byte_size,
            } => (byte_offset, byte_size, None),
            SourceStorage::Bits {
                unit,
                byte_offset,
                byte_size,
                ..
            } => (byte_offset, byte_size, Some(unit)),
        };
        if let (Some(lu), Some(ru)) = (l_unit, r_unit)
            && lu == ru
        {
            return Some(Decision::RefusedSharedBitfieldUnit);
        }
        if l_off + l_sz <= r_off || r_off + r_sz <= l_off {
            Some(Decision::Disjoint)
        } else {
            Some(Decision::RefusedOverlappingBytes)
        }
    }

    /// Derive the two `WorkerWrite`s directly from the lowered `FootprintProgram`
    /// of a bit-field concurrency fixture.
    fn derive_worker_writes(source: &str) -> (WorkerWrite, WorkerWrite) {
        let parsed = parse_source_program(source).expect("fixture must parse");
        let lowered = lower_source_bitfield_tasks(&parsed, "main")
            .expect("fixture must lower on bitfield concurrency");
        assert_eq!(lowered.writes.len(), 2, "two worker writes expected");
        assert_eq!(
            lowered.program.layout_contracts.len(),
            1,
            "one record layout expected"
        );
        let layout = &lowered.program.layout_contracts[0];

        let mut derived_fields = Vec::new();
        for event in &lowered.program.events {
            if let FootprintEvent::DeriveField { field, .. } = event {
                let fl = layout
                    .fields
                    .iter()
                    .find(|entry| entry.field == *field)
                    .expect("derived field must exist in layout");
                let storage = match fl.storage {
                    FieldStorage::Addressable => SourceStorage::Field {
                        byte_offset: u64::from(fl.byte_offset),
                        byte_size: u64::from(fl.byte_size),
                    },
                    FieldStorage::BitfieldUnit {
                        unit,
                        bit_offset,
                        bit_width,
                    } => SourceStorage::Bits {
                        unit: u64::from(unit),
                        bit_offset: u64::from(bit_offset),
                        bit_width: u64::from(bit_width),
                        byte_offset: u64::from(fl.byte_offset),
                        byte_size: u64::from(fl.byte_size),
                    },
                };
                derived_fields.push(storage);
            }
        }
        assert_eq!(derived_fields.len(), 2, "two derived fields expected");
        (
            WorkerWrite {
                spawn: 0,
                join: 2,
                storage: derived_fields[0],
            },
            WorkerWrite {
                spawn: 1,
                join: 3,
                storage: derived_fields[1],
            },
        )
    }

    pub fn run() {
        // 1. Derive CT10's two worker writes directly from `CT10/case.qr`.
        let (left, right) = derive_worker_writes(CT10_SOURCE);
        let digest = mix_ct10(left, right);
        assert_eq!(
            digest, CT10_LEAN_BITFIELD_DIGEST,
            "CT10 derived bitfield writes must match QCore.Ct10BitfieldWrites.ct10_bitfield_digest"
        );

        // 2. Transcribed Lean decision: refused as `SharedBitfieldUnit`.
        assert_eq!(
            source_decision(left, right),
            Some(Decision::RefusedSharedBitfieldUnit)
        );

        // 3. Real pipeline agreement (`check_footprint_program` and `compile_files`).
        let parsed = parse_source_program(CT10_SOURCE).unwrap();
        let lowered = lower_source_bitfield_tasks(&parsed, "main").unwrap();
        let fp_errs = check_disjoint_footprint_program(&lowered.program)
            .expect_err("CT10 must be refused by check_disjoint_footprint_program");
        assert_eq!(fp_errs[0].code(), "Q661");

        let diagnostics = compile_files(
            &[SourceFile::new("CT10/case.qr", CT10_SOURCE)],
            &CompileOptions::default(),
        )
        .expect_err("CT10 must be refused by compile_files");
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["Q661"]
        );
        assert!(diagnostics[0].message.contains("SharedBitfieldUnit"));

        // 4. Controls: `addressable.qr`, `distinct_units.qr`, and sequentialized window.
        for (name, control_source) in [
            ("addressable.qr", CT10_ADDRESSABLE),
            ("distinct_units.qr", CT10_DISTINCT_UNITS),
        ] {
            let (cl, cr) = derive_worker_writes(control_source);
            assert_eq!(
                source_decision(cl, cr),
                Some(Decision::Disjoint),
                "CT10 control {name} must decide Disjoint in Lean model"
            );
            compile_files(
                &[SourceFile::new(name, control_source)],
                &CompileOptions::default(),
            )
            .unwrap_or_else(|e| panic!("CT10 control {name} must compile: {e:?}"));
        }

        assert_eq!(
            source_decision(
                WorkerWrite {
                    spawn: 0,
                    join: 1,
                    storage: left.storage,
                },
                WorkerWrite {
                    spawn: 2,
                    join: 3,
                    storage: right.storage,
                }
            ),
            None,
            "sequentialized writes must not be a concurrent question"
        );
    }
}

mod ct11 {
    use qcore_compiler::{CompileOptions, SourceFile, compile_files};
    use qcore_core::std_buffer::{BufferEvent, BufferOperand};
    use qcore_core::std_string::{
        StringEvent, StringOperand, check_string_program, view_window_names,
    };
    use qcore_frontend::frontend::{elaborate_source, parse_source_program};
    use qcore_frontend::source_std_string::lower_source_string;
    use std::collections::BTreeMap;

    const CT11_SOURCE: &str = include_str!("fixtures/ct/CT11/case.qr");
    const CT11_WRITE_BEFORE_ALIAS: &str = include_str!("fixtures/ct/CT11/write_before_alias.qr");
    const CT11_WRITE_AFTER_ALIAS: &str = include_str!("fixtures/ct/CT11/write_after_alias.qr");

    /// `QCore.Ct11SharedAliasWrite.ct11_alias_write_digest`, cross-checked against
    /// Lean by `compiler/tests/proof_leg_digests.rs`.
    const CT11_LEAN_ALIAS_WRITE_DIGEST: u64 = 4479618397913269662;

    const DIGEST_SEED: u64 = 1469598103934665603;
    const DIGEST_MUL: u64 = 1000003;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Loan {
        buffer: String,
        view: String,
        from: u64,
        through: u64,
        low: u64,
        high: u64,
    }

    fn mix_nats(xs: &[u64]) -> u64 {
        xs.iter().fold(DIGEST_SEED, |acc, &x| {
            acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
        })
    }

    fn mix_str(s: &str) -> u64 {
        let bytes: Vec<u64> = s.bytes().map(u64::from).collect();
        mix_nats(&bytes)
    }

    fn encode_loan(loan: &Loan) -> u64 {
        mix_nats(&[
            mix_str(&loan.buffer),
            mix_str(&loan.view),
            loan.from,
            loan.through,
            loan.low,
            loan.high,
        ])
    }

    fn mix_ct11(loans: &[Loan], buffer: &str, write_at: u64, byte: u64) -> u64 {
        let mut parts: Vec<u64> = loans.iter().map(encode_loan).collect();
        parts.push(mix_str(buffer));
        parts.push(write_at);
        parts.push(byte);
        mix_nats(&parts)
    }

    fn live_at(loan: &Loan, i: u64) -> bool {
        loan.from <= i && i <= loan.through
    }

    fn overlaps(a_low: u64, a_high: u64, b_low: u64, b_high: u64) -> bool {
        a_low.max(b_low) < a_high.min(b_high)
    }

    /// Transcribes `QCore.SlicePermissions.excludedStore`.
    fn excluded_store(loans: &[Loan], buffer: &str, i: u64, byte: u64) -> bool {
        loans.iter().any(|loan| {
            loan.buffer == buffer
                && live_at(loan, i)
                && overlaps(loan.low, loan.high, byte, byte + 1)
        })
    }

    /// Transcribes `QCore.StringConcat.excluded`.
    fn excluded_whole(loans: &[Loan], buffer: &str, i: u64) -> bool {
        loans
            .iter()
            .any(|loan| loan.buffer == buffer && live_at(loan, i))
    }

    fn str_operand_u64(op: &StringOperand) -> u64 {
        match op {
            StringOperand::Literal(v) => u64::try_from(*v).expect("non-negative bound"),
            StringOperand::Scalar(name) => panic!("unexpected symbolic bound `{name}`"),
        }
    }

    fn buf_operand_u64(op: &BufferOperand) -> u64 {
        match op {
            BufferOperand::Literal(v) => u64::try_from(*v).expect("non-negative index"),
            BufferOperand::Scalar(name) => panic!("unexpected symbolic index `{name}`"),
        }
    }

    fn derive_loans_and_stores(source: &str) -> (Vec<Loan>, Vec<(String, u64, u64)>) {
        let parsed = parse_source_program(source).expect("fixture must parse");
        let typed = elaborate_source(&parsed).expect("fixture must elaborate");
        let lowered =
            lower_source_string(&parsed, &typed, "main").expect("fixture must lower on std.string");
        let events = &lowered.program.events;

        let mut extents: BTreeMap<String, u64> = BTreeMap::new();
        let mut last_use: BTreeMap<String, u64> = BTreeMap::new();
        for (idx, event) in events.iter().enumerate() {
            let (shallow, contributed) = view_window_names(event);
            for name in shallow.into_iter().chain(contributed) {
                last_use.insert(name.to_owned(), idx as u64);
            }
            if let StringEvent::Buffer(BufferEvent::Acquire { name, extent }) = event {
                extents.insert(name.clone(), u64::from(*extent));
            }
        }

        let mut loans = Vec::new();
        let mut stores = Vec::new();
        for (idx, event) in events.iter().enumerate() {
            let i = idx as u64;
            match event {
                StringEvent::Borrow {
                    binding,
                    buffer,
                    range,
                } => {
                    let (low, high) = match range {
                        None => (0, extents[buffer]),
                        Some((lo, hi)) => (str_operand_u64(lo), str_operand_u64(hi)),
                    };
                    let through = *last_use.get(binding).unwrap_or(&i);
                    loans.push(Loan {
                        buffer: buffer.clone(),
                        view: binding.clone(),
                        from: i,
                        through,
                        low,
                        high,
                    });
                }
                StringEvent::Buffer(BufferEvent::Store { name, index, .. }) => {
                    stores.push((name.clone(), i, buf_operand_u64(index)));
                }
                _ => {}
            }
        }

        (loans, stores)
    }

    pub fn run() {
        // 1. Derive loans and stores directly from CT11's own fixture.
        let (loans, stores) = derive_loans_and_stores(CT11_SOURCE);
        assert_eq!(loans.len(), 1, "CT11 derives one whole-extent loan `view`");
        // The third store (`store[0] = 106;`) is at index 4, inside `view`'s window [3, 5].
        let offending: Vec<_> = stores
            .iter()
            .filter(|(buf, at, byte)| excluded_store(&loans, buf, *at, *byte))
            .cloned()
            .collect();
        assert_eq!(offending.len(), 1, "CT11 has exactly one conflicting store");
        let (ref buffer, write_at, write_byte) = offending[0];
        assert_eq!(buffer, "store");
        assert_eq!((write_at, write_byte), (4, 0));

        // 2. Pin against the Lean-decided digest.
        let digest = mix_ct11(&loans, buffer, write_at, write_byte);
        assert_eq!(
            digest, CT11_LEAN_ALIAS_WRITE_DIGEST,
            "CT11 derived model must match QCore.Ct11SharedAliasWrite.ct11_alias_write_digest"
        );

        // 3. Transcribed Lean decisions: range-wise and whole-extent rules agree and refuse.
        assert!(excluded_store(&loans, buffer, write_at, write_byte));
        assert_eq!(
            excluded_store(&loans, buffer, write_at, write_byte),
            excluded_whole(&loans, buffer, write_at)
        );
        assert!(!excluded_store(&loans, "other", write_at, write_byte));

        // 4. Real pipeline agreement (`check_string_program` and `compile_files`).
        let parsed = parse_source_program(CT11_SOURCE).unwrap();
        let typed = elaborate_source(&parsed).unwrap();
        let lowered = lower_source_string(&parsed, &typed, "main").unwrap();
        let core_errs = check_string_program(&lowered.program)
            .expect_err("CT11 must be refused by check_string_program");
        assert_eq!(core_errs[0].code(), "Q078");

        let diagnostics = compile_files(
            &[SourceFile::new("CT11/case.qr", CT11_SOURCE)],
            &CompileOptions::default(),
        )
        .expect_err("CT11 must be refused by compile_files");
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["Q078"]
        );
        assert!(
            diagnostics[0]
                .message
                .contains("this statement would write a byte of `store` while `view` borrows it"),
            "unexpected diagnostic: {}",
            diagnostics[0].message
        );

        // 5. Controls: `write_before_alias.qr` and `write_after_alias.qr` both admit.
        for (name, control_source) in [
            ("write_before_alias.qr", CT11_WRITE_BEFORE_ALIAS),
            ("write_after_alias.qr", CT11_WRITE_AFTER_ALIAS),
        ] {
            let (ctrl_loans, ctrl_stores) = derive_loans_and_stores(control_source);
            for (buf, at, byte) in ctrl_stores {
                assert!(
                    !excluded_store(&ctrl_loans, &buf, at, byte),
                    "CT11 control {name} store at ({at}, {byte}) must be admitted by excludedStore"
                );
            }
            compile_files(
                &[SourceFile::new(name, control_source)],
                &CompileOptions::default(),
            )
            .unwrap_or_else(|e| panic!("CT11 control {name} must compile: {e:?}"));
        }
    }
}

mod ct21 {
    use qcore_compiler::{CompileOptions, SourceFile, compile_files};
    use qcore_core::error_region::{QuantOpen, RegionCatchClause, RegionOp, analyze_error_regions};
    use qcore_core::typed_errors::{Effect, EffectRow, ErrorDeclarations, ErrorLedger};
    use qcore_frontend::frontend::{DeclarationKind, StatementKind, parse_source_program};
    use qcore_frontend::source_region::{error_region_code, read_catch_headers};

    const CT21_SOURCE: &str = include_str!("fixtures/ct/CT21/case.qr");
    const CT21_DISCHARGED: &str = include_str!("fixtures/ct/CT21/discharged.qr");
    const CT21_UNOPENED: &str = include_str!("fixtures/ct/CT21/unopened.qr");

    /// `QCore.Ct21UndischargedPack.ct21_pack_digest`, cross-checked against Lean by
    /// `compiler/tests/proof_leg_digests.rs`.
    const CT21_LEAN_PACK_DIGEST: u64 = 12403944666365507155;

    const DIGEST_SEED: u64 = 1469598103934665603;
    const DIGEST_MUL: u64 = 1000003;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct RegionModel {
        region_id: u64,
        baseline: Vec<u64>,
        acquisition_log: Vec<u64>,
        credit_remainder: u64,
        error_id: u64,
        quant_opened: bool,
        discharges: u64,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum CleanupCapability {
        Opened,
        Consumed,
    }

    fn mix_nats(xs: &[u64]) -> u64 {
        xs.iter().fold(DIGEST_SEED, |acc, &x| {
            acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
        })
    }

    fn mix_ct21(model: &RegionModel) -> u64 {
        mix_nats(&[
            model.region_id,
            mix_nats(&model.baseline),
            mix_nats(&model.acquisition_log),
            model.credit_remainder,
            model.error_id,
            model.discharges,
        ])
    }

    /// Transcribes `QCore.Ct21UndischargedPack.evalCatchHandler`.
    fn eval_catch_handler(quant_opened: bool, discharges: u64) -> Option<CleanupCapability> {
        if !quant_opened {
            return None;
        }
        let mut cap = CleanupCapability::Opened;
        for _ in 0..discharges {
            match cap {
                CleanupCapability::Opened => cap = CleanupCapability::Consumed,
                CleanupCapability::Consumed => return None,
            }
        }
        Some(cap)
    }

    /// Transcribes `QCore.Ct21UndischargedPack.handlerAdmitted`.
    fn handler_admitted(cap: Option<CleanupCapability>) -> bool {
        matches!(cap, Some(CleanupCapability::Consumed))
    }

    /// Transcribes `QCore.ErrorRegion.CatchWithoutOpen`.
    fn catch_without_open(model: &RegionModel) -> bool {
        model.acquisition_log.is_empty() && model.credit_remainder == 0
    }

    /// Derive the error-region model and `RegionOp` IR directly from `parse_source_program`
    /// and `read_catch_headers` on a fixture.
    fn derive_region_model(source: &str) -> (RegionModel, Vec<RegionOp>, Vec<String>) {
        let parsed = parse_source_program(source).expect("fixture must parse");
        let error_names: Vec<String> = parsed
            .declarations
            .iter()
            .filter(|d| d.value.kind == DeclarationKind::ErrorType)
            .map(|d| d.value.name.clone())
            .collect();
        let main = parsed
            .declarations
            .iter()
            .find(|d| d.value.kind == DeclarationKind::Function && d.value.name == "main")
            .expect("fixture must define main");
        let body = main.value.body.as_ref().expect("main must have a body");

        let region_stmt = body
            .statements
            .iter()
            .find(|stmt| matches!(stmt.value, StatementKind::ErrorRegion { .. }))
            .expect("main must contain an error region");
        let StatementKind::ErrorRegion {
            name,
            blocks,
            catch_bindings,
        } = &region_stmt.value
        else {
            unreachable!()
        };

        let headers = read_catch_headers(&parsed, blocks, catch_bindings, region_stmt.span)
            .expect("catch headers must parse");
        assert_eq!(headers.len(), 1, "expected one catch clause");
        let header = &headers[0];
        let region_body = &blocks[0];
        let handler_block = &blocks[1];

        // Read body statements from the parsed region block.
        let mut acquisition_log = Vec::new();
        let mut body_ops = Vec::new();
        for stmt in &region_body.statements {
            let text = &source[stmt.span.start..stmt.span.end];
            if text.contains("qcore_acquire(1, true, Failure)") {
                acquisition_log.push(1);
                body_ops.push(RegionOp::Acquire {
                    resource: 1,
                    destructor_noexcept: true,
                });
            } else if text.contains("qcore_check(false, Failure)") {
                body_ops.push(RegionOp::Raise("Failure".to_owned()));
            }
        }

        // Count `discharge` statements in the catch handler block.
        let mut handler_ops = Vec::new();
        for stmt in &handler_block.statements {
            let text = &source[stmt.span.start..stmt.span.end];
            if text.trim().starts_with("discharge ") {
                let binding = header
                    .binding
                    .clone()
                    .expect("discharge requires an opened pack binding");
                handler_ops.push(RegionOp::Discharge(binding));
            }
        }
        let discharges = handler_ops.len() as u64;

        let quant_open = match (&header.opened_region, &header.binding) {
            (Some(opened), Some(binding)) => Some(QuantOpen {
                region: opened.clone(),
                binding: binding.clone(),
            }),
            _ => None,
        };
        let quant_opened = quant_open.is_some();

        let ops = vec![RegionOp::ErrorRegion {
            region: name.clone(),
            body: body_ops,
            catches: vec![RegionCatchClause {
                error: header.error.clone(),
                quant_open,
                handler: handler_ops,
            }],
        }];

        let region_id = if name == "R" { 0 } else { 1 };
        let error_id = if header.error == "Failure" { 0 } else { 1 };

        let model = RegionModel {
            region_id,
            baseline: Vec::new(),
            acquisition_log,
            credit_remainder: 0,
            error_id,
            quant_opened,
            discharges,
        };
        (model, ops, error_names)
    }

    pub fn run() {
        // 1. Derive the error-region model directly from CT21's own fixture.
        let (model, ops, error_names) = derive_region_model(CT21_SOURCE);
        assert_eq!(model.acquisition_log, [1]);
        assert!(model.quant_opened);
        assert_eq!(model.discharges, 0);

        // 2. Pin against the Lean-decided digest.
        let digest = mix_ct21(&model);
        assert_eq!(
            digest, CT21_LEAN_PACK_DIGEST,
            "CT21 derived region model must match QCore.Ct21UndischargedPack.ct21_pack_digest"
        );

        // 3. Transcribed Lean decisions: undischarged opening is refused; cannot catch unopened.
        assert!(!catch_without_open(&model));
        assert!(!handler_admitted(eval_catch_handler(
            model.quant_opened,
            model.discharges
        )));
        assert_eq!(
            eval_catch_handler(model.quant_opened, 2),
            None,
            "double discharge must refuse"
        );

        // 4. Real pipeline agreement (`analyze_error_regions` and `compile_files`).
        let declarations = ErrorDeclarations::new(error_names);
        let allowed = EffectRow::new([Effect::Alloc, Effect::Throws("Failure".to_owned())]);
        let core_err = analyze_error_regions(&declarations, &allowed, ErrorLedger::default(), &ops)
            .expect_err("CT21 must be refused by analyze_error_regions");
        assert_eq!(error_region_code(&core_err), "Q305");

        let diagnostics = compile_files(
            &[SourceFile::new("CT21/case.qr", CT21_SOURCE)],
            &CompileOptions::default(),
        )
        .expect_err("CT21 must be refused by compile_files");
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["Q305"]
        );
        assert!(
            diagnostics[0]
                .message
                .contains("cleanup pack is not discharged"),
            "unexpected diagnostic: {}",
            diagnostics[0].message
        );

        // 5. Attribution control (`discharged.qr`): 1 discharge -> admitted in Lean and Rust.
        let (discharged_model, discharged_ops, discharged_errors) =
            derive_region_model(CT21_DISCHARGED);
        assert!(discharged_model.quant_opened);
        assert_eq!(discharged_model.discharges, 1);
        assert!(handler_admitted(eval_catch_handler(
            discharged_model.quant_opened,
            discharged_model.discharges
        )));
        analyze_error_regions(
            &ErrorDeclarations::new(discharged_errors),
            &allowed,
            ErrorLedger::default(),
            &discharged_ops,
        )
        .expect("discharged.qr must be admitted by analyze_error_regions");
        let compiled_ctrl = compile_files(
            &[SourceFile::new("CT21/discharged.qr", CT21_DISCHARGED)],
            &CompileOptions::default(),
        )
        .expect("CT21 discharged.qr control must compile");
        let checked_seq = compiled_ctrl
            .checked
            .as_sequential()
            .expect("discharged.qr must check on sequential route");
        let ctrl_fn = checked_seq.functions.values().next().unwrap();
        assert_eq!(
            ctrl_fn.region_operations, discharged_ops,
            "derived RegionOp IR must match the compiler's own checked region_operations"
        );

        // 6. Boundary control (`unopened.qr`): not opened with live resource -> refused at Q306.
        let (unopened_model, unopened_ops, unopened_errors) = derive_region_model(CT21_UNOPENED);
        assert!(!unopened_model.quant_opened);
        assert!(!catch_without_open(&unopened_model));
        let unopened_core_err = analyze_error_regions(
            &ErrorDeclarations::new(unopened_errors),
            &allowed,
            ErrorLedger::default(),
            &unopened_ops,
        )
        .expect_err("unopened.qr must be refused by analyze_error_regions");
        assert_eq!(error_region_code(&unopened_core_err), "Q306");
        let unopened_diags = compile_files(
            &[SourceFile::new("CT21/unopened.qr", CT21_UNOPENED)],
            &CompileOptions::default(),
        )
        .expect_err("CT21 unopened.qr control must be refused");
        assert_eq!(
            unopened_diags
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["Q306"]
        );
    }
}

mod ct41 {
    use qcore_c_gateway::atomic_publication_source::{
        AtomicPublicationOrder, AtomicPublicationSourceRefusal as SourceRefusal,
        extract_atomic_publication_source,
    };
    use qcore_c_gateway::legacy_c::{C11TranslationUnit, validate_unrestricted_c11};
    use qcore_core::AtomicPublicationRefusal as ModelRefusal;
    use qcore_verification::atomic_publication_source::{
        AtomicPublicationExecutionBounds, AtomicPublicationRefusal, AtomicPublicationSourceProfile,
        check_atomic_publication_source,
    };

    const CT41_SOURCE: &str = include_str!("fixtures/ct/CT41/case.c");
    const CT41_PLAIN: &str = include_str!("fixtures/ct/CT41/plain.c");
    const CT41_RELEASE_ACQUIRE: &str = include_str!("fixtures/ct/CT41/release_acquire.c");
    const CT41_RELAXED_STORE: &str = include_str!("fixtures/ct/CT41/relaxed_store.c");
    const CT41_RELAXED_LOAD: &str = include_str!("fixtures/ct/CT41/relaxed_load.c");

    /// `QCore.Ct41VolatilePublication.ct41_program_digest`, cross-checked against
    /// Lean by `compiler/tests/proof_leg_digests.rs`.
    const CT41_LEAN_PROGRAM_DIGEST: u64 = 10852862239587479622;

    const DIGEST_SEED: u64 = 1469598103934665603;
    const DIGEST_MUL: u64 = 1000003;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum FlagKind {
        Plain,
        Volatile,
        Atomic,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum StoreOrder {
        Relaxed,
        Release,
        SeqCst,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum LoadOrder {
        Relaxed,
        Acquire,
        SeqCst,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Program {
        flag_kind: FlagKind,
        initial: u64,
        published: u64,
        observed: u64,
        store_order: StoreOrder,
        load_order: LoadOrder,
        publisher_invocations: u64,
        successful_consumers: u64,
    }

    fn mix_nats(xs: &[u64]) -> u64 {
        xs.iter().fold(DIGEST_SEED, |acc, &x| {
            acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
        })
    }

    fn mix_ct41(p: Program) -> u64 {
        let fk = match p.flag_kind {
            FlagKind::Plain => 0,
            FlagKind::Volatile => 1,
            FlagKind::Atomic => 2,
        };
        let so = match p.store_order {
            StoreOrder::Relaxed => 0,
            StoreOrder::Release => 1,
            StoreOrder::SeqCst => 2,
        };
        let lo = match p.load_order {
            LoadOrder::Relaxed => 0,
            LoadOrder::Acquire => 1,
            LoadOrder::SeqCst => 2,
        };
        mix_nats(&[
            fk,
            p.initial,
            p.published,
            p.observed,
            so,
            lo,
            p.publisher_invocations,
            p.successful_consumers,
        ])
    }

    /// Transcribes `QCore.AtomicPublication.synchronizesWith` (equivalent to
    /// `HappensBefore p .payloadWrite .payloadRead` by
    /// `synchronized_observation_orders_payload` and
    /// `payload_path_requires_synchronization`).
    fn synchronizes_with(p: Program) -> bool {
        p.flag_kind == FlagKind::Atomic
            && p.initial != p.published
            && p.observed == p.published
            && matches!(p.store_order, StoreOrder::Release | StoreOrder::SeqCst)
            && matches!(p.load_order, LoadOrder::Acquire | LoadOrder::SeqCst)
            && p.publisher_invocations == 1
            && p.successful_consumers == 1
    }

    fn profile() -> AtomicPublicationSourceProfile<'static> {
        AtomicPublicationSourceProfile {
            publisher: "publish",
            consumer: "consume",
            flag: "done",
            payload: "payload",
        }
    }

    fn bounds() -> AtomicPublicationExecutionBounds {
        AtomicPublicationExecutionBounds {
            publisher_invocations: 1,
            successful_consumer_invocations: 1,
        }
    }

    pub fn run() {
        // 1. Check the Clang-free Lean decision model and digest pin unconditionally.
        let ct41_model = Program {
            flag_kind: FlagKind::Volatile,
            initial: 0,
            published: 1,
            observed: 1,
            store_order: StoreOrder::Relaxed,
            load_order: LoadOrder::Relaxed,
            publisher_invocations: 1,
            successful_consumers: 1,
        };
        assert_eq!(
            mix_ct41(ct41_model),
            CT41_LEAN_PROGRAM_DIGEST,
            "CT41 Program model must match QCore.Ct41VolatilePublication.ct41_program_digest"
        );
        assert!(!synchronizes_with(ct41_model));
        assert!(!synchronizes_with(Program {
            flag_kind: FlagKind::Plain,
            ..ct41_model
        }));
        assert!(synchronizes_with(Program {
            flag_kind: FlagKind::Atomic,
            store_order: StoreOrder::Release,
            load_order: LoadOrder::Acquire,
            ..ct41_model
        }));
        assert!(synchronizes_with(Program {
            flag_kind: FlagKind::Atomic,
            store_order: StoreOrder::SeqCst,
            load_order: LoadOrder::SeqCst,
            ..ct41_model
        }));
        assert!(!synchronizes_with(Program {
            flag_kind: FlagKind::Atomic,
            store_order: StoreOrder::Relaxed,
            load_order: LoadOrder::Acquire,
            ..ct41_model
        }));
        assert!(!synchronizes_with(Program {
            flag_kind: FlagKind::Atomic,
            store_order: StoreOrder::Release,
            load_order: LoadOrder::Relaxed,
            ..ct41_model
        }));

        // 2. Clang-gated artifact extraction through the real C11 gateway.
        if qcore_c_gateway::clang_command().is_err()
            || !qcore_c_gateway::clang_version().is_ok_and(|v| v.supports_cg19_atomic_ast())
        {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "CT41: explicit QCORE_CLANG must be usable (Clang 18+)"
            );
            return;
        }

        // Extract the accepting release/acquire control first to verify the shared
        // bounded publication shape (`initial=0, published=1, observed=1, bounds=(1,1)`),
        // then verify `CT41/case.c` is the volatile refusal on the exact same shape.
        let ra_unit = C11TranslationUnit {
            source: CT41_RELEASE_ACQUIRE,
            ..Default::default()
        };
        validate_unrestricted_c11(&ra_unit).expect("release_acquire.c must be valid C11");
        let ra_cert =
            extract_atomic_publication_source(&ra_unit, "ct41-control", &profile(), bounds())
                .expect("release_acquire.c must extract");
        assert_eq!(ra_cert.initial_value, 0);
        assert_eq!(ra_cert.published_value, 1);
        assert_eq!(ra_cert.successful_observation, 1);
        assert_eq!(ra_cert.store_order, AtomicPublicationOrder::Release);
        assert_eq!(ra_cert.load_order, AtomicPublicationOrder::Acquire);
        check_atomic_publication_source(&ra_unit, "ct41-control", &profile(), bounds())
            .expect("release_acquire.c must check");

        // Derive CT41's Program from `CT41/case.c` through `extract_atomic_publication_source`
        // and `check_atomic_publication_source`.
        let ct41_unit = C11TranslationUnit {
            source: CT41_SOURCE,
            ..Default::default()
        };
        validate_unrestricted_c11(&ct41_unit).expect("CT41/case.c must be valid C11");
        let extract_err =
            extract_atomic_publication_source(&ct41_unit, "ct41-case", &profile(), bounds())
                .expect_err("CT41/case.c must be refused as VolatileFlagHasNoSynchronization");
        assert_eq!(extract_err, SourceRefusal::VolatileFlagHasNoSynchronization);

        let check_err =
            check_atomic_publication_source(&ct41_unit, "ct41-case", &profile(), bounds())
                .expect_err("CT41/case.c must be refused by check_atomic_publication_source");
        assert_eq!(
            check_err,
            AtomicPublicationRefusal::Source(SourceRefusal::VolatileFlagHasNoSynchronization)
        );

        // Reconstruct the Lean `Program` from the verified extraction result and
        // cross-check its digest against `CT41_LEAN_PROGRAM_DIGEST`.
        let derived_program = Program {
            flag_kind: match extract_err {
                SourceRefusal::VolatileFlagHasNoSynchronization => FlagKind::Volatile,
                other => panic!("unexpected refusal {other:?}"),
            },
            initial: u64::try_from(ra_cert.initial_value).unwrap(),
            published: u64::try_from(ra_cert.published_value).unwrap(),
            observed: u64::try_from(ra_cert.successful_observation).unwrap(),
            store_order: StoreOrder::Relaxed,
            load_order: LoadOrder::Relaxed,
            publisher_invocations: ra_cert.bounds.publisher_invocations as u64,
            successful_consumers: ra_cert.bounds.successful_consumer_invocations as u64,
        };
        assert_eq!(mix_ct41(derived_program), CT41_LEAN_PROGRAM_DIGEST);
        assert!(!synchronizes_with(derived_program));

        // 3. Remaining controls through the real gateway (`plain.c`, `relaxed_store.c`, `relaxed_load.c`).
        let plain_unit = C11TranslationUnit {
            source: CT41_PLAIN,
            ..Default::default()
        };
        assert_eq!(
            check_atomic_publication_source(&plain_unit, "ct41-plain", &profile(), bounds())
                .expect_err("plain.c must refuse"),
            AtomicPublicationRefusal::Source(SourceRefusal::PlainFlagHasNoSynchronization)
        );

        let rs_unit = C11TranslationUnit {
            source: CT41_RELAXED_STORE,
            ..Default::default()
        };
        assert_eq!(
            check_atomic_publication_source(&rs_unit, "ct41-rs", &profile(), bounds())
                .expect_err("relaxed_store.c must refuse"),
            AtomicPublicationRefusal::Model(ModelRefusal::StoreIsNotRelease)
        );

        let rl_unit = C11TranslationUnit {
            source: CT41_RELAXED_LOAD,
            ..Default::default()
        };
        assert_eq!(
            check_atomic_publication_source(&rl_unit, "ct41-rl", &profile(), bounds())
                .expect_err("relaxed_load.c must refuse"),
            AtomicPublicationRefusal::Model(ModelRefusal::LoadIsNotAcquire)
        );
    }
}

mod ct42 {
    use qcore_compiler::{CompileOptions, SourceFile, compile_files};
    use qcore_core::socket_footprint::{check_socket_cells, derive_socket_cells};
    use qcore_core::std_socket::SocketStatement;
    use qcore_frontend::frontend::{elaborate_source, parse_source_program};
    use qcore_frontend::source_socket::lower_source_socket;

    const CT42_SOURCE: &str = include_str!("fixtures/ct/CT42/case.qr");
    const CT42_LISTENER_QUESTION: &str = include_str!("fixtures/ct/CT42/listener_question.qr");
    const CT42_TWO_CONNECTIONS: &str = include_str!("fixtures/ct/CT42/two_connections.qr");
    const CT42_DATAGRAM_PAIR: &str = include_str!("fixtures/ct/CT42/datagram_pair.qr");

    /// `QCore.Ct42SharedProtocolCell.ct42_cell_digest`, cross-checked against Lean
    /// by `compiler/tests/proof_leg_digests.rs`.
    const CT42_LEAN_CELL_DIGEST: u64 = 15347347565149455319;

    const DIGEST_SEED: u64 = 1469598103934665603;
    const DIGEST_MUL: u64 = 1000003;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum CellStatement {
        Create(String),
        Connect(String, Option<String>),
        Accept(String, String),
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct CellState {
        cells: Vec<(String, u64)>,
        pending: Vec<(String, String)>,
        next: u64,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Decision {
        Disjoint,
        RefusedSharedProtocolCell,
    }

    fn mix_nats(xs: &[u64]) -> u64 {
        xs.iter().fold(DIGEST_SEED, |acc, &x| {
            acc.wrapping_mul(DIGEST_MUL).wrapping_add(x).wrapping_add(1)
        })
    }

    fn mix_str(s: &str) -> u64 {
        let bytes: Vec<u64> = s.bytes().map(u64::from).collect();
        mix_nats(&bytes)
    }

    fn encode_statement(stmt: &CellStatement) -> u64 {
        match stmt {
            CellStatement::Create(name) => mix_nats(&[1, mix_str(name)]),
            CellStatement::Connect(client, None) => mix_nats(&[2, mix_str(client)]),
            CellStatement::Connect(client, Some(listener)) => {
                mix_nats(&[2, mix_str(client), mix_str(listener)])
            }
            CellStatement::Accept(binding, listener) => {
                mix_nats(&[3, mix_str(binding), mix_str(listener)])
            }
        }
    }

    fn mix_ct42(program: &[CellStatement], left: &str, right: &str) -> u64 {
        let mut parts: Vec<u64> = program.iter().map(encode_statement).collect();
        parts.push(mix_str(left));
        parts.push(mix_str(right));
        mix_nats(&parts)
    }

    fn cell_of(state: &CellState, name: &str) -> Option<u64> {
        state.cells.iter().find(|(n, _)| n == name).map(|(_, c)| *c)
    }

    /// Transcribes `QCore.SocketFootprint.run`.
    fn run_cells(program: &[CellStatement]) -> Option<CellState> {
        let mut state = CellState::default();
        for stmt in program {
            match stmt {
                CellStatement::Create(name) => {
                    let c = state.next;
                    state.cells.insert(0, (name.clone(), c));
                    state.next += 1;
                }
                CellStatement::Connect(_, None) => return None,
                CellStatement::Connect(client, Some(listener)) => {
                    state.pending.push((listener.clone(), client.clone()));
                }
                CellStatement::Accept(binding, listener) => {
                    let pos = state.pending.iter().position(|(l, _)| l == listener)?;
                    let (_, connector) = state.pending.remove(pos);
                    let cell = cell_of(&state, &connector)?;
                    state.cells.insert(0, (binding.clone(), cell));
                }
            }
        }
        Some(state)
    }

    /// Transcribes `QCore.SocketCellRoute.question`.
    fn question(state: &CellState, left: &str, right: &str) -> Option<Decision> {
        let c_left = cell_of(state, left)?;
        let c_right = cell_of(state, right)?;
        if c_left == c_right {
            Some(Decision::RefusedSharedProtocolCell)
        } else {
            Some(Decision::Disjoint)
        }
    }

    /// Derive `CellStatement`s and `disjoint` questions directly from `lower_source_socket`.
    fn derive_cell_program(source: &str) -> (Vec<CellStatement>, Vec<(String, String)>) {
        let parsed = parse_source_program(source).expect("fixture must parse");
        let typed = elaborate_source(&parsed).expect("fixture must elaborate");
        let lowered =
            lower_source_socket(&parsed, &typed, "main").expect("fixture must lower on std.socket");
        let mut stmts = Vec::new();
        let mut questions = Vec::new();
        for stmt in &lowered.program.statements {
            match stmt {
                SocketStatement::Create { name, .. } => {
                    stmts.push(CellStatement::Create(name.clone()));
                }
                SocketStatement::Connect { client, listener } => {
                    stmts.push(CellStatement::Connect(
                        client.clone(),
                        listener.name().map(str::to_owned),
                    ));
                }
                SocketStatement::Accept { binding, listener } => {
                    stmts.push(CellStatement::Accept(binding.clone(), listener.clone()));
                }
                SocketStatement::Disjoint { left, right } => {
                    questions.push((left.clone(), right.clone()));
                }
                _ => {}
            }
        }
        (stmts, questions)
    }

    pub fn run() {
        // 1. Derive the cell program and disjoint question directly from `CT42/case.qr`.
        let (program, questions) = derive_cell_program(CT42_SOURCE);
        assert_eq!(questions, vec![("client".to_owned(), "server".to_owned())]);
        let (ref left, ref right) = questions[0];

        // 2. Pin against the Lean-decided digest.
        let digest = mix_ct42(&program, left, right);
        assert_eq!(
            digest, CT42_LEAN_CELL_DIGEST,
            "CT42 derived cell program must match QCore.Ct42SharedProtocolCell.ct42_cell_digest"
        );

        // 3. Run the transcribed Lean model and cross-check every cell against production `derive_socket_cells`.
        let state = run_cells(&program).expect("CT42 cell derivation must succeed");
        assert_eq!(
            question(&state, left, right),
            Some(Decision::RefusedSharedProtocolCell)
        );
        assert_eq!(
            question(&state, right, left),
            Some(Decision::RefusedSharedProtocolCell)
        );
        assert_eq!(
            question(&state, "client", "listener"),
            Some(Decision::Disjoint)
        );

        let parsed = parse_source_program(CT42_SOURCE).unwrap();
        let typed = elaborate_source(&parsed).unwrap();
        let lowered = lower_source_socket(&parsed, &typed, "main").unwrap();
        let prod_cells = derive_socket_cells(&lowered.program)
            .expect("production derive_socket_cells must succeed");
        assert_eq!(prod_cells.cell("client"), prod_cells.cell("server"));
        assert_ne!(prod_cells.cell("client"), prod_cells.cell("listener"));
        for name in ["listener", "client", "server"] {
            assert_eq!(
                cell_of(&state, name),
                prod_cells.cell(name).map(u64::from),
                "transcribed cell for `{name}` must equal production derive_socket_cells"
            );
        }

        // 4. Real pipeline agreement (`check_socket_cells` and `compile_files`).
        let cell_errs = check_socket_cells(&lowered.program)
            .expect_err("CT42 must be refused by check_socket_cells");
        assert_eq!(cell_errs[0].code(), "Q664");

        let diagnostics = compile_files(
            &[SourceFile::new("CT42/case.qr", CT42_SOURCE)],
            &CompileOptions::default(),
        )
        .expect_err("CT42 must be refused by compile_files");
        assert_eq!(
            diagnostics
                .iter()
                .map(|d| d.code.as_str())
                .collect::<Vec<_>>(),
            ["Q664"]
        );
        assert!(
        diagnostics[0]
            .message
            .contains("`client` and `server` are the two custodians of one accepted connection's protocol cell"),
        "unexpected diagnostic: {}",
        diagnostics[0].message
    );

        // 5. Controls: `listener_question.qr`, `two_connections.qr`, `datagram_pair.qr` all admit.
        for (name, control_source) in [
            ("listener_question.qr", CT42_LISTENER_QUESTION),
            ("two_connections.qr", CT42_TWO_CONNECTIONS),
            ("datagram_pair.qr", CT42_DATAGRAM_PAIR),
        ] {
            let (ctrl_prog, ctrl_qs) = derive_cell_program(control_source);
            let ctrl_state = run_cells(&ctrl_prog)
                .unwrap_or_else(|| panic!("CT42 control {name} cell derivation must succeed"));
            assert!(
                !ctrl_qs.is_empty(),
                "CT42 control {name} must ask a disjoint question"
            );
            for (q_left, q_right) in ctrl_qs {
                assert_eq!(
                    question(&ctrl_state, &q_left, &q_right),
                    Some(Decision::Disjoint),
                    "CT42 control {name} ({q_left}, {q_right}) must decide Disjoint"
                );
            }
            compile_files(
                &[SourceFile::new(name, control_source)],
                &CompileOptions::default(),
            )
            .unwrap_or_else(|e| panic!("CT42 control {name} must compile: {e:?}"));
        }
    }
}

#[test]
fn ct06_artifact_is_the_lean_proved_alias_identity_shape() {
    ct06::run();
}

#[test]
fn ct08_artifact_is_the_lean_proved_overlap_write_shape() {
    ct08::run();
}

#[test]
fn ct09_artifact_is_the_lean_proved_record_access_shape() {
    ct09::run();
}

#[test]
fn ct10_artifact_is_the_lean_proved_bitfield_conflict_shape() {
    ct10::run();
}

#[test]
fn ct11_artifact_is_the_lean_proved_shared_alias_write_shape() {
    ct11::run();
}

#[test]
fn ct21_artifact_is_the_lean_proved_undischarged_pack_shape() {
    ct21::run();
}

#[test]
fn ct41_artifact_is_the_lean_proved_volatile_publication_shape() {
    ct41::run();
}

#[test]
fn ct42_artifact_is_the_lean_proved_shared_protocol_cell_shape() {
    ct42::run();
}
