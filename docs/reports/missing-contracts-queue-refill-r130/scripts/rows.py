#!/usr/bin/env python3
"""rows.py -- group the R130-REFILL candidates into queue rows.

Reads <run>/candidates.tsv and <run>/sites.tsv written by
measure_uncontracted.py and prints, as Markdown:

1. the proposed rows (#47 onward), ranked by aggregate call sites, in the
   queue's table format;
2. the previously queued functions that are still undeclared (fail-closed
   omissions of landed cards, or items an r130 card is working);
3. the expected omission classes held out of the rows;
4. the families with no provider crate.

Usage: rows.py <run-dir>
"""
import csv
import sys
from collections import defaultdict

# Family groups: (title, crate, [functions]).  Membership is a judgement by
# family and provider crate; counts come from the measurement.
GROUPS = [
    ("**POSIX Mutex & Thread Lifecycle**", "quirin-provider-libc",
     ["pthread_mutex_destroy", "pthread_mutex_init", "pthread_create",
      "pthread_mutex_trylock", "pthread_exit", "pthread_cond_broadcast",
      "pthread_mutexattr_init", "pthread_attr_destroy", "pthread_condattr_destroy",
      "pthread_attr_init"]),
    ("**libc Stdio, Directory, Resolver & String Helpers**", "quirin-provider-libc",
     ["fputs", "fgets", "fputc", "readdir", "freeaddrinfo", "getaddrinfo",
      "fscanf", "strtok", "unlinkat", "realpath"]),
    ("**JSON Pack, Plugin String Properties & URL/Utils**", "quirin-provider-fluent-bit",
     ["flb_pack_json", "flb_utils_set_plugin_string_property", "flb_pack_json_state",
      "flb_utils_url_split", "flb_utils_error", "flb_utils_read_file",
      "flb_pack_json_recs", "flb_msgpack_expand_map"]),
    ("**AWS Client Generator, Credential-Provider Locks & Compression**",
     "quirin-provider-fluent-bit",
     ["flb_aws_client_generator", "try_lock_provider", "unlock_provider",
      "removeProtocol", "is_error_reporting_enabled", "flb_aws_compression_get_type",
      "flb_aws_compression_compress", "flb_read_file", "flb_aws_xml_error"]),
    ("**Compression, Parser & Regex Helpers**", "quirin-provider-fluent-bit",
     ["flb_gzip_compress", "flb_parser_do", "flb_regex_parse", "flb_strptime",
      "flb_parser_decoder_do", "flb_zstd_compress", "flb_decompress",
      "flb_decompression_context_create", "flb_decompression_context_get_append_buffer"]),
    ("**Pipe & Event Channel Lifecycle**", "quirin-provider-fluent-bit",
     ["flb_pipe_event_channel_create", "flb_pipe_close", "flb_pipe_create",
      "flb_pipe_set_nonblocking", "flb_pipe_destroy", "flb_pipe_write_all"]),
    ("**Scheduler Timer Callbacks, Plugin Proxy, HTTP Server Endpoints, Lock & SQLDB**",
     "quirin-provider-fluent-bit",
     ["flb_sched_timer_cb_create", "flb_plugin_proxy_symbol", "flb_hs_register_endpoint",
      "flb_lock_init", "flb_sqldb_last_id", "flb_sched_timer_cb_destroy",
      "flb_upstream_get_config_map", "flb_tls_get_config_map"]),
    ("**CFL Variant & KVList Builders, SDS & Arena Options**", "quirin-provider-cfl",
     ["cfl_variant_create_from_kvlist", "cfl_variant_create_from_array",
      "cfl_variant_create_from_bytes", "cfl_kvlist_create_like", "cfl_kvlist_insert_kvlist_s",
      "cfl_arena_options_init", "cfl_sds_increase", "cfl_kvlist_contains",
      "cfl_kvlist_fetch_s", "cfl_sds_avail"]),
    ("**Downstream Worker, Connection Timeouts & Network Accept**",
     "quirin-provider-fluent-bit",
     ["flb_downstream_worker_runtime_foreach", "flb_downstream_conn_event_accept",
      "flb_downstream_conn_pending_destroy", "flb_net_accept", "flb_net_dns_ctx_set",
      "flb_connection_destroy", "flb_connection_unset_connection_timeout",
      "flb_downstream_worker_runtime_start", "flb_downstream_pause", "flb_downstream_resume"]),
    ("**Unicode Conversion, File Read, FStore & Upstream HA Helpers**",
     "quirin-provider-fluent-bit",
     ["flb_convert_to_local_internal", "flb_convert_to_utf_internal", "flb_fstore_create",
      "flb_file_read", "flb_fstore_file_inactive", "flb_upstream_ha_node_get",
      "flb_hash_table_create_with_ttl", "flb_hash_table_set_case_sensitivity"]),
    ("**OpenSSL Error Queue, BIGNUM/RSA & Provider Loading**", "quirin-provider-openssl",
     ["ERR_get_error", "BN_free", "OSSL_PROVIDER_try_load", "EVP_md5", "BIO_new_mem_buf",
      "RAND_bytes", "EVP_default_properties_is_fips_enabled", "OPENSSL_thread_stop",
      "SSL_state_string_long", "X509_STORE_add_cert"]),
    ("**CMetrics Encoders/Decoders, Labels & Value Getters**", "qcore-provider-cmetrics",
     ["cmt_encode_text_create", "cmt_encode_text_destroy", "cmt_label_add",
      "cmt_encode_opentelemetry_create", "cmt_gauge_get_val", "cmt_encode_msgpack_create",
      "cmt_encode_opentelemetry_destroy", "cmt_histogram_buckets_create_size",
      "cmt_counter_get_val", "cmt_decode_prometheus_create"]),
    ("**CTraces Resource/Scope/Span Builders & OTel Codec**", "qcore-provider-ctraces",
     ["ctr_encode_opentelemetry_destroy", "ctr_resource_span_set_schema_url",
      "ctr_scope_span_create", "ctr_encode_opentelemetry_create",
      "ctr_instrumentation_scope_create", "ctr_resource_span_create",
      "ctr_resource_span_get_resource", "ctr_scope_span_set_instrumentation_scope",
      "ctr_span_set_attribute_string", "ctr_id_create_random"]),
    ("**librdkafka Client Configuration, Poll & Topic Lifecycle**",
     "qcore-provider-librdkafka",
     ["rd_kafka_conf_set", "rd_kafka_err2str", "rd_kafka_last_error", "rd_kafka_poll",
      "rd_kafka_topic_name", "rd_kafka_name", "rd_kafka_conf_set_opaque",
      "rd_kafka_conf_destroy", "rd_kafka_destroy", "rd_kafka_topic_destroy"]),
    ("**mpack Reader & Tag Helpers**", "quirin-provider-mpack",
     ["mpack_read_tag", "mpack_reader_error", "mpack_discard", "mpack_done_ext",
      "mpack_reader_init_data", "mpack_reader_remaining", "mpack_reader_flag_error",
      "mpack_skip_bytes"]),
]

# Previously queued but still undeclared: where the decision is recorded.
# Rows are found automatically from the queue text; this adds the globbed
# `flb_*_set_context` (#15) and the r130 cards working an item.
EXTRA_CITES = {
    "flb_input_set_context": "#15", "flb_output_set_context": "#15",
    "flb_filter_set_context": "#15",
}
IN_FLIGHT = {
    "flb_output_new": "R130-FLB-NEW-PENDING", "flb_filter_new": "R130-FLB-NEW-PENDING",
    "cio_chunk_is_locked": "R130-CIO-MODELS",
    "cfl_variant_create_from_bytes_in": "R130-CFL-ARENA", "cfl_kvlist_create_in": "R130-CFL-ARENA",
    "cfl_variant_create_from_null_in": "R130-CFL-ARENA",
    "cfl_variant_create_from_bool_in": "R130-CFL-ARENA",
    "cfl_variant_create_from_double_in": "R130-CFL-ARENA", "cfl_array_create_in": "R130-CFL-ARENA",
}
CENSUS_SHORT = {
    "src/flb_input_chunk.c": "input_chunk", "src/flb_input.c": "input",
    "src/flb_filter.c": "filter", "src/flb_output.c": "output", "src/flb_task.c": "task",
    "src/flb_engine_dispatch.c": "engine_dispatch", "plugins/in_tail/tail.c": "in_tail",
    "lib/chunkio/src/cio_chunk.c": "cio_chunk",
}


def main():
    run = sys.argv[1]
    rows = {r["name"]: r for r in csv.DictReader(open(f"{run}/candidates.tsv"), delimiter="\t")}
    sites = defaultdict(set)
    for line in open(f"{run}/sites.tsv"):
        name, rel, _ln = line.rstrip("\n").split("\t")
        sites[name].add(rel)

    grouped = set()
    out = []
    for title, crate, names in GROUPS:
        missing = [n for n in names if n not in rows]
        if missing:
            sys.exit(f"not a candidate: {missing}")
        names = sorted(names, key=lambda n: (-int(rows[n]["calls"]), -int(rows[n]["files"]), n))
        calls = sum(int(rows[n]["calls"]) for n in names)
        files = len(set().union(*(sites[n] for n in names)))
        census = defaultdict(list)
        hints = []
        for n in names:
            grouped.add(n)
            for u in filter(None, rows[n]["census_units"].split(",")):
                unit, c = u.rsplit(":", 1)
                census[n].append(f"{CENSUS_SHORT[unit]} {c}")
            if rows[n]["hints"]:
                hints.append(f"`{n}` ({rows[n]['hints']})")
            if rows[n]["non_v1_models"]:
                hints.append(f"`{n}` has a non-`resource_view` model "
                             f"(`{rows[n]['non_v1_models'].split(':', 1)[1]}`): a `#view_of` projection")
        out.append((calls, files, title, crate, names, census, hints))
    out.sort(key=lambda t: -t[0])

    print("## Proposed rows\n")
    print("| Priority | Family & Provider Crate | Aggregate Call Sites | "
          "Top Uncontracted Functions (calls / files) | Status / Notes |")
    print("|---|---|---:|---|---|")
    for i, (calls, files, title, crate, names, census, hints) in enumerate(out, start=47):
        funcs = ", ".join(f"`{n}` ({rows[n]['calls']}/{rows[n]['files']})" for n in names)
        cen = "; ".join(f"`{n}`: {', '.join(v)}" for n, v in census.items()) or "none"
        note = f"**Open** (measured at `1a9b0d532`). Census-unit callers: {cen}."
        if hints:
            note += " Read first: " + "; ".join(hints) + "."
        print(f"| **{i}** | {title} (`{crate}`) | {calls} calls / {files} files | {funcs} | {note} |")

    print("\n## Previously queued, still undeclared (not re-listed)\n")
    print("| Function | calls/files | Recorded in | Hints |")
    print("|---|---:|---|---|")
    for r in rows.values():
        cite = r["queue_mentions"] or EXTRA_CITES.get(r["name"], "")
        if not cite and r["name"] not in IN_FLIGHT:
            continue
        if int(r["calls"]) < 5 and r["name"] not in IN_FLIGHT:
            continue
        where = cite + (f"; in flight: {IN_FLIGHT[r['name']]}" if r["name"] in IN_FLIGHT else "")
        print(f"| `{r['name']}` | {r['calls']}/{r['files']} | {where} | {r['hints']} |")

    print("\n## Expected omission classes held out of the rows (calls >= 4)\n")
    print("| Function | crate | calls/files | Hint |")
    print("|---|---|---:|---|")
    for r in rows.values():
        if r["name"] in grouped or r["queue_mentions"] or r["name"] in EXTRA_CITES:
            continue
        if not r["crate"].startswith(("quirin-", "qcore-")) or int(r["calls"]) < 4:
            continue
        if any(h.startswith(("by-value", "thread-local")) for h in r["hints"].split(",")):
            print(f"| `{r['name']}` | {r['crate']} | {r['calls']}/{r['files']} | {r['hints']} |")

    print("\n## Classes without a provider crate (functions / calls)\n")
    agg = defaultdict(lambda: [0, 0])
    for r in rows.values():
        if not r["crate"].startswith(("quirin-", "qcore-")):
            agg[r["crate"]][0] += 1
            agg[r["crate"]][1] += int(r["calls"])
    for k, (f, c) in sorted(agg.items(), key=lambda kv: -kv[1][1])[:12]:
        print(f"- {k}: {f} / {c}")

    print("\n## Crate totals of the unqueued remainder (functions / calls)\n")
    rem = defaultdict(lambda: [0, 0])
    for r in rows.values():
        if r["crate"].startswith(("quirin-", "qcore-")) and r["name"] not in grouped:
            rem[r["crate"]][0] += 1
            rem[r["crate"]][1] += int(r["calls"])
    for k, (f, c) in sorted(rem.items(), key=lambda kv: -kv[1][1]):
        print(f"- {k}: {f} / {c}")


if __name__ == "__main__":
    main()
