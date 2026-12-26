// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody contract plugin for libbacktrace (stack backtraces).

pub mod check;

pub const NAMESPACE: &str = "libbacktrace";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[(
    "libbacktrace/backtrace.qv",
    include_str!("../contracts/libbacktrace/backtrace.qv"),
)];
