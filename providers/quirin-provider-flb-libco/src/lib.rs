// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody contract plugin for flb_libco (cooperative coroutines).

pub mod check;

pub const NAMESPACE: &str = "flb_libco";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[(
    "flb_libco/libco.qv",
    include_str!("../contracts/flb_libco/libco.qv"),
)];
