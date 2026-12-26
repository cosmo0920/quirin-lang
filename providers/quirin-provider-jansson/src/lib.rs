// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody contract plugin for jansson (JSON value/load/dump).

pub mod check;

pub const NAMESPACE: &str = "jansson";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[(
    "jansson/jansson.qv",
    include_str!("../contracts/jansson/jansson.qv"),
)];
