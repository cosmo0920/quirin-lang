// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody contract plugin for nghttp2 (HTTP/2 session and callbacks).

pub mod check;

pub const NAMESPACE: &str = "nghttp2";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[(
    "nghttp2/session.qv",
    include_str!("../contracts/nghttp2/session.qv"),
)];
