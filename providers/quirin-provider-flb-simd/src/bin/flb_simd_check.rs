// SPDX-License-Identifier: Apache-2.0

//! `quirin-flb-simd-check`: checker plugin for `quirin-provider-flb-simd`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("flb-simd-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_flb_simd::check::answer,
    ) {
        eprintln!("quirin-flb-simd-check: {error}");
        std::process::exit(2);
    }
}
