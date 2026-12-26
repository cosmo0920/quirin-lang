// SPDX-License-Identifier: Apache-2.0

//! `quirin-nghttp2-check`: checker plugin for `quirin-provider-nghttp2`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("nghttp2-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_nghttp2::check::answer,
    ) {
        eprintln!("quirin-nghttp2-check: {error}");
        std::process::exit(2);
    }
}
