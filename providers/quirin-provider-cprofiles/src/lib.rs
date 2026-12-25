// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! CProfiles C API resource contracts and their checker plugin, a user crate
//! on the `quirin-provider-plugin` SDK.

pub mod check;

/// The crate's contract-inheritance namespace.
pub const NAMESPACE: &str = "cprofiles";

/// The owned modules another contract module may `#include`, sorted. None.
pub const PUBLISHED: &[&str] = &[];

/// Every owned module, logical path to text, sorted.
pub const MODULES: &[(&str, &str)] = &[
    (
        "cprofiles/cmt_decode_opentelemetry.qv",
        include_str!("../contracts/cprofiles/cmt_decode_opentelemetry.qv"),
    ),
    (
        "cprofiles/cmt_variant_utils.qv",
        include_str!("../contracts/cprofiles/cmt_variant_utils.qv"),
    ),
    (
        "cprofiles/cprof_decode_msgpack.qv",
        include_str!("../contracts/cprofiles/cprof_decode_msgpack.qv"),
    ),
    (
        "cprofiles/cprof_decode_opentelemetry.qv",
        include_str!("../contracts/cprofiles/cprof_decode_opentelemetry.qv"),
    ),
    (
        "cprofiles/cprof_encode_msgpack.qv",
        include_str!("../contracts/cprofiles/cprof_encode_msgpack.qv"),
    ),
    (
        "cprofiles/cprof_encode_opentelemetry.qv",
        include_str!("../contracts/cprofiles/cprof_encode_opentelemetry.qv"),
    ),
    (
        "cprofiles/cprof_encode_text.qv",
        include_str!("../contracts/cprofiles/cprof_encode_text.qv"),
    ),
    (
        "cprofiles/cprof_instrumentation_scope.qv",
        include_str!("../contracts/cprofiles/cprof_instrumentation_scope.qv"),
    ),
    (
        "cprofiles/cprof_line.qv",
        include_str!("../contracts/cprofiles/cprof_line.qv"),
    ),
    (
        "cprofiles/cprof_mapping.qv",
        include_str!("../contracts/cprofiles/cprof_mapping.qv"),
    ),
    (
        "cprofiles/cprof_mpack_utils.qv",
        include_str!("../contracts/cprofiles/cprof_mpack_utils.qv"),
    ),
    (
        "cprofiles/cprof_profile.qv",
        include_str!("../contracts/cprofiles/cprof_profile.qv"),
    ),
    (
        "cprofiles/cprof_resource.qv",
        include_str!("../contracts/cprofiles/cprof_resource.qv"),
    ),
    (
        "cprofiles/cprof_resource_profiles.qv",
        include_str!("../contracts/cprofiles/cprof_resource_profiles.qv"),
    ),
    (
        "cprofiles/cprof_sample.qv",
        include_str!("../contracts/cprofiles/cprof_sample.qv"),
    ),
    (
        "cprofiles/cprofiles.qv",
        include_str!("../contracts/cprofiles/cprofiles.qv"),
    ),
];
