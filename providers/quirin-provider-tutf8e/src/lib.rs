// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody contract plugin for tutf8e (UTF-8 encoding).

pub mod check;

pub const NAMESPACE: &str = "tutf8e";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[(
    "tutf8e/tutf8e.qv",
    include_str!("../contracts/tutf8e/tutf8e.qv"),
)];
