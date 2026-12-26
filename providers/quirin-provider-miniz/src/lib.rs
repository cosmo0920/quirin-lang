//! Quirin resource-custody contract plugin for miniz.

pub mod check;

pub const NAMESPACE: &str = "miniz";
pub const PUBLISHED: &[&str] = &["miniz/miniz.qv"];

pub const MODULES: &[(&str, &str)] = &[
    (
        "miniz/miniz.qv",
        include_str!("../contracts/miniz/miniz.qv"),
    ),
];
