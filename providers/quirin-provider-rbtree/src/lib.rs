// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody contract plugin for rbtree (red-black tree).

pub mod check;

pub const NAMESPACE: &str = "rbtree";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[(
    "rbtree/rbtree.qv",
    include_str!("../contracts/rbtree/rbtree.qv"),
)];
