#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Print the function rows of a `quirin-audit current` report for the
functions that call or define flb_output_new / flb_filter_new at 046accf6
(card R130-FLB-NEW-PENDING, reused by R130-INSTANCE-TRAIT), with their status
and reason."""
import json
import sys

WATCH = {
    "src/flb_output.c": ["flb_output_new"],
    "src/flb_filter.c": ["flb_filter_new"],
    "src/flb_config.c": ["configure_plugins_type"],
    "src/flb_processor.c": ["flb_processor_unit_create"],
    "src/flb_help.c": ["build_plugin_help"],
    "src/flb_lib.c": ["flb_output", "flb_filter"],
    "src/flb_chunk_trace.c": ["trace_chunk_pipeline_thread"],
    "plugins/custom_calyptia/calyptia.c": ["setup_cloud_output"],
}
report = json.load(open(sys.argv[1]))
seen = {}
for unit in report["units"]:
    n = seen.get(unit["file"], 0)
    seen[unit["file"]] = n + 1
    for f in unit.get("functions", []):
        if f["function"] in WATCH.get(unit["file"], []):
            print(json.dumps({"unit": f"{unit['file']}#{n}", "function": f["function"],
                              "status": f["status"],
                              "reason": f.get("reason")}, sort_keys=True))
