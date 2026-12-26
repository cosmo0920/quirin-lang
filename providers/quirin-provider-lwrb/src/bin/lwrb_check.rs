// SPDX-License-Identifier: Apache-2.0

//! `quirin-lwrb-check`: checker plugin for `quirin-provider-lwrb`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("lwrb-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_lwrb::check::answer,
    ) {
        eprintln!("quirin-lwrb-check: {error}");
        std::process::exit(2);
    }
}
