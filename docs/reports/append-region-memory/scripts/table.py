#!/usr/bin/env python3
"""Summarise measure.sh outputs (card APPEND-REGION-MEMORY) as JSON.

usage: table.py <base-dir> <tip-dir>
For every run: the libtest result line, the exit, the peak resident set
(GiB, from /usr/bin/time -v) and the wall time (s).
"""
import json
import re
import sys
from pathlib import Path


def wall(text: str) -> float:
    value = re.search(r"Elapsed \(wall clock\) time \(h:mm:ss or m:ss\): (\S+)", text).group(1)
    parts = [float(p) for p in value.split(":")]
    seconds = 0.0
    for part in parts:
        seconds = seconds * 60 + part
    return round(seconds, 1)


def side(directory: Path) -> dict:
    rows = {}
    for log in sorted(directory.glob("*.log")):
        timing = log.with_suffix(".time").read_text()
        text = log.read_text()
        peak = int(re.search(r"Maximum resident set size \(kbytes\): (\d+)", timing).group(1))
        results = re.findall(r"test result: (\S+) (\d+) passed; (\d+) failed", text)
        rows[log.stem] = {
            "exit": int(text.strip().splitlines()[-1].split()[-1]),
            "result": [f"{r[0]} {r[1]} passed, {r[2]} failed" for r in results],
            "peak_rss_gib": round(peak / 1024 / 1024, 2),
            "wall_s": wall(timing),
        }
    return rows


print(json.dumps({"base": side(Path(sys.argv[1])), "tip": side(Path(sys.argv[2]))}, indent=1))
