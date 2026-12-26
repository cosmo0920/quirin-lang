// SPDX-License-Identifier: Apache-2.0

//! `quirin-zstd-check`: checker plugin for `quirin-provider-zstd`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("zstd-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_zstd::check::answer,
    ) {
        eprintln!("quirin-zstd-check: {error}");
        std::process::exit(2);
    }
}
