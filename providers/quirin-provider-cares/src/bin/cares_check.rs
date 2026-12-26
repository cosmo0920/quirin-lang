// SPDX-License-Identifier: Apache-2.0

//! `quirin-cares-check`: checker plugin for `quirin-provider-cares`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("cares-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_cares::check::answer,
    ) {
        eprintln!("quirin-cares-check: {error}");
        std::process::exit(2);
    }
}
