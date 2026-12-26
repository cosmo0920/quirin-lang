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

//! Card CMP3 (`CROSS-MODULE-POINTER-LINK`): opt-in, fail-closed, closed-world
//! cross-module pointer place linker.
//!
//! First slice per `docs/plans/fragment-linking/README.md`: a record-field
//! pointer place linked over a closed set of translation units with exactly
//! one storing owner unit and exactly one releasing unit, no escapes, no open
//! unit summaries, no unsynchronized multi-thread access, and no runtime
//! plugins (`dlopen` / shared objects) that can name the place.
//!
//! ## Hard invariants
//! - **Opt-in and byte-identical when off:** when [`PointerLinkConfig::enabled`]
//!   is `false`, [`link_pointer_places`] returns an empty map immediately.
//! - **Fail-closed:** any missing unit from `closed_units`, any runtime plugin
//!   presence, any open summary, any escape, any unsynchronized multi-thread
//!   use, or any count of storing/releasing units other than `1` yields
//!   [`PointerPlaceLinkVerdict::Unknown`] with a structured
//!   [`PointerLinkRefusal`].
//! - **No `Unsafe` variant:** cross-unit accusations remain `Unknown` (e.g.
//!   [`PointerLinkRefusal::CrossUnitAccusationUnproved`]) until one path and
//!   one object are shown.
//!
//! ## Bridging from `cross_module_use_summary` (Card CMP2)
//! [`PlaceUnitSummaryInput`] is intentionally self-contained so this module
//! can be compiled and tested independently while CMP2 is developed in
//! parallel. It maps 1:1 from `cross_module_use_summary::PlaceUseSummary`:
//!
//! ```ignore
//! fn from_place_use_summary(
//!     summary: &crate::cross_module_use_summary::PlaceUseSummary,
//! ) -> crate::cross_module_pointer_link::PlaceUnitSummaryInput {
//!     match summary {
//!         crate::cross_module_use_summary::PlaceUseSummary::Closed {
//!             stores,
//!             reads,
//!             borrows,
//!             releases,
//!             escapes,
//!             unsynchronized_threads,
//!         } => crate::cross_module_pointer_link::PlaceUnitSummaryInput::Closed {
//!             stores: *stores,
//!             reads: *reads,
//!             borrows: *borrows,
//!             releases: *releases,
//!             escapes: *escapes,
//!             unsynchronized_threads: *unsynchronized_threads,
//!         },
//!         crate::cross_module_use_summary::PlaceUseSummary::Open { causes } => {
//!             crate::cross_module_pointer_link::PlaceUnitSummaryInput::Open {
//!                 causes: causes.clone(),
//!             }
//!         }
//!     }
//! }
//! ```

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Opt-in configuration for closed-world cross-module pointer place linking.
///
/// Defaults to disabled (`enabled == false`), preserving byte-identical output
/// on all existing routes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerLinkConfig {
    /// Master opt-in switch. When `false`, [`link_pointer_places`] performs no
    /// linking and returns an empty map.
    pub enabled: bool,
    /// Whether dynamically loaded plugins (`dlopen` / external shared objects)
    /// may be present in the target and could name or mutate a pointer place
    /// outside `closed_units`.
    pub runtime_plugins_present: bool,
    /// The declared closed set of translation unit identifiers that must all
    /// be accounted for in `per_unit` before any place can be discharged.
    pub closed_units: BTreeSet<String>,
}

/// Per-unit summary of how a single translation unit uses one pointer place.
///
/// Mirrors `cross_module_use_summary::PlaceUseSummary` 1:1 (see module docs
/// for the bridging helper).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaceUnitSummaryInput {
    /// Every access to the place in this translation unit was classified.
    Closed {
        /// Number of ownership-storing writes into the place.
        stores: usize,
        /// Number of non-owning reads from the place.
        reads: usize,
        /// Number of non-owning borrows derived from the place.
        borrows: usize,
        /// Number of releasing/freeing operations consuming the place.
        releases: usize,
        /// Number of escapes (address-taken, cast, opaque call, etc.).
        escapes: usize,
        /// Whether this unit accesses the place across unsynchronized threads.
        unsynchronized_threads: bool,
    },
    /// At least one access in this translation unit could not be closed
    /// (for example: union/bit-field overlay, record cast, unread write, or
    /// unsupported indirect call).
    Open {
        /// Deterministic reasons why this unit's summary is open.
        causes: Vec<String>,
    },
}

/// Structured fail-closed refusal reason for a pointer place link verdict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointerLinkRefusal {
    /// Opt-in pointer linking is disabled.
    OptInDisabled,
    /// A runtime plugin (`dlopen` / shared object) can name the place outside
    /// the closed set of translation units.
    RuntimePluginCanNamePlace,
    /// One or more translation units declared in `closed_units` are missing
    /// from the supplied `per_unit` summaries.
    MissingUnitInClosedSet { missing_units: Vec<String> },
    /// At least one translation unit has an `Open` summary for this place.
    OpenUnitSummary { unit: String, causes: Vec<String> },
    /// No translation unit in the closed set stores an owning pointer into
    /// this place.
    NoStoringOwner,
    /// Two or more translation units store into this place (outside the
    /// single-owner first slice).
    MultipleStoringOwners { units: Vec<String> },
    /// No translation unit in the closed set releases this place.
    NoReleasingUnit,
    /// Two or more translation units release this place (outside the
    /// single-releaser first slice).
    MultipleReleasingUnits { units: Vec<String> },
    /// One or more translation units allow the pointer place to escape.
    PlaceEscapes { units: Vec<String> },
    /// One or more translation units access the place on multiple threads
    /// without proven synchronization (stays with race and mutex checks).
    UnsynchronizedMultiThread { units: Vec<String> },
    /// A potential cross-unit violation was flagged, but one concrete path and
    /// one concrete object have not been shown; stays `Unknown`, never
    /// `Unsafe`.
    CrossUnitAccusationUnproved { detail: String },
}

/// Outcome of linking one pointer place across the closed set of translation
/// units.
///
/// Strictly has NO `Unsafe` variant: cross-unit accusations remain `Unknown`
/// until one path and one object are shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointerPlaceLinkVerdict {
    /// First slice discharged: over the verified closed set of units, the
    /// place has no open summaries, no escapes, no unsynchronized multi-thread
    /// access, no runtime plugins, exactly one storing owner unit, and exactly
    /// one releasing unit.
    DischargedSingleOwnerSingleReleaser {
        place_key: String,
        owner_unit: String,
        releaser_unit: String,
    },
    /// Fail-closed refusal with a structured reason.
    Unknown {
        place_key: String,
        reason: PointerLinkRefusal,
    },
}

impl PointerPlaceLinkVerdict {
    /// Returns the place key this verdict describes.
    pub fn place_key(&self) -> &str {
        match self {
            Self::DischargedSingleOwnerSingleReleaser { place_key, .. }
            | Self::Unknown { place_key, .. } => place_key,
        }
    }

    /// Returns `true` only when the place is discharged.
    pub fn is_discharged(&self) -> bool {
        matches!(self, Self::DischargedSingleOwnerSingleReleaser { .. })
    }

    /// Returns `true` when the verdict is fail-closed `Unknown`.
    pub fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown { .. })
    }

    /// Returns the refusal reason if this verdict is `Unknown`.
    pub fn refusal(&self) -> Option<&PointerLinkRefusal> {
        match self {
            Self::DischargedSingleOwnerSingleReleaser { .. } => None,
            Self::Unknown { reason, .. } => Some(reason),
        }
    }
}

/// Link pointer places over a closed set of translation units.
///
/// - When `!config.enabled`, returns an empty [`BTreeMap`] immediately so all
///   existing routes remain byte-identical when the feature is off.
/// - Otherwise, evaluates every `place_key` named in any unit of `per_unit`
///   deterministically (lexicographical order via `BTreeMap`/`BTreeSet`) and
///   returns either [`PointerPlaceLinkVerdict::DischargedSingleOwnerSingleReleaser`]
///   or [`PointerPlaceLinkVerdict::Unknown`].
pub fn link_pointer_places(
    config: &PointerLinkConfig,
    per_unit: &BTreeMap<String, BTreeMap<String, PlaceUnitSummaryInput>>,
) -> BTreeMap<String, PointerPlaceLinkVerdict> {
    if !config.enabled {
        return BTreeMap::new();
    }

    let mut all_places: BTreeSet<String> = BTreeSet::new();
    for unit_places in per_unit.values() {
        for place_key in unit_places.keys() {
            all_places.insert(place_key.clone());
        }
    }

    let missing_units: Vec<String> = config
        .closed_units
        .iter()
        .filter(|unit| !per_unit.contains_key(unit.as_str()))
        .cloned()
        .collect();

    let mut verdicts = BTreeMap::new();
    for place_key in all_places {
        let verdict = evaluate_place(config, per_unit, &missing_units, &place_key);
        verdicts.insert(place_key, verdict);
    }
    verdicts
}

fn evaluate_place(
    config: &PointerLinkConfig,
    per_unit: &BTreeMap<String, BTreeMap<String, PlaceUnitSummaryInput>>,
    missing_units: &[String],
    place_key: &str,
) -> PointerPlaceLinkVerdict {
    if config.runtime_plugins_present {
        return PointerPlaceLinkVerdict::Unknown {
            place_key: place_key.to_owned(),
            reason: PointerLinkRefusal::RuntimePluginCanNamePlace,
        };
    }

    if !missing_units.is_empty() {
        return PointerPlaceLinkVerdict::Unknown {
            place_key: place_key.to_owned(),
            reason: PointerLinkRefusal::MissingUnitInClosedSet {
                missing_units: missing_units.to_vec(),
            },
        };
    }

    let mut unsynchronized_units: Vec<String> = Vec::new();
    let mut escaping_units: Vec<String> = Vec::new();
    let mut storing_units: Vec<String> = Vec::new();
    let mut releasing_units: Vec<String> = Vec::new();

    for (unit, unit_places) in per_unit {
        let Some(summary) = unit_places.get(place_key) else {
            continue;
        };
        match summary {
            PlaceUnitSummaryInput::Open { causes } => {
                return PointerPlaceLinkVerdict::Unknown {
                    place_key: place_key.to_owned(),
                    reason: PointerLinkRefusal::OpenUnitSummary {
                        unit: unit.clone(),
                        causes: causes.clone(),
                    },
                };
            }
            PlaceUnitSummaryInput::Closed {
                stores,
                reads: _,
                borrows: _,
                releases,
                escapes,
                unsynchronized_threads,
            } => {
                if *unsynchronized_threads {
                    unsynchronized_units.push(unit.clone());
                }
                if *escapes > 0 {
                    escaping_units.push(unit.clone());
                }
                if *stores > 0 {
                    storing_units.push(unit.clone());
                }
                if *releases > 0 {
                    releasing_units.push(unit.clone());
                }
            }
        }
    }

    if !unsynchronized_units.is_empty() {
        return PointerPlaceLinkVerdict::Unknown {
            place_key: place_key.to_owned(),
            reason: PointerLinkRefusal::UnsynchronizedMultiThread {
                units: unsynchronized_units,
            },
        };
    }

    if !escaping_units.is_empty() {
        return PointerPlaceLinkVerdict::Unknown {
            place_key: place_key.to_owned(),
            reason: PointerLinkRefusal::PlaceEscapes {
                units: escaping_units,
            },
        };
    }

    if storing_units.is_empty() {
        return PointerPlaceLinkVerdict::Unknown {
            place_key: place_key.to_owned(),
            reason: PointerLinkRefusal::NoStoringOwner,
        };
    }

    if storing_units.len() > 1 {
        return PointerPlaceLinkVerdict::Unknown {
            place_key: place_key.to_owned(),
            reason: PointerLinkRefusal::MultipleStoringOwners {
                units: storing_units,
            },
        };
    }

    if releasing_units.is_empty() {
        return PointerPlaceLinkVerdict::Unknown {
            place_key: place_key.to_owned(),
            reason: PointerLinkRefusal::NoReleasingUnit,
        };
    }

    if releasing_units.len() > 1 {
        return PointerPlaceLinkVerdict::Unknown {
            place_key: place_key.to_owned(),
            reason: PointerLinkRefusal::MultipleReleasingUnits {
                units: releasing_units,
            },
        };
    }

    PointerPlaceLinkVerdict::DischargedSingleOwnerSingleReleaser {
        place_key: place_key.to_owned(),
        owner_unit: storing_units.remove(0),
        releaser_unit: releasing_units.remove(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn closed(
        stores: usize,
        reads: usize,
        borrows: usize,
        releases: usize,
        escapes: usize,
        unsynchronized_threads: bool,
    ) -> PlaceUnitSummaryInput {
        PlaceUnitSummaryInput::Closed {
            stores,
            reads,
            borrows,
            releases,
            escapes,
            unsynchronized_threads,
        }
    }

    fn enabled_config(units: &[&str]) -> PointerLinkConfig {
        PointerLinkConfig {
            enabled: true,
            runtime_plugins_present: false,
            closed_units: units.iter().map(|u| (*u).to_owned()).collect(),
        }
    }

    fn unit_map(
        entries: &[(&str, &[(&str, PlaceUnitSummaryInput)])],
    ) -> BTreeMap<String, BTreeMap<String, PlaceUnitSummaryInput>> {
        let mut out = BTreeMap::new();
        for (unit, places) in entries {
            let mut inner = BTreeMap::new();
            for (place, summary) in *places {
                inner.insert((*place).to_owned(), summary.clone());
            }
            out.insert((*unit).to_owned(), inner);
        }
        out
    }

    #[test]
    fn discharges_single_owner_single_releaser_with_reader_and_borrower() {
        let place = "struct flb_ctx::buf";
        let config = enabled_config(&["owner.c", "releaser.c", "reader.c", "unrelated.c"]);
        let per_unit = unit_map(&[
            ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("releaser.c", &[(place, closed(0, 1, 0, 1, 0, false))]),
            ("reader.c", &[(place, closed(0, 4, 2, 0, 0, false))]),
            ("unrelated.c", &[]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(verdicts.len(), 1);
        let verdict = &verdicts[place];
        assert!(verdict.is_discharged());
        assert!(!verdict.is_unknown());
        assert_eq!(verdict.refusal(), None);
        assert_eq!(verdict.place_key(), place);
        assert_eq!(
            verdict,
            &PointerPlaceLinkVerdict::DischargedSingleOwnerSingleReleaser {
                place_key: place.to_owned(),
                owner_unit: "owner.c".to_owned(),
                releaser_unit: "releaser.c".to_owned(),
            }
        );
    }

    #[test]
    fn discharges_when_owner_and_releaser_are_same_unit() {
        let place = "struct flb_task::payload";
        let config = enabled_config(&["lifecycle.c", "observer.c"]);
        let per_unit = unit_map(&[
            ("lifecycle.c", &[(place, closed(2, 1, 0, 1, 0, false))]),
            ("observer.c", &[(place, closed(0, 3, 1, 0, 0, false))]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::DischargedSingleOwnerSingleReleaser {
                place_key: place.to_owned(),
                owner_unit: "lifecycle.c".to_owned(),
                releaser_unit: "lifecycle.c".to_owned(),
            }
        );
    }

    #[test]
    fn disabled_opt_in_returns_empty_map() {
        let place = "struct flb_ctx::buf";
        let mut config = enabled_config(&["owner.c", "releaser.c"]);
        config.enabled = false;
        let per_unit = unit_map(&[
            ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
        ]);

        assert!(link_pointer_places(&config, &per_unit).is_empty());
        assert!(link_pointer_places(&PointerLinkConfig::default(), &per_unit).is_empty());
    }

    #[test]
    fn runtime_plugins_present_refuses_place() {
        let place = "struct flb_ctx::buf";
        let mut config = enabled_config(&["owner.c", "releaser.c"]);
        config.runtime_plugins_present = true;
        let per_unit = unit_map(&[
            ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place.to_owned(),
                reason: PointerLinkRefusal::RuntimePluginCanNamePlace,
            }
        );
    }

    #[test]
    fn missing_unit_in_closed_set_refuses_place() {
        let place = "struct flb_ctx::buf";
        let config = enabled_config(&["owner.c", "releaser.c", "z_missing.c", "a_missing.c"]);
        let per_unit = unit_map(&[
            ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place.to_owned(),
                reason: PointerLinkRefusal::MissingUnitInClosedSet {
                    missing_units: vec!["a_missing.c".to_owned(), "z_missing.c".to_owned()],
                },
            }
        );
    }

    #[test]
    fn open_unit_summary_refuses_place() {
        let place = "struct flb_ctx::buf";
        let config = enabled_config(&["owner.c", "releaser.c", "plugin_cast.c"]);
        let per_unit = unit_map(&[
            ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
            (
                "plugin_cast.c",
                &[(
                    place,
                    PlaceUnitSummaryInput::Open {
                        causes: vec!["record_cast".to_owned(), "unread_write".to_owned()],
                    },
                )],
            ),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place.to_owned(),
                reason: PointerLinkRefusal::OpenUnitSummary {
                    unit: "plugin_cast.c".to_owned(),
                    causes: vec!["record_cast".to_owned(), "unread_write".to_owned()],
                },
            }
        );
    }

    #[test]
    fn open_summary_is_scoped_per_place() {
        let place_open = "struct flb_ctx::open_ptr";
        let place_clean = "struct flb_ctx::clean_ptr";
        let config = enabled_config(&["owner.c", "releaser.c"]);
        let per_unit = unit_map(&[
            (
                "owner.c",
                &[
                    (place_open, closed(1, 0, 0, 0, 0, false)),
                    (place_clean, closed(1, 0, 0, 0, 0, false)),
                ],
            ),
            (
                "releaser.c",
                &[
                    (
                        place_open,
                        PlaceUnitSummaryInput::Open {
                            causes: vec!["union_overlay".to_owned()],
                        },
                    ),
                    (place_clean, closed(0, 0, 0, 1, 0, false)),
                ],
            ),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place_open],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place_open.to_owned(),
                reason: PointerLinkRefusal::OpenUnitSummary {
                    unit: "releaser.c".to_owned(),
                    causes: vec!["union_overlay".to_owned()],
                },
            }
        );
        assert_eq!(
            verdicts[place_clean],
            PointerPlaceLinkVerdict::DischargedSingleOwnerSingleReleaser {
                place_key: place_clean.to_owned(),
                owner_unit: "owner.c".to_owned(),
                releaser_unit: "releaser.c".to_owned(),
            }
        );
    }

    #[test]
    fn zero_storing_owners_refuses_place() {
        let place = "struct flb_ctx::buf";
        let config = enabled_config(&["reader.c", "releaser.c"]);
        let per_unit = unit_map(&[
            ("reader.c", &[(place, closed(0, 2, 0, 0, 0, false))]),
            ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place.to_owned(),
                reason: PointerLinkRefusal::NoStoringOwner,
            }
        );
    }

    #[test]
    fn multiple_storing_owners_refuses_place() {
        let place = "struct flb_ctx::buf";
        let config = enabled_config(&["owner_a.c", "owner_b.c", "releaser.c"]);
        let per_unit = unit_map(&[
            ("owner_a.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("owner_b.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place.to_owned(),
                reason: PointerLinkRefusal::MultipleStoringOwners {
                    units: vec!["owner_a.c".to_owned(), "owner_b.c".to_owned()],
                },
            }
        );
    }

    #[test]
    fn zero_releasing_units_refuses_place() {
        let place = "struct flb_ctx::buf";
        let config = enabled_config(&["owner.c", "reader.c"]);
        let per_unit = unit_map(&[
            ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("reader.c", &[(place, closed(0, 2, 1, 0, 0, false))]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place.to_owned(),
                reason: PointerLinkRefusal::NoReleasingUnit,
            }
        );
    }

    #[test]
    fn multiple_releasing_units_refuses_place() {
        let place = "struct flb_ctx::buf";
        let config = enabled_config(&["owner.c", "releaser_a.c", "releaser_b.c"]);
        let per_unit = unit_map(&[
            ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("releaser_a.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
            ("releaser_b.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place.to_owned(),
                reason: PointerLinkRefusal::MultipleReleasingUnits {
                    units: vec!["releaser_a.c".to_owned(), "releaser_b.c".to_owned()],
                },
            }
        );
    }

    #[test]
    fn escape_in_any_unit_refuses_place() {
        let place = "struct flb_ctx::buf";
        let config = enabled_config(&["owner.c", "releaser.c", "escaper.c"]);
        let per_unit = unit_map(&[
            ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
            ("escaper.c", &[(place, closed(0, 1, 0, 0, 1, false))]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place.to_owned(),
                reason: PointerLinkRefusal::PlaceEscapes {
                    units: vec!["escaper.c".to_owned()],
                },
            }
        );
    }

    #[test]
    fn unsynchronized_multithread_refuses_place() {
        let place = "struct flb_ctx::buf";
        let config = enabled_config(&["owner.c", "releaser.c", "worker.c"]);
        let per_unit = unit_map(&[
            ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
            ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
            ("worker.c", &[(place, closed(0, 1, 0, 0, 0, true))]),
        ]);

        let verdicts = link_pointer_places(&config, &per_unit);
        assert_eq!(
            verdicts[place],
            PointerPlaceLinkVerdict::Unknown {
                place_key: place.to_owned(),
                reason: PointerLinkRefusal::UnsynchronizedMultiThread {
                    units: vec!["worker.c".to_owned()],
                },
            }
        );
    }

    #[test]
    fn refusal_precedence_is_deterministic() {
        let place = "struct flb_ctx::buf";

        // 1. RuntimePluginCanNamePlace beats MissingUnitInClosedSet & Open.
        let mut config = enabled_config(&["owner.c", "missing.c"]);
        config.runtime_plugins_present = true;
        let per_unit = unit_map(&[(
            "owner.c",
            &[(
                place,
                PlaceUnitSummaryInput::Open {
                    causes: vec!["opaque".to_owned()],
                },
            )],
        )]);
        assert_eq!(
            link_pointer_places(&config, &per_unit)[place].refusal(),
            Some(&PointerLinkRefusal::RuntimePluginCanNamePlace)
        );

        // 2. MissingUnitInClosedSet beats Open & Unsynchronized & Escapes.
        config.runtime_plugins_present = false;
        assert_eq!(
            link_pointer_places(&config, &per_unit)[place].refusal(),
            Some(&PointerLinkRefusal::MissingUnitInClosedSet {
                missing_units: vec!["missing.c".to_owned()],
            })
        );

        // 3. UnsynchronizedMultiThread beats PlaceEscapes and owner counts.
        let config_closed = enabled_config(&["u1.c"]);
        let per_unit_closed = unit_map(&[("u1.c", &[(place, closed(0, 0, 0, 0, 2, true))])]);
        assert_eq!(
            link_pointer_places(&config_closed, &per_unit_closed)[place].refusal(),
            Some(&PointerLinkRefusal::UnsynchronizedMultiThread {
                units: vec!["u1.c".to_owned()],
            })
        );
    }

    #[test]
    fn monotonicity_adding_unit_never_promotes_unknown_to_discharged() {
        let place = "struct flb_ctx::buf";

        let unknown_cases: Vec<(
            &str,
            PointerLinkConfig,
            BTreeMap<String, BTreeMap<String, PlaceUnitSummaryInput>>,
        )> = vec![
            (
                "runtime_plugins",
                PointerLinkConfig {
                    enabled: true,
                    runtime_plugins_present: true,
                    closed_units: ["owner.c", "releaser.c"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect(),
                },
                unit_map(&[
                    ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
                    ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
                ]),
            ),
            (
                "open_summary",
                enabled_config(&["owner.c", "releaser.c", "open.c"]),
                unit_map(&[
                    ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
                    ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
                    (
                        "open.c",
                        &[(
                            place,
                            PlaceUnitSummaryInput::Open {
                                causes: vec!["bitfield".to_owned()],
                            },
                        )],
                    ),
                ]),
            ),
            (
                "unsynchronized_threads",
                enabled_config(&["owner.c", "releaser.c", "mt.c"]),
                unit_map(&[
                    ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
                    ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
                    ("mt.c", &[(place, closed(0, 1, 0, 0, 0, true))]),
                ]),
            ),
            (
                "escapes",
                enabled_config(&["owner.c", "releaser.c", "esc.c"]),
                unit_map(&[
                    ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
                    ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
                    ("esc.c", &[(place, closed(0, 0, 0, 0, 1, false))]),
                ]),
            ),
            (
                "multiple_storing_owners",
                enabled_config(&["owner_1.c", "owner_2.c", "releaser.c"]),
                unit_map(&[
                    ("owner_1.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
                    ("owner_2.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
                    ("releaser.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
                ]),
            ),
            (
                "multiple_releasing_units",
                enabled_config(&["owner.c", "rel_1.c", "rel_2.c"]),
                unit_map(&[
                    ("owner.c", &[(place, closed(1, 0, 0, 0, 0, false))]),
                    ("rel_1.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
                    ("rel_2.c", &[(place, closed(0, 0, 0, 1, 0, false))]),
                ]),
            ),
        ];

        let candidate_additions = [
            closed(0, 1, 0, 0, 0, false),
            closed(1, 0, 0, 0, 0, false),
            closed(0, 0, 0, 1, 0, false),
            closed(0, 0, 0, 0, 1, false),
            closed(0, 0, 0, 0, 0, true),
            PlaceUnitSummaryInput::Open {
                causes: vec!["extra_open".to_owned()],
            },
        ];

        for (label, base_config, base_units) in &unknown_cases {
            let base_verdict = &link_pointer_places(base_config, base_units)[place];
            assert!(base_verdict.is_unknown(), "case {label} must start Unknown");

            for (idx, addition) in candidate_additions.iter().enumerate() {
                let mut next_config = base_config.clone();
                let added_unit = format!("added_{idx}.c");
                next_config.closed_units.insert(added_unit.clone());

                let mut next_units = base_units.clone();
                let mut added_places = BTreeMap::new();
                added_places.insert(place.to_owned(), addition.clone());
                next_units.insert(added_unit, added_places);

                let next_verdict = &link_pointer_places(&next_config, &next_units)[place];
                assert!(
                    next_verdict.is_unknown(),
                    "case {label} with addition #{idx} promoted Unknown to Discharged: {next_verdict:?}"
                );
            }
        }
    }

    #[test]
    fn refusal_helpers_and_unproved_accusation_stay_unknown() {
        let opt_in = PointerPlaceLinkVerdict::Unknown {
            place_key: "p".to_owned(),
            reason: PointerLinkRefusal::OptInDisabled,
        };
        assert!(opt_in.is_unknown());
        assert!(!opt_in.is_discharged());
        assert_eq!(opt_in.refusal(), Some(&PointerLinkRefusal::OptInDisabled));

        let unproved = PointerPlaceLinkVerdict::Unknown {
            place_key: "p".to_owned(),
            reason: PointerLinkRefusal::CrossUnitAccusationUnproved {
                detail: "same-object path not yet proved".to_owned(),
            },
        };
        assert!(unproved.is_unknown());
        assert!(!unproved.is_discharged());
        assert_eq!(
            unproved.refusal(),
            Some(&PointerLinkRefusal::CrossUnitAccusationUnproved {
                detail: "same-object path not yet proved".to_owned(),
            })
        );
    }
}
