// SPDX-License-Identifier: Apache-2.0

//! `quirin-libbacktrace-check`: checker plugin for `quirin-provider-libbacktrace`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("libbacktrace-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_libbacktrace::check::answer,
    ) {
        eprintln!("quirin-libbacktrace-check: {error}");
        std::process::exit(2);
    }
}
