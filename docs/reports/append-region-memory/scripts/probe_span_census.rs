// The base probe (card APPEND-REGION-MEMORY), appended for one run to
// crates/qcore-c-gateway/tests/unit/ledger_append_region.rs at 0d4824989 and
// run alone under /usr/bin/time -v through scripts/gate_slot.py; not kept in
// the tree (it materialises every span, the memory this card removes).

#[test]
#[ignore]
fn probe_append_region_memory_span_census() {
    let defined = append_defined();
    let cases = vec![
        ("defined", defined.clone()),
        ("ungated", edit(
            &defined,
            "    if (flb_input_paused(in) == 1 &&\n        (in->config->is_shutting_down == 0 ||\n         (in->flags & 8192) == 0)) {\n        if (flb_log_check(4)) flb_log_print(4, ((void*)0), 0, \"[input chunk] %s is paused, cannot append records\", flb_input_name(in));\n        return -1;\n    }\n",
            "",
        )),
        ("twice", edit(
            &defined,
            "    if (ret != 0) {\n        ic->added_records = 0;",
            "    ret = flb_input_chunk_write(ic, final_data_buffer, final_data_size);\n    if (ret != 0) {\n        ic->added_records = 0;",
        )),
        ("early", edit(
            &defined,
            "    flb_input_chunk_set_limits(in);\n    si = (struct flb_storage_input *) in->storage;",
            "    flb_input_chunk_protect(in, final_data_size);\n    flb_input_chunk_set_limits(in);\n    si = (struct flb_storage_input *) in->storage;",
        )),
        ("skipped", edit(
            &defined,
            "    flb_input_chunk_protect(in, final_data_size);\n    return 0;\n}",
            "    return 0;\n}",
        )),
    ];
    eprintln!(
        "PROBE size_of SourceOperation {} SpanPath {}",
        std::mem::size_of::<crate::typed_source::SourceOperation>(),
        std::mem::size_of::<SpanPath>()
    );
    for (name, text) in cases {
        let region = import_region(&text, true).unwrap();
        let get = region.first_segment_calling("input_chunk_get").unwrap();
        let after = region.first_segment_calling("cio_chunk_tx_rollback").unwrap() + 1;
        let content = region.first_segment_calling("cio_chunk_get_content_size").unwrap();
        for (reader, from, to) in [
            ("entry", 0, get),
            ("write", get, after),
            ("finish", content, region.segment_count()),
        ] {
            let spans = region.span(from, to, SPAN_LIMIT).unwrap();
            let ops: usize = spans.iter().map(|s| s.path.operations.len()).sum();
            let longest = spans.iter().map(|s| s.path.operations.len()).max().unwrap_or(0);
            let own: usize = spans.iter().map(|s| s.path.operations.len() - s.start).sum();
            eprintln!(
                "PROBE {name} {reader} [{from},{to}) chains {} operations {ops} own {own} longest {longest}",
                spans.len()
            );
        }
    }
}
