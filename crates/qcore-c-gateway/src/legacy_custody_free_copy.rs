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

//! Card **AG2-UNRESOLVED-ALIAS** (gateway rule 62): the parser's adapter for
//! [`crate::custody_free_copy`]. Asked once per function, after the CFG is
//! built, and only where some `Alias` node copies a source the traversal
//! exemption does not already cover (a literal, a formal, or a name the
//! declaration reader declares neither scalar nor pointer), so a function
//! with no such copy asks Clang for nothing more.

use std::collections::BTreeSet;

use qcore_schemas::contract::{ResourceFunctionContract, ResourceParameterMode};

use super::{LegacyCfg, LegacyInstruction, Parser};
use crate::custody_free_copy::{CustodyFreeCopies, read};

impl Parser<'_> {
    pub(super) fn custody_free_copies(
        &self,
        cfg: &LegacyCfg,
        scalars: &BTreeSet<String>,
        pointers: &BTreeSet<String>,
        own_contract: Option<&ResourceFunctionContract>,
        parameters: &[Option<String>],
    ) -> CustodyFreeCopies {
        let asked = cfg.nodes.iter().any(|node| match &node.instruction {
            LegacyInstruction::Alias { source, .. } => {
                !(scalars.contains(source) || pointers.contains(source))
            }
            _ => false,
        });
        if !asked {
            return CustodyFreeCopies::default();
        }
        let Some(index) = self.typed_positions_index() else {
            return CustodyFreeCopies::default();
        };
        let function = std::sync::Arc::clone(&index.function);
        let enums = std::sync::Arc::clone(&index.enums);
        let contract_carries_custody = |contract: &ResourceFunctionContract, name: &str| {
            parameters.iter().enumerate().any(|(i, param)| {
                param.as_deref() == Some(name)
                    && (contract.parameter_kinds.contains_key(&i)
                        || !matches!(
                            contract.parameters.get(i),
                            None | Some(ResourceParameterMode::Borrowed)
                        ))
            })
        };
        let excluded_scalar_formal = |name: &str| {
            self.protected_formals.contains(name)
                || self.descriptor_names.contains(name)
                || self.in_place_names.contains(name)
                || own_contract.is_some_and(|contract| contract_carries_custody(contract, name))
                || self
                    .contracts
                    .relational_contract(&self.typed_path_function)
                    .is_some_and(|rel| {
                        rel.classes
                            .iter()
                            .any(|class| contract_carries_custody(&class.contract, name))
                    })
        };
        read(
            &function,
            self.contracts,
            &|name| self.position_pointer_root(name),
            &|name| self.position_never_bound(name),
            &|node| enums.is_enum(node),
            &excluded_scalar_formal,
        )
    }
}
