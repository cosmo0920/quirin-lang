// SPDX-License-Identifier: Apache-2.0

//! `quirin-flb-libco-check`: checker plugin for `quirin-provider-flb-libco`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("flb-libco-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_flb_libco::check::answer,
    ) {
        eprintln!("quirin-flb-libco-check: {error}");
        std::process::exit(2);
    }
}
