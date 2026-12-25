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

//! CTraces C API resource contracts and checker plugin on quirin-provider-plugin.

pub mod check;

/// The crate's contract-inheritance namespace.
pub const NAMESPACE: &str = "ctraces";

/// The owned modules another contract module may `#include`, sorted. None.
pub const PUBLISHED: &[&str] = &[];

/// Every owned module, logical path to text, sorted.
pub const MODULES: &[(&str, &str)] = &[
    (
        "ctraces/builders_otel.qv",
        include_str!("../contracts/ctraces/builders_otel.qv"),
    ),
    (
        "ctraces/context_lifetime.qv",
        include_str!("../contracts/ctraces/context_lifetime.qv"),
    ),
    (
        "ctraces/ctr_decode_opentelemetry.qv",
        include_str!("../contracts/ctraces/ctr_decode_opentelemetry.qv"),
    ),
    (
        "ctraces/ctr_encode_msgpack.qv",
        include_str!("../contracts/ctraces/ctr_encode_msgpack.qv"),
    ),
    (
        "ctraces/ctr_encode_opentelemetry.qv",
        include_str!("../contracts/ctraces/ctr_encode_opentelemetry.qv"),
    ),
    (
        "ctraces/ctr_encode_text.qv",
        include_str!("../contracts/ctraces/ctr_encode_text.qv"),
    ),
    (
        "ctraces/ctr_id.qv",
        include_str!("../contracts/ctraces/ctr_id.qv"),
    ),
    (
        "ctraces/ctr_random.qv",
        include_str!("../contracts/ctraces/ctr_random.qv"),
    ),
    (
        "ctraces/ctr_resource.qv",
        include_str!("../contracts/ctraces/ctr_resource.qv"),
    ),
    (
        "ctraces/ctr_span.qv",
        include_str!("../contracts/ctraces/ctr_span.qv"),
    ),
    (
        "ctraces/mpack_string_out.qv",
        include_str!("../contracts/ctraces/mpack_string_out.qv"),
    ),
    (
        "ctraces/resource_mpack_core.qv",
        include_str!("../contracts/ctraces/resource_mpack_core.qv"),
    ),
];
