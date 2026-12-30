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

//! Card **FQ-55** (TOKEN-ROUTE-ELSE-IF-RECURSION-STACK, gateway rule 13za) and
//! card **`TOKEN-ROUTE-STATEMENT-NESTING-STACK`**:
//! the token route reads both `if` / `else if` chains and arbitrarily nested
//! statements (blocks, nested `if`, `while`, `for`, `do ... while`, `switch`)
//! using an explicit heap stack in the parser (`Parser::run_parse_stack`), an
//! explicit heap stack in the CFG builder (`CfgBuilder::compile_sequence`),
//! and an iterative `Drop` implementation on `Statement`.
//!
//! Call-stack depth is O(1) in statement nesting depth, so 1,000+ nested
//! `if` / `{}` / loop / `switch` blocks never overflow a 2 MiB worker thread
//! stack in either debug or release builds, while preserving exact CFG node
//! order, indices, and verdicts. The `if` / `else if` chain arm bound
//! ([`crate::legacy_c::IF_CHAIN_ARM_BOUND`], rule 13za) is unchanged.

/// The recursive reading of an `if` chain, kept as the differential test's
/// reference: while set on this thread, the parser and the CFG builder read
/// an `else if` chain by one recursion per arm, as they did before card FQ-55.
#[cfg(test)]
pub(crate) mod if_chain_reference {
    use std::cell::Cell;

    thread_local! {
        static RECURSIVE: Cell<bool> = const { Cell::new(false) };
    }

    pub(crate) fn recursive() -> bool {
        RECURSIVE.with(Cell::get)
    }

    /// `work` read with the recursive reference.
    pub(crate) fn with_recursion<T>(work: impl FnOnce() -> T) -> T {
        let previous = RECURSIVE.with(|flag| flag.replace(true));
        let result = work();
        RECURSIVE.with(|flag| flag.set(previous));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::if_chain_reference::with_recursion;
    use crate::deep_ast_transports::stack::high_water;
    use crate::legacy_c::tokenize;
    use crate::legacy_c::{
        C11TranslationUnit, IF_CHAIN_ARM_BOUND, IF_CHAIN_REFUSAL, LegacyCError,
        UnrestrictedLegacyResult, analyze_legacy_c, analyze_unrestricted_c11, build_function_cfg,
    };
    use qcore_schemas::contract::ResourceContracts;
    use std::collections::BTreeMap;

    const Q_BASE: &str = include_str!("../tests/fixtures/contracts/q_base.qv");
    const Q_NULLABLE: &str = include_str!("../tests/fixtures/contracts/q_nullable.qv");
    const LEAN: &str = include_str!("../../../proof/QCore/TokenRouteIfChain.lean");

    /// A 2 MiB thread: an analysis worker's stack and a test thread's default.
    const WORKER_STACK: usize = 2 << 20;

    fn contracts() -> ResourceContracts {
        qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([
            ("q_base.qcore".to_owned(), Q_BASE.to_owned()),
            ("q_nullable.qcore".to_owned(), Q_NULLABLE.to_owned()),
        ]))
        .expect("the fixture contracts load")
    }

    fn clang_available() -> bool {
        match crate::clang::command() {
            Ok(_) => true,
            Err(reason) => {
                assert!(
                    std::env::var_os("QCORE_CLANG").is_none(),
                    "explicit QCORE_CLANG configuration is invalid: {reason}"
                );
                eprintln!("skipping Clang-dependent FQ-55 test: {reason}");
                false
            }
        }
    }

    fn on_stack<T: Send + 'static>(size: usize, work: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .stack_size(size)
            .spawn(work)
            .expect("a thread")
            .join()
            .expect("the thread")
    }

    /// The fixtures' prelude: the q_* custody API and a scalar helper.
    const PRELUDE: &str = "typedef __SIZE_TYPE__ size_t;\n\
        void *q_alloc(void);\nvoid q_free(void *p);\nvoid q_transfer(void *p);\n\
        void *q_maybe_alloc(void);\nvoid q_nullable_free(void *p);\n\
        int probe(int v);\n";

    /// A definition whose `else if` chain has `arms` arms, each returning.
    fn chain(arms: usize) -> String {
        let mut body = String::from("int chain(int x) {\n    if (x == 0) return 0;\n");
        for arm in 1..arms {
            body.push_str(&format!("    else if (x == {arm}) return {arm};\n"));
        }
        body.push_str("    return -1;\n}\n");
        body
    }

    /// A small deterministic generator (an LCG), so the generated chains are
    /// the same on every run and every host.
    struct Draw(u64);

    impl Draw {
        fn next(&mut self, bound: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 33) % bound as u64) as usize
        }
    }

    const CONDITIONS: &[&str] = &[
        "x == {k}",
        "p == 0",
        "p != 0",
        "!p",
        "q",
        "probe(x) == {k}",
        "x > {k} && p",
        "x < {k} || !q",
        "probe(x)",
    ];

    const STATEMENTS: &[&str] = &[
        "return {k};",
        "q_free(p); p = 0;",
        "q_transfer(p); return {k};",
        "x = x + {k};",
        "if (p) q_free(p); else return {k};",
        "if (x) { if (p) q_free(p); } else x = {k};",
        "{ q_free(p); return 0; }",
        "{ }",
        ";",
        "goto out;",
        "q = q_maybe_alloc(); if (q) q_nullable_free(q);",
        "while (x > {k}) { x = x - 1; if (x == 3) break; }",
        "probe(x);",
    ];

    /// A generated function holding one chain of `arms` arms: varied
    /// conditions (null tests, calls, connectives), then-bodies (custody
    /// calls, nested `if` with dangling `else`, blocks, loops, `goto`), braced
    /// or not, with or without a final `else`.
    fn generated(seed: u64, arms: usize) -> String {
        let mut draw = Draw(seed);
        let mut body = format!(
            "{PRELUDE}int subject(int x) {{\n    void *p = q_alloc();\n    void *q = 0;\n    "
        );
        for arm in 0..arms {
            let condition =
                CONDITIONS[draw.next(CONDITIONS.len())].replace("{k}", &arm.to_string());
            let statement =
                STATEMENTS[draw.next(STATEMENTS.len())].replace("{k}", &arm.to_string());
            let lead = if arm == 0 { "if" } else { " else if" };
            if draw.next(2) == 0 {
                body.push_str(&format!("{lead} ({condition}) {{ {statement} }}\n   "));
            } else {
                body.push_str(&format!("{lead} ({condition}) {statement}\n   "));
            }
        }
        match draw.next(3) {
            0 => body.push_str(" else { q_free(p); return -1; }\n"),
            1 => body.push_str(" else x = 1;\n"),
            _ => body.push('\n'),
        }
        body.push_str("    q_free(p);\nout:\n    return x;\n}\n");
        body
    }

    /// The token route's reading of `source`, as the CFG and as the analysed
    /// row, both printed in full.
    fn token_reading(source: &str, function: &str, contracts: &ResourceContracts) -> String {
        let tokens = tokenize(source);
        let cfg = build_function_cfg(&tokens, function, contracts);
        let row = analyze_legacy_c(source, function, contracts);
        format!("{cfg:#?}\n{row:#?}")
    }

    /// **The differential test.** Over generated chains of 1 to 40 arms (320
    /// functions), the loop's CFG and analysed row are the recursion's, to
    /// the byte. The recursive reference needs a large stack (it is what
    /// overflowed), so both readings run on a 256 MiB thread.
    #[test]
    fn the_loop_reads_every_generated_chain_as_the_recursion_did() {
        let compared = on_stack(256 << 20, || {
            let contracts = contracts();
            let mut compared = 0usize;
            let mut statuses = BTreeMap::<String, usize>::new();
            for arms in 1..=40usize {
                for variant in 0..8u64 {
                    let source = generated(arms as u64 * 1_000 + variant, arms);
                    let looped = token_reading(&source, "subject", &contracts);
                    let recursive =
                        with_recursion(|| token_reading(&source, "subject", &contracts));
                    assert_eq!(
                        looped, recursive,
                        "the loop and the recursion differ on\n{source}"
                    );
                    let status = analyze_legacy_c(&source, "subject", &contracts).map_or_else(
                        |error| format!("{error}"),
                        |row| format!("{:?}", row.status),
                    );
                    *statuses.entry(status).or_default() += 1;
                    compared += 1;
                }
            }
            eprintln!("FQ-55 differential: {compared} chains, statuses {statuses:?}");
            // The generated chains are not all one verdict: the comparison
            // covers Safe, Unsafe and Unknown rows alike.
            assert!(
                statuses.keys().any(|status| status == "Safe"),
                "{statuses:?}"
            );
            assert!(
                statuses.keys().any(|status| status == "Unsafe"),
                "{statuses:?}"
            );
            assert!(
                statuses.keys().any(|status| status == "Unknown"),
                "{statuses:?}"
            );
            compared
        });
        assert_eq!(compared, 320);
    }

    /// The same comparison through the whole-unit route (Clang's preparation
    /// and typed index included), on a sample of the generated chains.
    #[test]
    fn the_unit_route_reads_generated_chains_as_the_recursion_did() {
        if !clang_available() {
            return;
        }
        on_stack(256 << 20, || {
            let contracts = contracts();
            for (seed, arms) in [(7u64, 1usize), (11, 3), (13, 9), (17, 24), (19, 60)] {
                let source = generated(seed, arms);
                let unit = C11TranslationUnit {
                    source: &source,
                    ..C11TranslationUnit::default()
                };
                let looped = format!(
                    "{:#?}",
                    analyze_unrestricted_c11(&unit, "subject", &contracts)
                );
                let recursive = with_recursion(|| {
                    format!(
                        "{:#?}",
                        analyze_unrestricted_c11(&unit, "subject", &contracts)
                    )
                });
                assert_eq!(looped, recursive, "the unit routes differ on\n{source}");
            }
        });
    }

    /// The reference really is the recursion: on the same chain it uses
    /// several times the loop's stack (Linux, where pagemap measures it).
    #[test]
    fn the_reference_recurses_and_the_loop_does_not() {
        let source = chain(60);
        let reference = source.clone();
        let (looped, looped_kib) = high_water(move || {
            analyze_legacy_c(&source, "chain", &ResourceContracts::default()).map(|row| row.status)
        });
        let (recursive, recursive_kib) = high_water(move || {
            with_recursion(|| {
                analyze_legacy_c(&reference, "chain", &ResourceContracts::default())
                    .map(|row| row.status)
            })
        });
        assert_eq!(looped, recursive);
        #[cfg(target_os = "linux")]
        {
            let looped_kib = looped_kib.expect("Linux /proc/self/pagemap must be readable");
            let recursive_kib = recursive_kib.expect("Linux /proc/self/pagemap must be readable");
            eprintln!("FQ-55 60 arms: loop {looped_kib} KiB, recursion {recursive_kib} KiB");
            assert!(
                recursive_kib > 2 * looped_kib,
                "{recursive_kib} vs {looped_kib}"
            );
        }
        #[cfg(not(target_os = "linux"))]
        assert_eq!((looped_kib, recursive_kib), (None, None));
    }

    /// At the bound the chain is read on a 2 MiB thread, through the token
    /// route and (with Clang) the whole-unit route.
    #[test]
    fn a_chain_at_the_bound_is_read_on_a_worker_stack() {
        let row = on_stack(WORKER_STACK, || {
            analyze_legacy_c(
                &chain(IF_CHAIN_ARM_BOUND),
                "chain",
                &ResourceContracts::default(),
            )
        })
        .expect("a chain at the bound is read");
        assert_eq!(row.status, crate::legacy_c::AnalysisStatus::Safe);
        if clang_available() {
            let verdict = on_stack(WORKER_STACK, || {
                let source = chain(IF_CHAIN_ARM_BOUND);
                let unit = C11TranslationUnit {
                    source: &source,
                    ..C11TranslationUnit::default()
                };
                matches!(
                    analyze_unrestricted_c11(&unit, "chain", &ResourceContracts::default()),
                    Ok(UnrestrictedLegacyResult::Safe(_))
                )
            });
            assert!(verdict, "the unit route reads a chain at the bound");
        }
    }

    /// One arm beyond the bound the body is refused by name, on a 2 MiB
    /// thread: a refusal, not a crash, and never `Safe`.
    #[test]
    fn a_chain_beyond_the_bound_is_refused_by_name() {
        let error = on_stack(WORKER_STACK, || {
            analyze_legacy_c(
                &chain(IF_CHAIN_ARM_BOUND + 1),
                "chain",
                &ResourceContracts::default(),
            )
        })
        .expect_err("a chain beyond the bound is refused");
        assert!(
            matches!(
                &error,
                LegacyCError::MalformedFunction {
                    reason: Some(reason),
                    ..
                } if *reason == IF_CHAIN_REFUSAL
            ),
            "{error:?}"
        );
        assert!(error.to_string().contains("rule 13za"), "{error}");
        // The arm refused is the first beyond the bound, on its own line.
        assert!(
            matches!(error, LegacyCError::MalformedFunction { line, .. } if line == IF_CHAIN_ARM_BOUND + 2),
            "{error:?}"
        );
        if clang_available() {
            let result = on_stack(WORKER_STACK, || {
                let source = chain(IF_CHAIN_ARM_BOUND + 1);
                let unit = C11TranslationUnit {
                    source: &source,
                    ..C11TranslationUnit::default()
                };
                format!(
                    "{:?}",
                    analyze_unrestricted_c11(&unit, "chain", &ResourceContracts::default())
                )
            });
            assert!(!result.starts_with("Ok(Safe"), "{result}");
            assert!(result.contains("rule 13za"), "{result}");
        }
    }

    /// A malformed body keeps its unnamed refusal: the name is the bound's
    /// alone.
    #[test]
    fn an_unrelated_parse_failure_keeps_no_name() {
        let error = analyze_legacy_c(
            "int chain(int x) { if (x) return 0; else if (x == 1 return 1; }",
            "chain",
            &ResourceContracts::default(),
        )
        .expect_err("a malformed body is refused");
        assert!(
            matches!(error, LegacyCError::MalformedFunction { reason: None, .. }),
            "{error:?}"
        );
    }

    /// `QCore.TokenRouteIfChain.armBound` is [`IF_CHAIN_ARM_BOUND`].
    #[test]
    fn lean_arm_bound_is_the_rust_bound() {
        let line = LEAN
            .lines()
            .find(|line| line.starts_with("def armBound : Nat := "))
            .expect("the Lean bound exists");
        let value = line
            .trim_start_matches("def armBound : Nat := ")
            .trim()
            .parse::<usize>()
            .expect("a number");
        assert_eq!(value, IF_CHAIN_ARM_BOUND);
        assert!(IF_CHAIN_REFUSAL.contains(&IF_CHAIN_ARM_BOUND.to_string()));
    }

    /// Card `TOKEN-ROUTE-STATEMENT-NESTING-STACK`: 1,500 nested `if` blocks,
    /// 1,500 nested bare `{}` blocks, 1,200 mixed nested statements (`if`,
    /// `else if`, `{}`, `while`, `for`, `do ... while`, `switch`), and deep
    /// parse-error unwinding all complete on a 2 MiB thread stack without
    /// overflowing, while preserving exact verdicts (`Safe`, `Unsafe`, and
    /// `MalformedFunction`).
    #[test]
    fn deep_statement_nesting_does_not_overflow_worker_stack() {
        // 1. 1,500 nested `if` blocks -> Safe on a 2 MiB stack (previously
        //    overflowed at depth 45 in debug and 1,183 in release).
        let row = on_stack(WORKER_STACK, || {
            analyze_legacy_c(&nested(1_500), "chain", &ResourceContracts::default())
        })
        .expect("1,500 nested `if` blocks are read on a 2 MiB stack");
        assert_eq!(row.status, crate::legacy_c::AnalysisStatus::Safe);

        // 2. 1,500 nested bare `{}` blocks -> Safe on a 2 MiB stack.
        let bare_blocks = {
            let mut body = String::from("int bare(int x) {\n");
            for _ in 0..1_500 {
                body.push_str("{\n");
            }
            body.push_str("x = x + 1;\n");
            for _ in 0..1_500 {
                body.push_str("}\n");
            }
            body.push_str("return x;\n}\n");
            body
        };
        let row = on_stack(WORKER_STACK, move || {
            analyze_legacy_c(&bare_blocks, "bare", &ResourceContracts::default())
        })
        .expect("1,500 nested `{}` blocks are read on a 2 MiB stack");
        assert_eq!(row.status, crate::legacy_c::AnalysisStatus::Safe);

        // 3. 1,200 nested `if` blocks containing a custody leak at the deepest
        //    level -> Unsafe (verdict preserved, never flipped to Safe).
        let deep_leak = {
            let mut body = format!("{PRELUDE}int deep_leak(int x) {{\n    void *p = q_alloc();\n");
            for level in 0..1_200 {
                body.push_str(&format!("if (x != {level}) {{\n"));
            }
            body.push_str("return 1;\n");
            for _ in 0..1_200 {
                body.push_str("}\n");
            }
            body.push_str("q_free(p);\nreturn 0;\n}\n");
            body
        };
        let row = on_stack(WORKER_STACK, move || {
            let contracts = contracts();
            analyze_legacy_c(&deep_leak, "deep_leak", &contracts)
        })
        .expect("1,200 nested `if` blocks with deep leak are analysed");
        assert_eq!(row.status, crate::legacy_c::AnalysisStatus::Unsafe);

        // 4. 1,000 nested `if`/`else if`/`{}` blocks plus 60 nested loop and
        //    `switch` levels (`while`, `for`, `do ... while`, `switch`, well
        //    above the old 45-level debug overflow) -> Safe on a 2 MiB stack.
        let mixed = {
            let mut body = String::from("int mixed(int x) {\n");
            let mut closers: Vec<&str> = Vec::with_capacity(1_060);
            for level in 0..1_000usize {
                if level % 2 == 0 {
                    body.push_str(&format!(
                        "if (x == -1) return 0; else if (x != {level}) {{\n"
                    ));
                } else {
                    body.push_str("{\n");
                }
                closers.push("}\n");
            }
            for level in 0..60usize {
                match level % 4 {
                    0 => {
                        body.push_str("while (x > 10) {\n");
                        closers.push("}\n");
                    }
                    1 => {
                        body.push_str("for (int i = 0; i < 1; i = i + 1) {\n");
                        closers.push("}\n");
                    }
                    2 => {
                        body.push_str("do {\n");
                        closers.push("} while (0);\n");
                    }
                    _ => {
                        body.push_str("switch (x) {\ncase 0:\n");
                        closers.push("break;\n}\n");
                    }
                }
            }
            body.push_str("x = 1;\n");
            while let Some(closer) = closers.pop() {
                body.push_str(closer);
            }
            body.push_str("return x;\n}\n");
            body
        };
        let row = on_stack(WORKER_STACK, move || {
            analyze_legacy_c(&mixed, "mixed", &ResourceContracts::default())
        })
        .expect("1,060 mixed nested statements are read on a 2 MiB stack");
        assert_eq!(row.status, crate::legacy_c::AnalysisStatus::Safe);

        // 5. Parse failure at depth 1,200 inside nested `while`/`if` blocks
        //    unwinds cleanly on a 2 MiB stack (refused, never crashes).
        let deep_malformed = {
            let mut body = String::from("int bad(int x) {\n");
            for level in 0..1_200usize {
                if level % 2 == 0 {
                    body.push_str("while (x > 10) {\n");
                } else {
                    body.push_str("if (x != 0) {\n");
                }
            }
            body.push_str("if (x == 1 return 1;\n");
            for _ in 0..1_200 {
                body.push_str("}\n");
            }
            body.push_str("return 0;\n}\n");
            body
        };
        let err = on_stack(WORKER_STACK, move || {
            analyze_legacy_c(&deep_malformed, "bad", &ResourceContracts::default())
        })
        .expect_err("deeply nested malformed statement is refused");
        assert!(
            matches!(err, LegacyCError::MalformedFunction { reason: None, .. }),
            "{err:?}"
        );

        // 6. Whole-unit route (Clang) on 200 nested `if` blocks (well above
        //    the prior debug overflow at 44 and within Clang's own bracket
        //    nesting limit) -> Safe on a 2 MiB stack.
        if clang_available() {
            let verdict = on_stack(WORKER_STACK, || {
                let source = nested(200);
                let unit = C11TranslationUnit {
                    source: &source,
                    ..C11TranslationUnit::default()
                };
                matches!(
                    analyze_unrestricted_c11(&unit, "chain", &ResourceContracts::default()),
                    Ok(UnrestrictedLegacyResult::Safe(_))
                )
            });
            assert!(
                verdict,
                "the unit route reads 200 nested `if` blocks on a 2 MiB stack"
            );
        }
    }

    // ----------------------------------------------------------- measurements

    fn unit_route(source: &str) -> String {
        let unit = C11TranslationUnit {
            source,
            ..C11TranslationUnit::default()
        };
        match analyze_unrestricted_c11(&unit, "chain", &ResourceContracts::default()) {
            Ok(UnrestrictedLegacyResult::Safe(_)) => "Safe".to_owned(),
            Ok(other) => format!("{:?}", std::mem::discriminant(&other)),
            Err(error) => format!("error {error}"),
        }
    }

    /// A body whose `if` statements nest `depth` levels (not a chain), for
    /// the recursion this card leaves in place.
    fn nested(depth: usize) -> String {
        let mut body = String::from("int chain(int x) {\n");
        for level in 0..depth {
            body.push_str(&format!("if (x != {level}) {{\n"));
        }
        body.push_str("x = 1;\n");
        for _ in 0..depth {
            body.push_str("}\n");
        }
        body.push_str("return x;\n}\n");
        body
    }

    /// One reading on a 2 MiB thread, chosen by the environment; a stack
    /// overflow aborts the process (the report's bisection reads the exit).
    #[test]
    #[ignore = "measurement: FQ55_ARMS, FQ55_ROUTE (token|unit), FQ55_SHAPE (chain|nested)"]
    fn measure_one_reading_on_a_worker_stack() {
        let arms: usize = std::env::var("FQ55_ARMS")
            .expect("FQ55_ARMS")
            .parse()
            .expect("a number");
        let route = std::env::var("FQ55_ROUTE").unwrap_or_default();
        let shape = std::env::var("FQ55_SHAPE").unwrap_or_default();
        let source = if shape == "nested" {
            nested(arms)
        } else {
            chain(arms)
        };
        let answer = on_stack(WORKER_STACK, move || {
            if route == "unit" {
                unit_route(&source)
            } else {
                format!(
                    "{:?}",
                    analyze_legacy_c(&source, "chain", &ResourceContracts::default())
                        .map(|row| row.status)
                )
            }
        });
        eprintln!("FQ55 probe arms={arms} answer={answer}");
    }

    /// The stack high-water mark of both routes over chains of growing length.
    #[test]
    #[ignore = "measurement"]
    fn measure_the_stack_by_chain_length() {
        for arms in [1usize, 10, 20, 40, 80, 120, 400, IF_CHAIN_ARM_BOUND] {
            let source = chain(arms);
            let (row, kib) = high_water(move || {
                analyze_legacy_c(&source, "chain", &ResourceContracts::default())
                    .map(|row| row.status)
            });
            eprintln!("FQ55 token arms={arms} kib={kib:?} result={row:?}");
            if clang_available() {
                let source = chain(arms);
                let (result, kib) = high_water(move || unit_route(&source));
                eprintln!("FQ55 unit arms={arms} kib={kib:?} result={result}");
            }
        }
    }
}
