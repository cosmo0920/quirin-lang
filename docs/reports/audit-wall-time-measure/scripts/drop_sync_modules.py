#!/usr/bin/env python3
"""Card AUDIT-WALL-TIME-MEASURE, measurement device only (never a
recommendation): remove from a provider-argument file the two modules that
declare `resource_loop_owner` / `resource_thread_sync`, so the 10p/10q sync
pre-pass does not run and the rest of the route can be timed. A run under the
result analyses fewer contracts; its verdicts are not the route's.

    drop_sync_modules.py PROVIDERS.args
"""

import sys

DROPPED = {"quirin-provider-fluent-bit:fluent_bit/loop_owner.qv",
           "quirin-provider-libc:libc/pthread_sync.qv"}


def main() -> int:
    path = sys.argv[1]
    with open(path, encoding="utf-8") as handle:
        words = [word for word in handle.read().split("\n") if word]
    out, index, dropped = [], 0, 0
    while index < len(words):
        if words[index] == "--provider" and index + 1 < len(words) and words[index + 1] in DROPPED:
            index += 2
            dropped += 1
            continue
        out.append(words[index])
        index += 1
    if dropped != len(DROPPED):
        print(f"expected to drop {len(DROPPED)} modules, dropped {dropped}", file=sys.stderr)
        return 2
    with open(path, "w", encoding="utf-8") as handle:
        handle.write("\n".join(out) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
