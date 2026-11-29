import json
import sys

NAMES = {"rd_kafka_assignment", "rd_kafka_subscription", "rd_kafka_share_subscription"}
data = json.load(open(sys.argv[1]))
for unit in data["units"]:
    if not unit["file"].endswith("rdkafka_subscription.c"):
        continue
    for function in unit.get("functions", []):
        if function["function"] in NAMES:
            print(f"{unit['file']}::{function['function']} {function['status']}")
            for leaf in function.get("diagnostics", []):
                print(f"    {leaf['description']}")
