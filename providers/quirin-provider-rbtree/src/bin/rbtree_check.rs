// SPDX-License-Identifier: Apache-2.0

//! `quirin-rbtree-check`: checker plugin for `quirin-provider-rbtree`.

fn main() {
    if let Err(error) = quirin_provider_plugin::checker::run(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("rbtree-check-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        quirin_provider_rbtree::check::answer,
    ) {
        eprintln!("quirin-rbtree-check: {error}");
        std::process::exit(2);
    }
}
