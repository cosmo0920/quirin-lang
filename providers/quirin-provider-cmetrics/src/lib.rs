//! Quirin resource-custody and verifier provider plugin for CMetrics.

pub mod check;

pub const NAMESPACE: &str = "cmetrics";
pub const PUBLISHED: &[&str] = &[];

pub const MODULES: &[(&str, &str)] = &[
    (
        "cmetrics/context_lifetime.qv",
        include_str!("../contracts/cmetrics/context_lifetime.qv"),
    ),
    (
        "cmetrics/counter_reset.qv",
        include_str!("../contracts/cmetrics/counter_reset.qv"),
    ),
    (
        "cmetrics/logging.qv",
        include_str!("../contracts/cmetrics/logging.qv"),
    ),
    (
        "cmetrics/map_lifetime.qv",
        include_str!("../contracts/cmetrics/map_lifetime.qv"),
    ),
    (
        "cmetrics/metric_setters.qv",
        include_str!("../contracts/cmetrics/metric_setters.qv"),
    ),
    (
        "cmetrics/metric_values.qv",
        include_str!("../contracts/cmetrics/metric_values.qv"),
    ),
    (
        "cmetrics/mpack_string_out.qv",
        include_str!("../contracts/cmetrics/mpack_string_out.qv"),
    ),
    (
        "cmetrics/mpack_utils.qv",
        include_str!("../contracts/cmetrics/mpack_utils.qv"),
    ),
    (
        "cmetrics/null_deref.qv",
        include_str!("../contracts/cmetrics/null_deref.qv"),
    ),
    (
        "cmetrics/opts_lifetime.qv",
        include_str!("../contracts/cmetrics/opts_lifetime.qv"),
    ),
    (
        "cmetrics/prometheus_remote_write.qv",
        include_str!("../contracts/cmetrics/prometheus_remote_write.qv"),
    ),
    (
        "cmetrics/resource_codec_labels.qv",
        include_str!("../contracts/cmetrics/resource_codec_labels.qv"),
    ),
    (
        "cmetrics/resource_codec_setters.qv",
        include_str!("../contracts/cmetrics/resource_codec_setters.qv"),
    ),
    (
        "cmetrics/resource_map.qv",
        include_str!("../contracts/cmetrics/resource_map.qv"),
    ),
    (
        "cmetrics/resource_metrics.qv",
        include_str!("../contracts/cmetrics/resource_metrics.qv"),
    ),
    (
        "cmetrics/typed_setters.qv",
        include_str!("../contracts/cmetrics/typed_setters.qv"),
    ),
];
