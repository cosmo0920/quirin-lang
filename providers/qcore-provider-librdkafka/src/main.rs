// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use quirin_provider_shared::runtime;

/// The crate's contract-inheritance namespace (card
/// CONTRACT-INHERIT-QCORE-PROVIDER-NAMING, the user's option B): the package
/// name without `qcore-provider-`, `-` read as `_`. A parent this crate owns
/// is written `librdkafka::NAME`.
/// Recorded here in the one spelling `providers/contracts.py` reads,
/// checked against the derivation rule by this crate's tests, and carried
/// into `providers/contract-load-path.json`, where the load path checks it
/// again. The executable never reads it: it is data for the load path.
#[allow(dead_code)]
pub const NAMESPACE: &str = "librdkafka";

/// The owned modules another contract module may `#include`, sorted: a
/// subset of the logical paths under `contracts/`. None; publishing a
/// module is a deliberate, reviewed act.
#[allow(dead_code)]
pub const PUBLISHED: &[&str] = &[];

fn main() {
    // The markers make the compiled-in template one contiguous, locatable blob
    // in the executable, so a host can bind an installed manifest's declarations
    // to it without executing this program.
    if let Err(error) = runtime::run_with_contracts(
        concat!(
            "<<<qcore.provider-template.v1:begin>>>\n",
            include_str!("../provider-template.json"),
            "<<<qcore.provider-template.v1:end>>>"
        ),
        concat!(
            "<<<qcore.provider-contracts.v1:begin>>>\n",
            include_str!("../contracts.json"),
            "<<<qcore.provider-contracts.v1:end>>>"
        ),
    ) {
        eprintln!("provider: {error}");
        std::process::exit(2);
    }
}

#[cfg(test)]
#[path = "../../../tests/support/tracked_files.rs"]
mod tracked_files;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every owned module under `contracts/`, as `(logical path, text)`.
    fn contract_tree() -> Vec<(String, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts");
        let mut on_disk = Vec::new();
        // Card W45-TEST-HYGIENE: the tracked contract tree only; an
        // untracked or ignored file under `contracts/` is not a module.
        for path in super::tracked_files::tracked_files(&root) {
            assert!(!path.is_symlink(), "symbolic link: {}", path.display());
            let name = path.strip_prefix(&root).unwrap().to_str().unwrap();
            on_disk.push((
                name.replace('\\', "/"),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
        on_disk.sort();
        on_disk
    }

    /// Card CONTRACT-INHERIT-QCORE-PROVIDER-NAMING: the recorded namespace is
    /// the one the load path derives from the package name, and every
    /// published module is an owned one, listed once, in order.
    #[test]
    fn namespace_is_derived_and_published_modules_are_owned() {
        let derived = env!("CARGO_PKG_NAME")
            .strip_prefix("qcore-provider-")
            .expect("an executable contract crate is named qcore-provider-NAME")
            .replace('-', "_");
        assert_eq!(NAMESPACE, derived);
        assert!(PUBLISHED.windows(2).all(|pair| pair[0] < pair[1]));
        let owned = contract_tree();
        for module in PUBLISHED {
            assert!(owned.iter().any(|(name, _)| name == module), "{module}");
        }
    }

    /// Card CONTRACT-INHERIT-QCORE-PROVIDER-NAMING: every `#include` this
    /// crate's contracts write names a module the libc crate publishes (the
    /// load path would refuse anything else with `QI004`/`QI005`), through the
    /// declared Cargo edge this test links, so the edge is load-bearing and
    /// not decorative.
    #[test]
    fn every_include_names_a_published_libc_module() {
        let mut includes = 0;
        for (name, text) in contract_tree() {
            for line in text.lines() {
                let line = line.split("//").next().unwrap().trim();
                if !line.starts_with('#') {
                    continue;
                }
                let target = line
                    .strip_prefix("#include \"")
                    .and_then(|rest| rest.strip_suffix("\";"))
                    .unwrap_or_else(|| panic!("{name}: malformed directive `{line}`"));
                let (krate, module) = target.split_once(':').unwrap();
                assert_eq!(krate, "quirin-provider-libc", "{name}: {target}");
                assert!(
                    quirin_provider_libc::PUBLISHED.contains(&module),
                    "{name}: {target} is not published"
                );
                assert!(quirin_provider_libc::contract(module).is_some());
                includes += 1;
            }
        }
        assert!(includes > 0, "no contract includes a libc module");
    }

    /// Card SP2-SYMBOLIC-LIBRDKAFKA-PREMISES (contract specification
    /// C04.18.9): every premise of this crate states a formula, never a
    /// sentence. The crate has no checker plugin (checkers are a user-crate
    /// load hook), so its own test refuses a premise whose statement is a
    /// string, the test `quirin-provider-openssl`'s checker applies at load
    /// (`check::prose_premise`). Line comments are dropped first, so a clause
    /// quoted in a comment is not a clause. The census was the card's 220;
    /// RK-TOPIC-PARTITION-LIST-CONSTRUCTORS (integrate/r57) adds one, the
    /// `rk_plugin_callback_closure` premise of
    /// `rd_kafka_topic_partition_destroy`: 221. R133-58 adds two, the
    /// `rk_plugin_callback_closure` premises of `rd_kafka_conf_destroy` and
    /// `rd_kafka_poll` (`conf_poll_topic.qv`): 223. FQ-15 adds one, the
    /// `rk_plugin_callback_closure` premise of the unit-test condition callee
    /// `ut_ack_get_type` (`topic_partition_constructors.qv`): 224. FQ-16 adds
    /// one, the `rk_plugin_callback_closure` premise of
    /// `rd_kafka_op_err_destroy` (`client.qv`): 225.
    #[test]
    fn every_premise_is_a_formula() {
        let mut premises = 0;
        for (name, text) in contract_tree() {
            let stripped = text
                .lines()
                .map(|line| line.split("//").next().unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\n");
            let mut rest = stripped.as_str();
            while let Some(at) = rest.find("resource_premise(") {
                let clause = &rest[at + "resource_premise(".len()..];
                let (premise, statement) = clause
                    .split_once(',')
                    .unwrap_or_else(|| panic!("{name}: malformed premise"));
                assert!(
                    !statement.trim_start().starts_with('"'),
                    "{name}: premise `{premise}` is stated in prose; a premise of this crate \
                     is a formula (C04.18.9)"
                );
                premises += 1;
                rest = clause;
            }
        }
        assert_eq!(premises, 225);
    }
}
