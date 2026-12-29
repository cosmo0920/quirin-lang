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

//! Declarative contract table mapping `libevent`, `mk_core` (`mk_event`), and
//! `libco` (`flb_coro`) C functions to [`EventConcurrencyRefinementType`]
//! abstract transitions.
//!
//! Providers can extend or override entries with `quant #event_concurrency`
//! clauses in `.qv` contract files; [`EventConcurrencyContractTable::standard_models`]
//! seeds the canonical `libevent`, `mk_core`, and `libco` contracts.

use std::collections::BTreeMap;

use qcore_core::event_concurrency_refinement::{
    DEFAULT_EVENT_LOOP_SEAT_CAPACITY, EventBackendKind,
};

use crate::event_loop_concurrency::ChannelSyncDirection;

/// Semantic role of a C function in the unified `libevent` / `mk_core` /
/// `libco` concurrency refinement model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventConcurrencyRole {
    /// Creates an event loop (`mk_event_loop_create`, `event_base_new`).
    LoopCreate {
        backend: EventBackendKind,
        default_capacity: i128,
        /// Optional parameter index specifying runtime capacity (e.g. `size` in `mk_event_loop_create(size)`).
        capacity_arg: Option<usize>,
    },
    /// Destroys an event loop (`mk_event_loop_destroy`, `event_base_free`).
    LoopDestroy {
        backend: EventBackendKind,
        loop_arg: usize,
    },
    /// Enables internal thread locking for `libevent` (`evthread_use_pthreads`).
    LoopEnableThreadSafety,
    /// Registers an event object on a loop (`mk_event_add`, `event_add`, etc.).
    EventRegister {
        backend: EventBackendKind,
        loop_arg: usize,
        event_arg: usize,
    },
    /// Unregisters an event object from a loop (`mk_event_del`, `event_del`, `event_free`).
    EventUnregister {
        backend: EventBackendKind,
        loop_arg: Option<usize>,
        event_arg: usize,
    },
    /// Waits/dispatches on an event loop (`mk_event_wait`, `event_base_dispatch`).
    EventWait {
        backend: EventBackendKind,
        loop_arg: usize,
    },
    /// Cross-thread channel synchronization (`mk_event_inject`, `flb_pipe_write_all`).
    ChannelSync { direction: ChannelSyncDirection },
    /// Allocates a new coroutine (`co_create`, `flb_coro_create`).
    CoroCreate { mp_tls: bool },
    /// Returns the non-owned primary/active coroutine handle (`co_active`, `flb_coro_get`).
    CoroActive,
    /// Cooperative coroutine switch / yield point (`co_switch`, `flb_coro_yield`).
    CoroSwitch { coro_arg: usize },
    /// Deletes a coroutine handle (`co_delete`, `flb_coro_destroy`).
    CoroDelete { coro_arg: usize },
    /// Releases an owner object that may embed an event (`free`, `flb_free`, `mk_mem_free`).
    OwnerFree { ptr_arg: usize },
}

/// Contract table for `quirin-audit event-concurrency`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventConcurrencyContractTable {
    roles: BTreeMap<String, EventConcurrencyRole>,
}

impl EventConcurrencyContractTable {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or override a function role.
    pub fn insert(&mut self, name: impl Into<String>, role: EventConcurrencyRole) {
        self.roles.insert(name.into(), role);
    }

    /// Look up the declared role for `name`.
    #[must_use]
    pub fn role_of(&self, name: &str) -> Option<&EventConcurrencyRole> {
        self.roles.get(name)
    }

    /// Number of contracted functions in the table.
    #[must_use]
    pub fn len(&self) -> usize {
        self.roles.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.roles.is_empty()
    }

    /// Standard audited contracts for `libevent`, `mk_core` (`mk_event`), and
    /// `libco` (`flb_coro`).
    #[must_use]
    pub fn standard_models() -> Self {
        let mut t = Self::new();

        // --- mk_core (mk_event) ---
        t.insert(
            "mk_event_loop_create",
            EventConcurrencyRole::LoopCreate {
                backend: EventBackendKind::MkCore,
                default_capacity: DEFAULT_EVENT_LOOP_SEAT_CAPACITY,
                capacity_arg: Some(0),
            },
        );
        t.insert(
            "mk_event_loop_destroy",
            EventConcurrencyRole::LoopDestroy {
                backend: EventBackendKind::MkCore,
                loop_arg: 0,
            },
        );
        t.insert(
            "mk_event_add",
            EventConcurrencyRole::EventRegister {
                backend: EventBackendKind::MkCore,
                loop_arg: 0,
                event_arg: 4,
            },
        );
        t.insert(
            "mk_event_timeout_create",
            EventConcurrencyRole::EventRegister {
                backend: EventBackendKind::MkCore,
                loop_arg: 0,
                event_arg: 3,
            },
        );
        t.insert(
            "mk_event_channel_create",
            EventConcurrencyRole::EventRegister {
                backend: EventBackendKind::MkCore,
                loop_arg: 0,
                event_arg: 3,
            },
        );
        t.insert(
            "mk_event_del",
            EventConcurrencyRole::EventUnregister {
                backend: EventBackendKind::MkCore,
                loop_arg: Some(0),
                event_arg: 1,
            },
        );
        t.insert(
            "mk_event_timeout_destroy",
            EventConcurrencyRole::EventUnregister {
                backend: EventBackendKind::MkCore,
                loop_arg: Some(0),
                event_arg: 1,
            },
        );
        t.insert(
            "mk_event_timeout_disable",
            EventConcurrencyRole::EventUnregister {
                backend: EventBackendKind::MkCore,
                loop_arg: Some(0),
                event_arg: 1,
            },
        );
        t.insert(
            "mk_event_channel_destroy",
            EventConcurrencyRole::EventUnregister {
                backend: EventBackendKind::MkCore,
                loop_arg: Some(0),
                event_arg: 3,
            },
        );
        t.insert(
            "mk_event_wait",
            EventConcurrencyRole::EventWait {
                backend: EventBackendKind::MkCore,
                loop_arg: 0,
            },
        );
        t.insert(
            "mk_event_wait_2",
            EventConcurrencyRole::EventWait {
                backend: EventBackendKind::MkCore,
                loop_arg: 0,
            },
        );
        t.insert(
            "mk_event_inject",
            EventConcurrencyRole::ChannelSync {
                direction: ChannelSyncDirection::Send,
            },
        );

        // --- libevent ---
        t.insert(
            "event_base_new",
            EventConcurrencyRole::LoopCreate {
                backend: EventBackendKind::Libevent {
                    evthread_locked: false,
                },
                default_capacity: DEFAULT_EVENT_LOOP_SEAT_CAPACITY,
                capacity_arg: None,
            },
        );
        t.insert(
            "event_base_new_with_config",
            EventConcurrencyRole::LoopCreate {
                backend: EventBackendKind::Libevent {
                    evthread_locked: false,
                },
                default_capacity: DEFAULT_EVENT_LOOP_SEAT_CAPACITY,
                capacity_arg: None,
            },
        );
        t.insert(
            "event_base_free",
            EventConcurrencyRole::LoopDestroy {
                backend: EventBackendKind::Libevent {
                    evthread_locked: false,
                },
                loop_arg: 0,
            },
        );
        t.insert(
            "evthread_use_pthreads",
            EventConcurrencyRole::LoopEnableThreadSafety,
        );
        t.insert(
            "evthread_use_windows_threads",
            EventConcurrencyRole::LoopEnableThreadSafety,
        );
        t.insert(
            "event_add",
            EventConcurrencyRole::EventRegister {
                backend: EventBackendKind::Libevent {
                    evthread_locked: false,
                },
                loop_arg: 0,
                event_arg: 0,
            },
        );
        t.insert(
            "event_del",
            EventConcurrencyRole::EventUnregister {
                backend: EventBackendKind::Libevent {
                    evthread_locked: false,
                },
                loop_arg: None,
                event_arg: 0,
            },
        );
        t.insert(
            "event_free",
            EventConcurrencyRole::EventUnregister {
                backend: EventBackendKind::Libevent {
                    evthread_locked: false,
                },
                loop_arg: None,
                event_arg: 0,
            },
        );
        t.insert(
            "event_base_dispatch",
            EventConcurrencyRole::EventWait {
                backend: EventBackendKind::Libevent {
                    evthread_locked: false,
                },
                loop_arg: 0,
            },
        );
        t.insert(
            "event_base_loop",
            EventConcurrencyRole::EventWait {
                backend: EventBackendKind::Libevent {
                    evthread_locked: false,
                },
                loop_arg: 0,
            },
        );

        // --- libco & flb_coro ---
        t.insert(
            "co_create",
            EventConcurrencyRole::CoroCreate { mp_tls: true },
        );
        t.insert(
            "flb_coro_create",
            EventConcurrencyRole::CoroCreate { mp_tls: true },
        );
        t.insert("co_active", EventConcurrencyRole::CoroActive);
        t.insert("flb_coro_get", EventConcurrencyRole::CoroActive);
        t.insert(
            "co_switch",
            EventConcurrencyRole::CoroSwitch { coro_arg: 0 },
        );
        t.insert(
            "flb_coro_yield",
            EventConcurrencyRole::CoroSwitch { coro_arg: 0 },
        );
        t.insert(
            "flb_coro_resume",
            EventConcurrencyRole::CoroSwitch { coro_arg: 0 },
        );
        t.insert(
            "co_delete",
            EventConcurrencyRole::CoroDelete { coro_arg: 0 },
        );
        t.insert(
            "flb_coro_destroy",
            EventConcurrencyRole::CoroDelete { coro_arg: 0 },
        );

        // --- Owner deallocators ---
        t.insert("free", EventConcurrencyRole::OwnerFree { ptr_arg: 0 });
        t.insert("flb_free", EventConcurrencyRole::OwnerFree { ptr_arg: 0 });
        t.insert(
            "mk_mem_free",
            EventConcurrencyRole::OwnerFree { ptr_arg: 0 },
        );

        t
    }

    /// Parse custom `quant #event_concurrency <role> ...;` directives from a
    /// `.qv` contract source file.
    pub fn load_qv_source(&mut self, source: &str) -> usize {
        let mut added = 0usize;
        let mut current_fn: Option<String> = None;

        for raw_line in source.lines() {
            let line = raw_line.trim();
            if line.starts_with("//") || line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("extern fn ") {
                if let Some(name) = rest.split('(').next() {
                    current_fn = Some(name.trim().to_owned());
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("quant #event_concurrency ") {
                let Some(fn_name) = current_fn.as_deref() else {
                    continue;
                };
                let body = rest.trim().trim_end_matches(';').trim();
                let parts: Vec<&str> = body.split_whitespace().collect();
                let role = match parts.as_slice() {
                    ["coro_create"] => Some(EventConcurrencyRole::CoroCreate { mp_tls: true }),
                    ["coro_active"] => Some(EventConcurrencyRole::CoroActive),
                    ["coro_switch", idx] => idx
                        .parse::<usize>()
                        .ok()
                        .map(|coro_arg| EventConcurrencyRole::CoroSwitch { coro_arg }),
                    ["coro_delete", idx] => idx
                        .parse::<usize>()
                        .ok()
                        .map(|coro_arg| EventConcurrencyRole::CoroDelete { coro_arg }),
                    ["loop_thread_safe"] => Some(EventConcurrencyRole::LoopEnableThreadSafety),
                    ["mk_event_register", l, e] => match (l.parse::<usize>(), e.parse::<usize>()) {
                        (Ok(loop_arg), Ok(event_arg)) => {
                            Some(EventConcurrencyRole::EventRegister {
                                backend: EventBackendKind::MkCore,
                                loop_arg,
                                event_arg,
                            })
                        }
                        _ => None,
                    },
                    ["mk_event_unregister", l, e] => {
                        match (l.parse::<usize>(), e.parse::<usize>()) {
                            (Ok(loop_arg), Ok(event_arg)) => {
                                Some(EventConcurrencyRole::EventUnregister {
                                    backend: EventBackendKind::MkCore,
                                    loop_arg: Some(loop_arg),
                                    event_arg,
                                })
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(r) = role {
                    self.insert(fn_name, r);
                    added += 1;
                }
            }
        }
        added
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_models_cover_libevent_mk_core_and_libco() {
        let t = EventConcurrencyContractTable::standard_models();
        assert!(matches!(
            t.role_of("mk_event_add"),
            Some(EventConcurrencyRole::EventRegister {
                backend: EventBackendKind::MkCore,
                ..
            })
        ));
        assert!(matches!(
            t.role_of("event_base_new"),
            Some(EventConcurrencyRole::LoopCreate {
                backend: EventBackendKind::Libevent {
                    evthread_locked: false
                },
                ..
            })
        ));
        assert!(matches!(
            t.role_of("evthread_use_pthreads"),
            Some(EventConcurrencyRole::LoopEnableThreadSafety)
        ));
        assert!(matches!(
            t.role_of("co_switch"),
            Some(EventConcurrencyRole::CoroSwitch { coro_arg: 0 })
        ));
        assert!(matches!(
            t.role_of("co_delete"),
            Some(EventConcurrencyRole::CoroDelete { coro_arg: 0 })
        ));
    }

    #[test]
    fn load_qv_source_registers_custom_event_concurrency_roles() {
        let mut t = EventConcurrencyContractTable::new();
        let src = r#"
extern fn custom_coro_yield(c: ptr<mut, u8>) -> unit
contract {
    quant #event_concurrency coro_switch 0;
};
extern fn custom_ev_add(evl: ptr<mut, u8>, ev: ptr<mut, u8>) -> i32
contract {
    quant #event_concurrency mk_event_register 0 1;
};
"#;
        assert_eq!(t.load_qv_source(src), 2);
        assert_eq!(
            t.role_of("custom_coro_yield"),
            Some(&EventConcurrencyRole::CoroSwitch { coro_arg: 0 })
        );
        assert_eq!(
            t.role_of("custom_ev_add"),
            Some(&EventConcurrencyRole::EventRegister {
                backend: EventBackendKind::MkCore,
                loop_arg: 0,
                event_arg: 1,
            })
        );
    }
}
