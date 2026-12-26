// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody and bounds refinement contract plugin for snappy.

pub mod check;

pub const NAMESPACE: &str = "snappy";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[(
    "snappy/snappy.qv",
    include_str!("../contracts/snappy/snappy.qv"),
)];
