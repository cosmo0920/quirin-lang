// SPDX-License-Identifier: Apache-2.0

//! `quirin-snappy-check`: checker plugin for `quirin-provider-snappy`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("snappy-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_snappy::check::answer,
    ) {
        eprintln!("quirin-snappy-check: {error}");
        std::process::exit(2);
    }
}
