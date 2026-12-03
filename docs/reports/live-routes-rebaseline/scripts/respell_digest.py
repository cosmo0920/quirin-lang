#!/usr/bin/env python3
"""LIVE-ROUTES-REBASELINE: the SHA-256 a fresh input would have if it had
been prepared under the original host's path. Replaces the fresh prefix with
the original one textually (the same substitution the measure plugin's
mirror records) and hashes the bytes, to compare with the pinned digest.

usage: respell_digest.py FILE FRESH_PREFIX ORIGINAL_PREFIX [PINNED_SHA256]
"""
import hashlib
import sys


def main():
    path, fresh, original = sys.argv[1:4]
    data = open(path, "rb").read().replace(fresh.encode(), original.encode())
    value = hashlib.sha256(data).hexdigest()
    verdict = ""
    if len(sys.argv) > 4:
        verdict = " equal to the pin" if value == sys.argv[4] else f" differs from pin {sys.argv[4][:8]}"
    print(f"{value}{verdict}")


if __name__ == "__main__":
    main()
