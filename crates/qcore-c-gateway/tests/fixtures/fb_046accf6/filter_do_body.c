void flb_filter_do(struct flb_input_chunk *ic,
                   const void *data, size_t bytes,
                   void **out_data, size_t *out_bytes,
                   const char *tag, int tag_len,
                   struct flb_config *config)
{
    int ret;
    int in_records = 0;
    int out_records = 0;
    int diff = 0;
    int pre_records = 0;
    uint64_t ts;
    char *name;
    char *ntag;
    char *work_data;
    size_t work_size;
    size_t ingested_size;
    size_t dropped_size;
    void *out_buf;
    size_t out_size;
    struct mk_list *head;
    struct flb_filter_instance *f_ins;
    struct flb_input_instance *i_ins = ic->in;
    struct flb_time tm_start;
    struct flb_time tm_finish;
    *out_data = ((void*)0);
    *out_bytes = 0;
    ntag = flb_malloc(tag_len + 1);
    if (!ntag) {
        flb_errno_print((*__errno_location ()), "src/flb_filter.c", 158);
        if (flb_log_check(1)) flb_log_print(1, ((void*)0), 0, "[filter] could not filter record due to memory problems");
        return;
    }
    memcpy(ntag, tag, tag_len);
    ntag[tag_len] = '\0';
    work_data = (char *) data;
    work_size = bytes;
    ingested_size = bytes;
    ts = cfl_time_now();
    in_records = ic->added_records;
    pre_records = ic->total_records - in_records;
    for( head = (&config->filters)->next; head != (&config->filters); head = head->next ) {
        f_ins = ({ const typeof( ((struct flb_filter_instance *)0)->_head ) *__mptr = (head); (struct flb_filter_instance *)( (char *)__mptr - __builtin_offsetof(struct flb_filter_instance, _head) );});
        if (is_active(&f_ins->properties) == 0) {
            continue;
        }
        if (flb_router_match(ntag, tag_len, f_ins->match
        , f_ins->match_regex
           )) {
            out_buf = ((void*)0);
            out_size = 0;
            if (ic->trace) {
                flb_time_get(&tm_start);
            }
            ret = f_ins->p->cb_filter(work_data,
                                      work_size,
                                      ntag, tag_len,
                                      &out_buf,
                                      &out_size,
                                      f_ins,
                                      i_ins,
                                      f_ins->context,
                                      config);
            if (ic->trace) {
                flb_time_get(&tm_finish);
            }
            name = (char *) flb_filter_name(f_ins);
            cmt_counter_add(f_ins->cmt_records, ts, in_records,
                    1, (char *[]) {name});
            cmt_counter_add(f_ins->cmt_bytes, ts, out_size,
                    1, (char *[]) {name});
            flb_metrics_sum(0, in_records, f_ins->metrics);
            flb_metrics_sum(1, out_size, f_ins->metrics);
            if (ret == 1) {
                if (work_data != data) {
                    flb_free(work_data);
                }
                work_data = (char *) out_buf;
                work_size = out_size;
                dropped_size = 0;
                if (ingested_size > out_size) {
                    dropped_size = ingested_size - out_size;
                }
                if (out_size == 0) {
                    if (ic->trace) {
                        flb_chunk_trace_filter(ic->trace, (void *)f_ins, &tm_start, &tm_finish, "", 0);
                    }
                    ic->total_records = pre_records;
                    cmt_counter_add(f_ins->cmt_drop_records, ts, in_records,
                                    1, (char *[]) {name});
                    cmt_counter_add(f_ins->cmt_drop_bytes, ts, dropped_size,
                                    1, (char *[]) {name});
                    flb_metrics_sum(2,
                                    in_records, f_ins->metrics);
                    flb_metrics_sum(4,
                                    dropped_size, f_ins->metrics);
                    break;
                }
                else {
                    out_records = flb_mp_count_log_records(out_buf, out_size);
                    if (out_records > in_records) {
                        diff = (out_records - in_records);
                        cmt_counter_add(f_ins->cmt_add_records, ts, diff,
                                    1, (char *[]) {name});
                        cmt_counter_add(f_ins->cmt_drop_bytes, ts, dropped_size,
                                    1, (char *[]) {name});
                        flb_metrics_sum(3,
                                        diff, f_ins->metrics);
                        flb_metrics_sum(4,
                                        dropped_size, f_ins->metrics);
                    }
                    else if (out_records < in_records) {
                        diff = (in_records - out_records);
                        cmt_counter_add(f_ins->cmt_drop_records, ts, diff,
                                    1, (char *[]) {name});
                        cmt_counter_add(f_ins->cmt_drop_bytes, ts, dropped_size,
                                    1, (char *[]) {name});
                        flb_metrics_sum(2,
                                        diff, f_ins->metrics);
                        flb_metrics_sum(4,
                                        dropped_size, f_ins->metrics);
                    }
                    in_records = out_records;
                    ic->total_records = pre_records + in_records;
                }
                if (ic->trace) {
                    flb_chunk_trace_filter(ic->trace, (void *)f_ins, &tm_start, &tm_finish, out_buf, out_size);
                }
            }
        }
    }
    *out_data = work_data;
    *out_bytes = work_size;
    flb_free(ntag);
}
