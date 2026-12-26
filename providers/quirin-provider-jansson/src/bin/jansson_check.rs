// SPDX-License-Identifier: Apache-2.0

//! `quirin-jansson-check`: checker plugin for `quirin-provider-jansson`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("jansson-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_jansson::check::answer,
    ) {
        eprintln!("quirin-jansson-check: {error}");
        std::process::exit(2);
    }
}
