// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody contract plugin for avro (red-black tree).

pub mod check;

pub const NAMESPACE: &str = "avro";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[
    ("avro/avro.qv", include_str!("../contracts/avro/avro.qv")),
];
