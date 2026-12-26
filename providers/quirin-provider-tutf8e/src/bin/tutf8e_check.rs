// SPDX-License-Identifier: Apache-2.0

//! `quirin-tutf8e-check`: checker plugin for `quirin-provider-tutf8e`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("tutf8e-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_tutf8e::check::answer,
    ) {
        eprintln!("quirin-tutf8e-check: {error}");
        std::process::exit(2);
    }
}
