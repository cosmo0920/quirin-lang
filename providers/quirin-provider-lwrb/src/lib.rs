// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody contract plugin for lwrb (ring buffer).

pub mod check;

pub const NAMESPACE: &str = "lwrb";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[
    ("lwrb/lwrb.qv", include_str!("../contracts/lwrb/lwrb.qv")),
];
