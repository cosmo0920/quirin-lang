// SPDX-License-Identifier: Apache-2.0

//! Quirin resource-custody and verifier provider plugin for c-ares (`lib/c-ares-1.34.9`).

pub mod check;

pub const NAMESPACE: &str = "cares";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[
    (
        "cares/channel.qv",
        include_str!("../contracts/cares/channel.qv"),
    ),
    (
        "cares/dns_parse_map.qv",
        include_str!("../contracts/cares/dns_parse_map.qv"),
    ),
    (
        "cares/dns_record.qv",
        include_str!("../contracts/cares/dns_record.qv"),
    ),
    (
        "cares/dns_rr_fields.qv",
        include_str!("../contracts/cares/dns_rr_fields.qv"),
    ),
    ("cares/dsa.qv", include_str!("../contracts/cares/dsa.qv")),
    (
        "cares/getaddrinfo.qv",
        include_str!("../contracts/cares/getaddrinfo.qv"),
    ),
    (
        "cares/legacy_util.qv",
        include_str!("../contracts/cares/legacy_util.qv"),
    ),
    (
        "cares/options.qv",
        include_str!("../contracts/cares/options.qv"),
    ),
    (
        "cares/query_search.qv",
        include_str!("../contracts/cares/query_search.qv"),
    ),
    (
        "cares/str_buf.qv",
        include_str!("../contracts/cares/str_buf.qv"),
    ),
];
