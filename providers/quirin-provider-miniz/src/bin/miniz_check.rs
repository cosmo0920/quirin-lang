// SPDX-License-Identifier: Apache-2.0

//! `quirin-miniz-check`: checker plugin for `quirin-provider-miniz`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("miniz-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_miniz::check::answer,
    ) {
        eprintln!("quirin-miniz-check: {error}");
        std::process::exit(2);
    }
}
