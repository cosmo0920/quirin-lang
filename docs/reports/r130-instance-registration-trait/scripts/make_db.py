#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card R130-INSTANCE-TRAIT (after R130-FLB-NEW-PENDING): keep every
configuration of the selected files from the 046accf6 production compile
database. Usage: make_db.py SOURCE_DB OUT FILE..."""
import hashlib
import json
import sys

src, out = sys.argv[1], sys.argv[2]
files = sys.argv[3:]
root = "/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source/"
with open(src, encoding="utf-8") as handle:
    database = json.load(handle)
keep = [e for e in database if e["file"].startswith(root) and e["file"][len(root):] in files]
with open(out, "w", encoding="utf-8") as handle:
    json.dump(keep, handle, indent=1)
with open(out, "rb") as handle:
    print(len(keep), hashlib.sha256(handle.read()).hexdigest())
