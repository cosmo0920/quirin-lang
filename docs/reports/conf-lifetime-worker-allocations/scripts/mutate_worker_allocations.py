#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
"""Mutate each check of the worker-allocation slice of card CONF-LIFETIME-SOURCE-SHAPES.

A test must fail for each. The mutations of the moved-Buffer slice run again
too, from that slice's own script, with the anchors this slice moved.

Run from the repository root. Names as arguments select mutations. The runner
and its rules (one exact anchor, restore by bytes, the unmutated tree passes
first and last) are the earlier script's.
"""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys

EARLIER = (Path(__file__).resolve().parents[2]
           / "conf-lifetime-moved-buffers/scripts/mutate_custody_phases.py")
SPEC = importlib.util.spec_from_file_location("mutate_custody_phases", EARLIER)
runner = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(runner)
LIVENESS = runner.LIVENESS

# Earlier mutations whose text this slice changed.
MOVED = {
    "creation-is-not-a-payload-write": (
        "                }\n                unordered.extend(spawned.iter().map(|&task| (generation, task)));\n"
        "                if task != ROOT_TASK {",
        "                }\n                if task != ROOT_TASK {"),
    "phase-takes-a-later-generations-number": (
        "            phases.last = phases.last.max(narrow(generation)?);",
        "            phases.last = phases.last.max(1);\n            narrow(generation)?;"),
    "phase-numbers-wrap": (
        ".checked_add(1)\n            .ok_or(LivenessRefusal::IdentityOutOfRange)?;",
        ".wrapping_add(1);"),
    "worker-write-is-no-act": (
        "                if task != ROOT_TASK {\n                    acted.insert(task);\n                }\n"
        "                true\n            }\n            // The worker may have written it",
        "                let _ = task;\n                true\n            }\n            // The worker may have written it"),
    "a-loan-does-not-deny-a-move": (
        "            ObservedEvent::Loaned {\n                borrower: task,\n                buffer,\n            }\n"
        "            | ObservedEvent::Allocated { task, buffer, .. }\n",
        "            ObservedEvent::Allocated { task, buffer, .. }\n"),
}
WORKER_CREATION = "                events.push(access(task, id, AccessKind::Write));\n"
MUTATIONS = [
    (name, path, *MOVED.get(name, (old, new)))
    for name, path, old, new in runner.MUTATIONS
] + [
    # The phase a worker's generation starts in.
    ("creation-by-anyone", LIVENESS, WORKER_CREATION, ""),
    ("creation-lowered-as-a-read", LIVENESS, WORKER_CREATION,
     WORKER_CREATION.replace("Write", "Read")),
    ("the-root-has-first-custody", LIVENESS,
     "                phases.open(id, generation, task);\n",
     "                phases.open(id, generation, task);\n                phases.opened_by.insert(id, 0);\n"),
    ("the-root-shares-the-first-phase", LIVENESS,
     "                phases.open(id, generation, task);\n",
     "                phases.open(id, generation, task);\n"
     "                phases.holders.insert(id, BTreeSet::from([0, task]));\n"),
    ("a-wide-identity-is-truncated", LIVENESS,
     "                let id = phases.fresh()?;\n",
     "                let id = generation as u32;\n"),
    ("creation-is-no-act", LIVENESS,
     "                if task != ROOT_TASK {\n                    acted.insert(task);\n                }\n"
     "                true\n            }\n            LivenessFact::Write",
     "                let _ = task;\n                true\n            }\n            LivenessFact::Write"),
    # The source paths.
    ("worker-creation-dropped", LIVENESS,
     "                path.uses.push((WorkerUse::Create, made));\n", ""),
    ("worker-creation-is-the-roots", LIVENESS,
     "WorkerUse::Create => LivenessFact::Create { task, generation },",
     "WorkerUse::Create => LivenessFact::Create { task: ROOT_TASK, generation },"),
    ("workers-share-one-count", LIVENESS,
     "    task.checked_mul(1 << 32)?.checked_add(ordinal)",
     "    (task.min(1)).checked_mul(1 << 32)?.checked_add(ordinal)"),
    ("failed-allocation-not-walked", LIVENESS,
     "                pending.extend([failed, path]);\n",
     "                let _ = failed;\n                pending.push(path);\n"),
    ("failed-allocation-creates", LIVENESS,
     "                failed.allocations.push(false);\n",
     "                failed.allocations.push(false);\n"
     "                failed.uses.push((WorkerUse::Create, WorkerBuffer::Made(9)));\n"),
    ("error-takes-the-success-edge", LIVENESS,
     "                    Some(WorkerEnd::Error) => *error,\n",
     "                    Some(WorkerEnd::Error) => { let _ = error; *success }\n"),
    ("raise-read-as-a-value", LIVENESS,
     "                finished.push((path, WorkerEnd::Error));\n",
     "                finished.push((path, WorkerEnd::Value(None)));\n"),
    ("error-payload-admitted", LIVENESS,
     "            TaskTerminatorKind::Raise { payload: None, .. } => {\n",
     "            TaskTerminatorKind::Raise { .. } => {\n"),
    ("typed-allocation-admitted", LIVENESS,
     "            } if path.is_integer(initial) => {\n",
     "            } if path.is_integer(initial) || true => {\n"),
    ("returned-generation-not-bound", LIVENESS,
     "                        if let Some(generation) = returned\n",
     "                        if let Some(generation) = returned.filter(|_| false)\n"),
    # The observation.
    ("observed-creation-is-the-roots", LIVENESS,
     "            ObservedEvent::Allocated { task, buffer, .. } => LivenessFact::Create {\n                task: *task,",
     "            ObservedEvent::Allocated { task, buffer, .. } => LivenessFact::Create {\n                task: *task * 0,"),
    ("own-creation-read-as-a-move", LIVENESS,
     "            | ObservedEvent::Allocated { task, buffer, .. }\n                if *task == child =>",
     "                if *task == child =>"),
]


if __name__ == "__main__":
    runner.MUTATIONS = MUTATIONS
    sys.exit(runner.main())
