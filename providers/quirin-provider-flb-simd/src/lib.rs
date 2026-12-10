//! Quirin resource-custody contract plugin for Fluent Bit `flb_simd.h`.

pub mod check;

pub const NAMESPACE: &str = "flb_simd";
pub const PUBLISHED: &[&str] = &["flb_simd/simd.qv"];

pub const MODULES: &[(&str, &str)] = &[(
    "flb_simd/simd.qv",
    include_str!("../contracts/flb_simd/simd.qv"),
)];
