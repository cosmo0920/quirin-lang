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
//! Follow-up `SOURCE-STATEMENT-HEAD-TOKENS-UNREAD` (row R07): a statement head is
//! read to its end and a block ends its statement.
//!
//! The parser used to take the *last* block before the next statement word as a
//! statement's body, and the routes read the head up to the *first* one, so
//! `for i in 0..3 { print dec i; } 7 { print dec 5; }` lost its first body.
//! `declaration_body.rs` compares the parser with `QCore.DeclarationBody` on item
//! lists; here each program compiles without the marked text, on the route that
//! executes it, and is refused with it, where it stands.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::VectorFile;
use qcore_compiler::{CompileOptions, SourceFile, compile_files, parse_source_program};

fn compile(source: &str) -> Result<String, (String, usize, String)> {
    compile_files(
        &[SourceFile::new("heads.qr", source)],
        &CompileOptions::default(),
    )
    .map(|module| module.c_source.unwrap_or_default())
    .map_err(|errors| {
        let at = &errors[0].location;
        let line: usize = source
            .split_inclusive('\n')
            .take(at.line - 1)
            .map(str::len)
            .sum();
        (
            errors[0].code.to_string(),
            line + at.column - 1,
            errors[0].message.clone(),
        )
    })
}

/// `«…»` is the text under test; the refusal points at its first token.
fn check(code: &str, marked: &str) {
    let at = marked.find('«').unwrap();
    let end = marked.find('»').unwrap();
    let with = marked.replace(['«', '»'], "");
    let without = format!("{}{}", &marked[..at], &marked[end + '»'.len_utf8()..]);
    compile(&without).unwrap_or_else(|error| panic!("{without}\n{error:?}"));
    match compile(&with) {
        Ok(_) => panic!("accepted:\n{with}"),
        Err((found, place, message)) => {
            assert_eq!((found.as_str(), place), (code, at), "{message}\n{with}");
        }
    }
}

/// Puts `marked` (whose place in `program` is `at`) into a whole program.
fn each(code: &str, program: &str, at: &str, forms: &[&str]) {
    assert_eq!(program.matches(at).count(), 1, "{at}");
    for form in forms {
        check(code, &program.replace(at, form));
    }
}

const BUFFER: &str = "#import std.buffer;\n#import std.fmt;\n#import std.io;\n\
    fn main() -> unit effects { io, alloc } {\n    let b = bytes(1);\n    @\n    drop b;\n    \
    return;\n}\n";
const SEQUENTIAL: &str = "error Failure { Failed; }\nfn main() -> i32 {\n    @\n    return 0;\n}\n";

#[test]
fn a_loop_keeps_its_whole_body_and_reads_its_whole_head() {
    each(
        "Q000",
        BUFFER,
        "@",
        &[
            // The body that was dropped, and what stood between the blocks.
            "for i in 0..3 { print dec i; } «7 { print dec 5; }»",
            "for i in 0..3 { print dec i; } «7»",
            "for i in 0..3 { print dec i; } «,»",
            "for i in 0..3 { print dec i; } «;»",
            "for i in 0..3 { print dec i; } «?»",
            "for i in 0..3 { print dec i; } «( )»",
            // The head.
            "for i «7» in 0..3 { print dec i; }",
            "for i in «,» 0..3 { print dec i; }",
            "for i in 0 «7» ..3 { print dec i; }",
            "for i in 0. «7» .3 { print dec i; }",
            "for i in 0..7 «3» { print dec i; }",
            "for i in 0..3 «zz» { print dec i; }",
            "for i in 0..3 «* 2» { print dec i; }",
            "for i in 0..3 «[0]» { print dec i; }",
            "for i in 0..3 «()» { print dec i; }",
        ],
    );
    each(
        "Q000",
        SEQUENTIAL,
        "@",
        &["[| #summarize |] for i in 0..3 «7» { }"],
    );
}

#[test]
fn both_bodies_after_two_loops_are_emitted() {
    let twice = compile(&BUFFER.replace(
        "@",
        "for i in 0..2 { print dec i; } for j in 0..1 { print dec j; }",
    ));
    let once = compile(&BUFFER.replace("@", "for i in 0..2 { print dec i; }"));
    assert_ne!(twice.unwrap(), once.unwrap());
}

#[test]
fn a_release_names_one_place() {
    let program = SEQUENTIAL.replace(
        "    @",
        "    let r = qcore_acquire(2, true, Failure);\n    @",
    );
    each(
        "Q000",
        &program,
        "@",
        &[
            "drop r «7»;",
            "drop «7» r;",
            "drop r «r»;",
            "drop r «, r»;",
            "drop r «()»;",
            "drop r «{ }»;",
            "drop r;«;»",
            "move r «7»;",
            "move «7 mut» r;",
            "move r «[0]»;",
        ],
    );
    // A field path is another place; this route releases whole bindings.
    each("Q103", &program, "@", &["drop r«.b»;", "move r«.b»;"]);
    let looped = program.replace("@", "[| #summarize |] for i in 0..1 { @ }");
    each("Q000", &looped, "@", &["drop r «7»;"]);
    each("Q103", &looped, "@", &["drop r«.b»;"]);
}

#[test]
fn an_error_region_and_its_handler_are_read_whole() {
    let program = SEQUENTIAL.replace(
        "@",
        "error region R @1 { let r = qcore_acquire(1, true, Failure); drop r @2; credit 7; \
         qcore_check(false, Failure); } catch (Failure) quant open R as pack { discharge pack @3; }",
    );
    let at = |place: &str| {
        ["@1", "@2", "@3"]
            .iter()
            .filter(|other| **other != place)
            .fold(program.clone(), |text, other| text.replace(other, ""))
    };
    each(
        "Q000",
        &at("@1"),
        "@1",
        &["«7»", "«zz»", "«epoch»", "«( )»"],
    );
    each("Q000", &at("@2"), "@2", &["«7»", "«zz»"]);
    each("Q103", &at("@2"), "@2", &["«.b»"]);
    each("Q000", &at("@3"), "@3", &["«7»", "«zz»", "«.b»"]);
}

const MUTEX: &str = "#import std.concurrency; fn main() -> unit {\n\
    thread scope s @1 {\nlet buf = protected 4;\nlet m = mutex guards buf;\n\
    with lock m @2 as @3 g @4 {\nlet b = borrow buf with g; drop b @5;\nthread scope c under g @6 { }\n\
    }\n@7\n}\n}\n";

fn mutex(place: &str, forms: &[&str], code: &str) {
    let program = (1..8)
        .map(|at| format!("@{at}"))
        .filter(|other| other != place)
        .fold(MUTEX.to_owned(), |text, other| text.replace(&other, ""));
    each(code, &program, place, forms);
}

#[test]
fn the_mutex_route_reads_its_scopes_and_critical_sections_whole() {
    mutex("@1", &["«7»", "«zz»"], "Q000");
    // A clause the parser reads and the entry's own scope has no meaning for.
    mutex("@1", &["«under 4»", "«share 4»"], "Q600");
    for place in ["@2", "@3", "@4"] {
        mutex(place, &["«7»", "«.zz»", "«( )»"], "Q000");
    }
    // The route counts the names and integers of a scope clause.
    mutex("@6", &["«7»", "«g»"], "Q600");
    mutex("@6", &["«.zz»", "«( )»"], "Q000");
    mutex("@5", &["«7»", "«zz»"], "Q000");
    mutex("@5", &["«.zz»"], "Q600");
    mutex("@7", &["«7»", "«;»", "«7 { }»"], "Q000");
}

const TASK_MUTEX: &str = "#import std.concurrency;\nconcurrency checked;\n\
    fn painter(cell: shared<Buffer>) -> unit {\n\
        with lock cell as g @1 { open g; write cell with g; close g; }\n}\n\
    fn main() -> unit effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, \
    may_block } {\n    let a = qcore_buffer_new(7)?;\n    let m = mutex guards a;\n\
        thread scope s @2 {\n        let first = spawn s painter(share a under m)?;\n\
            with lock m @3 as g { read a with g; } @4\n        join move first;\n    }\n\
        drop a @5;\n    return;\n}\n";

#[test]
fn the_task_mutex_route_reads_its_heads_whole() {
    for (place, forms, code) in [
        ("@1", ["«7»", "«zz»"], "Q000"),
        ("@2", ["«7»", "«zz»"], "Q000"),
        ("@3", ["«7»", "«zz»"], "Q000"),
        ("@4", ["«7»", "«7 { }»"], "Q000"),
        ("@5", ["«7»", "«a»"], "Q000"),
    ] {
        let program = (1..6)
            .map(|at| format!("@{at}"))
            .filter(|other| other != place)
            .fold(TASK_MUTEX.to_owned(), |text, other| {
                text.replace(&other, "")
            });
        each(code, &program, place, &forms);
    }
}

/// The task-mutex lowering declines these statements, and the route that is tried
/// next refuses the module at another place.
#[test]
fn the_task_mutex_route_declines_what_it_does_not_read() {
    let plain = (1..6).fold(TASK_MUTEX.to_owned(), |text, at| {
        text.replace(&format!("@{at}"), "")
    });
    compile(&plain).unwrap();
    for (place, with) in [
        ("thread scope s ", "thread scope s epoch "),
        ("thread scope s ", "thread scope s under m "),
        ("thread scope s ", "thread scope s share a under m "),
        ("under m)?;", "under m)? 7;"),
        ("under m)?;", "under m)? ?;"),
    ] {
        let program = plain.replace(place, with);
        assert_ne!(program, plain);
        assert_eq!(compile(&program).unwrap_err().0, "Q600", "{program}");
    }
}

const FLAT_EPOCH: &str = "#import std.concurrency;\nfn main() -> unit {\n\
    thread scope e epoch @1 {\nbound 65536 effort 1000;\noverhead scope 512 thread 128;\n\
    thread scope w @2 { peak 1024; credit 4096 effort 100; join(drop); } @3\n}\n}\n";

#[test]
fn an_epoch_and_its_workers_are_read_whole() {
    let at = |place: &str| {
        ["@1", "@2", "@3"]
            .iter()
            .filter(|other| **other != place)
            .fold(FLAT_EPOCH.to_owned(), |text, other| text.replace(other, ""))
    };
    each("Q000", &at("@1"), "@1", &["«7»", "«epoch»", "«under e»"]);
    each("Q000", &at("@2"), "@2", &["«7»", "«zz»"]);
    each(
        "Q600",
        &at("@2"),
        "@2",
        &["«epoch»", "«under e»", "«share e under e»"],
    );
    each("Q000", &at("@3"), "@3", &["«7»", "«zz { }»"]);
}

const EPOCH_TASKS: &str = "#import std.concurrency;
concurrency checked;
error Failure { Failed; }
fn worker(value: i32) -> i32 { return value; }
fn main() -> i32 effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block } {
    thread scope plan epoch @1 {
        bound 65536 effort 1000;
        overhead scope 512 thread 128;
        thread scope worker @2 { copy; peak 1024; effort 10; credit 4096 effort 100; }
    }
    let value = 42;
    thread scope s @3 {
        let handle = spawn s worker(copy value)?;
        let answer = join move handle?;
        error region R @4 {
            let owner = qcore_buffer_new(7)?;
            drop owner @5;
            credit 5;
            qcore_check(false, Failure);
        } catch (Failure) quant open R as pack { discharge pack @6; }
        return answer;
    }
}
";

#[test]
fn a_composed_epoch_is_read_whole() {
    for (place, forms, code) in [
        ("@1", ["«7»", "«zz»"], "Q000"),
        ("@2", ["«7»", "«zz»"], "Q000"),
        ("@2", ["«epoch»", "«under plan»"], "Q600"),
        ("@3", ["«7»", "«zz»"], "Q000"),
        ("@4", ["«7»", "«zz»"], "Q000"),
        ("@5", ["«7»", "«zz»"], "Q000"),
        ("@5", ["«.b»", "«.b.c»"], "Q302"),
        ("@6", ["«7»", "«.b»"], "Q000"),
    ] {
        let program = (1..7)
            .map(|at| format!("@{at}"))
            .filter(|other| other != place)
            .fold(EPOCH_TASKS.to_owned(), |text, other| {
                text.replace(&other, "")
            });
        each(code, &program, place, &forms);
    }
}

const RC: &str = "#import std.rc;\n#import std.io;\n#import std.fmt;\n\
    fn main() -> unit effects { alloc, io } {\n    let r = rc_new(42);@\n    { }\n    drop r;\n    \
    return;\n}\n";

#[test]
fn an_empty_statement_is_refused_on_the_reference_counted_route() {
    each("Q000", RC, "@", &["«;»", "«7;»", "«:: rc_get(r);»"]);
}

const FIELDS: &str = include_str!("fixtures/bitfield_concurrency/addressable.qr");

/// The route whose tasks write disjoint fields reads its own statements: its
/// scope's head, each `let NAME = TASK;`, and nothing else.
#[test]
fn the_disjoint_field_route_reads_every_statement_whole() {
    let spawn = "        let left = spawn workers writer(write pair.left)?;";
    let join = "let left_done = join move left?;";
    let program = FIELDS.replace("\r\n", "\n");
    each(
        "Q600",
        &program,
        spawn,
        &[
            "let «7» left = spawn workers writer(write pair.left)?;",
            "let left «7» = spawn workers writer(write pair.left)?;",
            "let left «: Handle» = spawn workers writer(write pair.left)?;",
            "let left = «7» spawn workers writer(write pair.left)?;",
            "let left = spawn workers writer(write pair.left)? «7»;",
            "let left = spawn workers writer(write pair.left)? «?»;",
        ],
    );
    each(
        "Q600",
        &program,
        join,
        &[
            "let left_done «7» = join move left?;",
            "let left_done = «7» join move left?;",
            "let left_done = join move left? «7»;",
            "let left_done = join move left? «( )»;",
        ],
    );
    let scope = "thread scope workers {";
    each("Q000", &program, scope, &["thread scope workers «7» {"]);
    // The scope clause is the mutex route's.
    each(
        "Q600",
        &program,
        scope,
        &[
            "thread scope workers «epoch» {",
            "thread scope workers «under pair» {",
        ],
    );
}

/// The shared item lists of this one statement, which only a route reads.
#[test]
fn the_disjoint_field_route_reads_a_task_statement_as_lean_does() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-frontend/tests/vectors/declaration_body.vectors.json"
    ));
    let program = FIELDS.replace("\r\n", "\n");
    let statement = "left = spawn workers writer(write pair.left)?;";
    let start = program.find(statement).unwrap();
    let (mut rows, mut placed) = (0, 0);
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        if row.str("kind") != "taskLocal" {
            continue;
        }
        let items = row.str_list("items");
        let mut text = String::new();
        let mut starts = Vec::new();
        for item in &items {
            text.push(' ');
            starts.push(start + text.len());
            text.push_str(match *item {
                "word" => "left",
                "equals" => "=",
                "task" => "spawn workers writer(write pair.left)?",
                "semicolon" => ";",
                "integer" => "7",
                "other" => "?",
                "comma" => ",",
                "noexcept" => "noexcept",
                "dot" => ".",
                "minus" => "-",
                "body" => "{ }",
                "less" => "<",
                "under" => "under",
                item => panic!("{item}"),
            });
        }
        let got = compile(&program.replace(statement, &text));
        let expected = row.expected_ctor();
        rows += 1;
        assert_eq!(got.is_ok(), expected.ctor == "read", "{text}: {got:?}");
        // Without a binder or a task expression the route refuses the statement
        // before it reads its head.
        if let Err((code, place, message)) = got
            && code == "Q600"
            && message.starts_with("expected")
        {
            let index = usize::try_from(expected.arg_int(0, &row.id)).unwrap();
            assert_eq!(place, starts[index], "{text}: {message}");
            placed += 1;
        }
    }
    assert_eq!((rows, placed), (47, 32));
}

/// Statements that no executable route admits are read by the same parser.
#[test]
fn a_block_ends_every_statement_that_has_one() {
    for statement in [
        "for i in 0..3 { }",
        "while more { }",
        "unsafe { }",
        "thread scope s { }",
        "with lock m as g { }",
        "error region R { } catch (E) { }",
        "if (true) { }",
        "if (true) { } else { }",
        "match f() { Result::Ok { value: a } => { } Result::Err { error: e } => { } }",
        "{ }",
    ] {
        let head = format!("fn main() -> i32 {{ {statement} ");
        parse_source_program(&format!("{head}return 0; }}")).unwrap();
        for extra in ["7 { }", "7", ", { }", "? { }", "( ) { }", "[0]", ";"] {
            let source = format!("{head}{extra} return 0; }}");
            let error = parse_source_program(&source).expect_err(&source);
            assert_eq!(error.span.start, head.len(), "{source}: {}", error.message);
            assert_eq!(error.message, "expected a statement", "{source}");
        }
    }
}
