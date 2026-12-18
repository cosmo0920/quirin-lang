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

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use qcore_core::ast::{AxisDecl, Declaration, DimensionRef, Program};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StaticEnvironment {
    pub dimensions: BTreeSet<String>,
    pub axes: BTreeMap<String, AxisDecl>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CheckError {
    DuplicateDimension(String),
    DuplicateAxis(String),
    UnknownDimension(String),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateDimension(name) => write!(f, "duplicate dimension `{name}`"),
            Self::DuplicateAxis(name) => write!(f, "duplicate quant axis `{name}`"),
            Self::UnknownDimension(name) => write!(f, "unknown dimension `{name}`"),
        }
    }
}

impl std::error::Error for CheckError {}

impl StaticEnvironment {
    pub fn check(program: &Program) -> Result<Self, CheckError> {
        Self::check_located(program).map_err(|(error, _)| error)
    }

    /// Identical validation to [`StaticEnvironment::check`], additionally
    /// reporting the index in `program.declarations` of the declaration that
    /// produced the failure. Callers that reconstructed `program` from source
    /// slices use that index to attribute the diagnostic to the offending
    /// declaration's original span instead of a degenerate `0..0` span. The
    /// accepted/rejected set and the returned environment are unchanged.
    ///
    /// The reported failure is the first element of
    /// [`StaticEnvironment::check_all`]'s collected list.
    pub fn check_located(program: &Program) -> Result<Self, (CheckError, usize)> {
        Self::check_all(program).map_err(|mut errors| errors.swap_remove(0))
    }

    /// Card `CONF-04` (V04-F3): the same validation as
    /// [`StaticEnvironment::check_located`], but every invalid declaration is
    /// reported, each with its own declaration index, instead of only the
    /// first. The result is `Ok` exactly when `check_located` is `Ok`, with the
    /// identical environment, and a non-empty error list's first element is
    /// exactly `check_located`'s error: the accepted set does not move.
    ///
    /// Order: every `DuplicateDimension` in declaration order, then the axis
    /// declarations in order. An axis reports `UnknownDimension` when its
    /// named dimension is not declared anywhere, and `DuplicateAxis` when an
    /// earlier axis declaration (valid or not) has the same name; one axis may
    /// report both, unknown dimension first.
    pub fn check_all(program: &Program) -> Result<Self, Vec<(CheckError, usize)>> {
        let mut environment = Self::default();
        let mut errors = Vec::new();

        // Name collection is deliberately separate from validation so named
        // dimensions can be referenced before their declaration.
        for (index, declaration) in program.declarations.iter().enumerate() {
            if let Declaration::Dimension(decl) = declaration
                && !environment.dimensions.insert(decl.name.clone())
            {
                errors.push((CheckError::DuplicateDimension(decl.name.clone()), index));
            }
        }
        for (index, declaration) in program.declarations.iter().enumerate() {
            if let Declaration::Axis(decl) = declaration {
                if let DimensionRef::Named(name) = &decl.dimension
                    && !environment.dimensions.contains(name)
                {
                    errors.push((CheckError::UnknownDimension(name.clone()), index));
                }
                if environment.axes.contains_key(&decl.name) {
                    errors.push((CheckError::DuplicateAxis(decl.name.clone()), index));
                } else {
                    environment.axes.insert(decl.name.clone(), decl.clone());
                }
            }
        }
        if errors.is_empty() {
            Ok(environment)
        } else {
            Err(errors)
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/check.rs"]
mod tests;
