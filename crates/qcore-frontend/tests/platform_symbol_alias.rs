// SPDX-License-Identifier: Apache-2.0

use qcore_frontend::{
    frontend::{DeclarationKind, SourcePlatform, parse_source_program},
    lexer::TokenKind,
};

#[test]
fn parses_and_elaborates_platform_extern_fn_aliases() {
    let source = r#"
module contract;

[[quant #platform Linux|Darwin|FreeBSD]]
extern fn basename(path: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(path);
    ensures normal resource_return_interior(path, nonnull);
};

[[quant #platform Linux]]
alias extern fn __xpg_basename = basename;

[[quant #platform NT]]
alias extern fn _nt_basename = basename;
"#;
    let program = parse_source_program(source).expect("platform aliases parse");
    assert_eq!(program.extern_fn_aliases().len(), 2);
    assert_eq!(program.extern_fn_aliases()[0].value.name, "__xpg_basename");
    assert_eq!(program.extern_fn_aliases()[0].value.target, "basename");
    assert_eq!(
        program.extern_fn_aliases()[0].value.platforms,
        vec![SourcePlatform::Linux]
    );
    assert_eq!(program.extern_fn_aliases()[1].value.name, "_nt_basename");
    assert_eq!(
        program.extern_fn_aliases()[1].value.platforms,
        vec![SourcePlatform::Nt]
    );

    assert_eq!(program.declarations.len(), 3);
    let base = &program.declarations[0].value;
    assert_eq!(base.name, "basename");
    assert_eq!(base.kind, DeclarationKind::ExternFunction);
    assert_eq!(
        base.platforms,
        vec![
            SourcePlatform::Linux,
            SourcePlatform::Darwin,
            SourcePlatform::FreeBsd
        ]
    );
    assert_eq!(base.alias_of, None);

    let linux_alias = &program.declarations[1].value;
    assert_eq!(linux_alias.name, "__xpg_basename");
    assert_eq!(linux_alias.kind, DeclarationKind::ExternFunction);
    assert_eq!(linux_alias.platforms, vec![SourcePlatform::Linux]);
    assert_eq!(linux_alias.alias_of.as_deref(), Some("basename"));
    assert_eq!(linux_alias.parameters, base.parameters);
    assert_eq!(linux_alias.result_type, base.result_type);
    assert_eq!(linux_alias.function_contract, base.function_contract);
    assert_eq!(
        linux_alias.tokens.get(2),
        Some(&TokenKind::Word("__xpg_basename".to_owned()))
    );
}

#[test]
fn parses_data_model_widths_windows_alias_and_negated_platform() {
    let source = r#"
module contract;

[[quant #platform LP64]]
extern fn mz_crc32(crc: u64, ptr: ptr<const, u8>, buf_len: usize) -> u64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(crc);
    ensures normal resource_borrowed(ptr);
    ensures normal resource_borrowed(buf_len);
    ensures normal resource_return_none();
};

[[quant not #platform windows]]
extern fn posix_only(x: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};

[[quant not #platform nt|LLP64]]
alias extern fn __posix_only_alias = posix_only;
"#;
    let program = parse_source_program(source).expect("widths & negated platform parse");
    assert_eq!(program.declarations.len(), 3);
    assert_eq!(
        program.declarations[0].value.platforms,
        vec![SourcePlatform::Lp64]
    );
    assert!(!program.declarations[0].value.platform_negated);

    assert_eq!(
        program.declarations[1].value.platforms,
        vec![SourcePlatform::Nt]
    );
    assert!(program.declarations[1].value.platform_negated);

    assert_eq!(
        program.declarations[2].value.platforms,
        vec![SourcePlatform::Nt, SourcePlatform::Llp64]
    );
    assert!(program.declarations[2].value.platform_negated);
    assert_eq!(
        program.declarations[2].value.alias_of.as_deref(),
        Some("posix_only")
    );
}

#[test]
fn refuses_unknown_or_duplicate_platforms_and_invalid_aliases() {
    let unknown_platform = r#"
module contract;
[[quant #platform Solaris]]
extern fn foo() -> unit contract { requires resource_contract_v1; };
"#;
    let err = parse_source_program(unknown_platform).expect_err("unknown platform refused");
    assert!(err.message.contains("unknown platform `Solaris`"));

    let dup_platform = r#"
module contract;
[[quant #platform Linux|Linux]]
extern fn foo() -> unit contract { requires resource_contract_v1; };
"#;
    let err = parse_source_program(dup_platform).expect_err("duplicate platform refused");
    assert!(err.message.contains("duplicate platform `Linux`"));

    let dangling = r#"
module contract;
[[quant #platform Linux]]
alias extern fn __xpg_basename = basename;
"#;
    let err = parse_source_program(dangling).expect_err("dangling target refused");
    assert!(err.message.contains("targets unknown extern fn `basename`"));

    let self_alias = r#"
module contract;
extern fn basename(path: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(path);
    ensures normal resource_return_interior(path, nonnull);
};
alias extern fn basename = basename;
"#;
    let err = parse_source_program(self_alias).expect_err("self-alias refused");
    assert!(err.message.contains("cannot alias itself"));

    let collision = r#"
module contract;
extern fn a() -> unit contract { requires resource_contract_v1; };
extern fn b() -> unit contract { requires resource_contract_v1; };
alias extern fn a = b;
"#;
    let err = parse_source_program(collision).expect_err("collision refused");
    assert!(
        err.message
            .contains("collides with an existing declaration")
    );
}
