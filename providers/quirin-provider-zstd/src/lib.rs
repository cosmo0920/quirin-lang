// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody and bounds refinement contract plugin for zstd.

pub mod check;

pub const NAMESPACE: &str = "zstd";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[
    ("zstd/zstd.qv", include_str!("../contracts/zstd/zstd.qv")),
];
