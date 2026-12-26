// SPDX-License-Identifier: Apache-2.0

//! `quirin-avro-check`: checker plugin for `quirin-provider-avro`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("avro-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_avro::check::answer,
    ) {
        eprintln!("quirin-avro-check: {error}");
        std::process::exit(2);
    }
}
