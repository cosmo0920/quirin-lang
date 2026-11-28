size_t flb_input_chunk_set_limits(struct flb_input_instance *in)
{
    int mem_limit_cleared;
    int rate_gate_was_paused;
    int storage_limit_cleared;
    size_t total;
    total = flb_input_chunk_total_size(in);
    in->mem_chunks_size = total;
    mem_limit_cleared = 0;
    rate_gate_was_paused = (in->rate_gate_status == 0);
    storage_limit_cleared = 0;
    if (flb_input_chunk_is_mem_overlimit(in) == 0 &&
        in->config->is_running == 1 &&
        in->config->is_ingestion_active == 1 &&
        in->mem_buf_status == 0) {
        in->mem_buf_status = 1;
        mem_limit_cleared = 1;
    }
    if (flb_input_chunk_is_storage_overlimit(in) == 0 &&
        in->config->is_running == 1 &&
        in->config->is_ingestion_active == 1 &&
        in->storage_buf_status == 0) {
        in->storage_buf_status = 1;
        storage_limit_cleared = 1;
    }
    flb_input_rate_gate_maybe_resume(in);
    if ((mem_limit_cleared == 1 || storage_limit_cleared == 1) &&
        rate_gate_was_paused == 0 &&
        in->rate_gate_status == 1 &&
        in->mem_buf_status == 1 &&
        in->storage_buf_status == 1 &&
        in->config->is_running == 1 &&
        in->config->is_ingestion_active == 1) {
        flb_input_resume(in);
        if (mem_limit_cleared == 1) {
            if (flb_log_check(3)) flb_log_print(3, ((void*)0), 0, "[input] %s resume (mem buf overlimit - buf size %zuB now below limit %zuB)", flb_input_name(in), in->mem_chunks_size, in->mem_buf_limit);
        }
        else {
            if (flb_log_check(3)) flb_log_print(3, ((void*)0), 0, "[input] %s resume (storage buf overlimit %zu/%zu)", flb_input_name(in), ((struct flb_storage_input *) in->storage)->cio->total_chunks_up, ((struct flb_storage_input *) in->storage)->cio->max_chunks_up);
        }
    }
    return total;
}

static inline int flb_input_chunk_protect(struct flb_input_instance *i, size_t just_written_size)
{
    struct flb_storage_input *storage = i->storage;
    if (flb_input_chunk_is_storage_overlimit(i) == 1) {
        if (flb_log_check(2)) flb_log_print(2, ((void*)0), 0, "[input] %s paused (storage buf overlimit %zu/%zu)", flb_input_name(i), storage->cio->total_chunks_up, storage->cio->max_chunks_up);
        flb_input_pause(i);
        i->storage_buf_status = 0;
        return 1;
    }
    if (flb_input_rate_gate_protect(i) == 1) {
        return 1;
    }
    if (storage->type == 0) {
        return 0;
    }
    if (flb_input_chunk_is_mem_overlimit(i) == 1) {
        if (i->storage_type == 10) {
            return 0;
        }
        if (flb_log_check(2)) flb_log_print(2, ((void*)0), 0, "[input] %s paused (mem buf overlimit - event of size %zuB exceeded limit %zu to %zuB)", flb_input_name(i), just_written_size, i->mem_buf_limit, i->mem_chunks_size);
        flb_input_pause(i);
        i->mem_buf_status = 0;
        return 1;
    }
    return 0;
}

static int input_chunk_append_raw(struct flb_input_instance *in,
                                  int event_type,
                                  size_t n_records,
                                  const char *tag, size_t tag_len,
                                  const void *buf, size_t buf_size)
{
    int ret;
    int total_records_start;
    int set_down = 0;
    int min;
    int new_chunk = 0;
    uint64_t ts;
    char *name;
    size_t dropped_chunks;
    size_t dropped_bytes;
    size_t content_size;
    ssize_t real_diff;
    ssize_t real_size;
    ssize_t pre_real_size;
    struct flb_input_chunk *ic;
    struct flb_storage_input *si;
    void *filtered_data_buffer;
    size_t filtered_data_size;
    void *final_data_buffer;
    size_t final_data_size;
    if (in->storage_type == 10) {
        ret = flb_input_chunk_is_mem_overlimit(in);
        if (ret) {
            dropped_chunks = 0;
            dropped_bytes = 0;
            ret = memrb_input_chunk_release_space(in, buf_size,
                                                  &dropped_chunks, &dropped_bytes);
            if (dropped_chunks > 0 || dropped_bytes > 0) {
                ts = cfl_time_now();
                name = (char *) flb_input_name(in);
                cmt_counter_add(in->cmt_memrb_dropped_chunks, ts,
                                dropped_chunks, 1, (char *[]) {name});
                cmt_counter_add(in->cmt_memrb_dropped_bytes, ts,
                                dropped_bytes, 1, (char *[]) {name});
            }
            if (ret != 0) {
                return -1;
            }
        }
    }
    if (flb_input_paused(in) == 1 &&
        (in->config->is_shutting_down == 0 ||
         (in->flags & 8192) == 0)) {
        if (flb_log_check(4)) flb_log_print(4, ((void*)0), 0, "[input chunk] %s is paused, cannot append records", flb_input_name(in));
        return -1;
    }
    if (buf_size == 0) {
        if (flb_log_check(4)) flb_log_print(4, ((void*)0), 0, "[input chunk] skip ingesting data with 0 bytes");
        return -1;
    }
    if (tag && tag_len > 0 && memchr(tag, '\0', tag_len) != ((void*)0)) {
        if (flb_log_check_level(in->log_level, 4)) if (flb_log_suppress_check(in->log_suppress_interval, "tag contains a NUL byte, truncating it") == 0) flb_log_print(4, ((void*)0), 0, "[input:%s:%s] " "tag contains a NUL byte, truncating it", in->p->name, flb_input_name(in));
        tag_len = strnlen(tag, tag_len);
    }
    if (!tag || tag_len == 0) {
        if (in->tag && in->tag_len > 0) {
            tag = in->tag;
            tag_len = in->tag_len;
        }
        else {
            tag = in->name;
            tag_len = strlen(in->name);
        }
    }
    ic = input_chunk_get(in, event_type, tag, tag_len, buf_size, &set_down);
    if (!ic) {
        if (flb_log_check(1)) flb_log_print(1, ((void*)0), 0, "[input chunk] no available chunk");
        return -1;
    }
    if (flb_input_chunk_get_size(ic) == 0) {
        new_chunk = 1;
    }
    ret = flb_input_chunk_is_up(ic);
    if (ret == 0) {
        ret = cio_chunk_up_force(ic->chunk);
        if (ret == -1) {
            if (flb_log_check(1)) flb_log_print(1, ((void*)0), 0, "[input chunk] cannot retrieve temporary chunk");
            return -1;
        }
        set_down = 1;
    }
    if (new_chunk == 1) {
        pre_real_size = 0;
    }
    else {
        pre_real_size = flb_input_chunk_get_real_size(ic);
    }
    if (event_type == 0 && n_records == 0) {
        n_records = flb_mp_count_log_records(buf, buf_size);
    }
    total_records_start = ic->total_records;
    ic->added_records = n_records;
    ic->total_records += n_records;
    flb_chunk_trace_do_input(ic);
    if (ic->total_records > 0) {
        ts = cfl_time_now();
        cmt_counter_add(in->cmt_records, ts, ic->added_records,
                        1, (char *[]) {(char *) flb_input_name(in)});
        if (event_type == 0) {
            update_logs_tag_records_metrics(in, ts, ic->added_records, tag, tag_len);
        }
        cmt_counter_add(in->cmt_bytes, ts, buf_size,
                        1, (char *[]) {(char *) flb_input_name(in)});
        flb_input_rate_update(in, ts, ic->added_records, buf_size);
        flb_metrics_sum(0, ic->added_records, in->metrics);
        flb_metrics_sum(1, buf_size, in->metrics);
    }
    filtered_data_buffer = ((void*)0);
    final_data_buffer = (char *) buf;
    final_data_size = buf_size;
    if (event_type == 0) {
        flb_filter_do(ic,
                      buf, buf_size,
                      &filtered_data_buffer,
                      &filtered_data_size,
                      tag, tag_len,
                      in->config);
        final_data_buffer = filtered_data_buffer;
        final_data_size = filtered_data_size;
    }
    if (final_data_size > 0){
        ret = flb_input_chunk_write(ic,
                                    final_data_buffer,
                                    final_data_size);
    }
    else {
        ret = 0;
    }
    if (filtered_data_buffer != ((void*)0) &&
        filtered_data_buffer != buf) {
        flb_free(filtered_data_buffer);
    }
    if (ret != 0) {
        ic->added_records = 0;
        ic->total_records = total_records_start;
    }
    if (ret == -1) {
        if (flb_log_check(1)) flb_log_print(1, ((void*)0), 0, "[input chunk] error writing data from %s instance", flb_input_name(in));
        cio_chunk_tx_rollback(ic->chunk);
        if (set_down == 1) {
            cio_chunk_down(ic->chunk);
        }
        return -1;
    }
    content_size = cio_chunk_get_content_size(ic->chunk);
    if (flb_input_chunk_get_size(ic) == 0) {
        real_diff = 0;
    }
    if (content_size > 2048000) {
        cio_chunk_lock(ic->chunk);
    }
    if (content_size == 0) {
        flb_input_chunk_destroy(ic, 1);
        flb_input_chunk_set_limits(in);
        return 0;
    }
    else if (in->config->stream_processor_ctx &&
             ic->event_type == 0) {
        char *c_data;
        size_t c_size;
        cio_chunk_get_content(ic->chunk, &c_data, &c_size);
        flb_sp_do(in->config->stream_processor_ctx,
                  in,
                  tag, tag_len,
                  c_data + ic->stream_off, c_size - ic->stream_off);
        ic->stream_off += (c_size - ic->stream_off);
    }
    if (set_down == 1) {
        cio_chunk_down(ic->chunk);
    }
    if (in->routable == 0) {
        flb_input_chunk_destroy(ic, 1);
        return 0;
    }
    flb_input_chunk_set_limits(in);
    si = (struct flb_storage_input *) in->storage;
    if (flb_input_chunk_is_mem_overlimit(in) == 1 &&
        si->type == 0) {
        if (cio_chunk_is_up(ic->chunk) == !0) {
            content_size = cio_chunk_get_content_size(ic->chunk);
            min = (2048000 * 0.01);
            if (2048000 - content_size < min) {
                cio_chunk_down(ic->chunk);
            }
        }
    }
    real_size = flb_input_chunk_get_real_size(ic);
    if (real_size >= 0 && pre_real_size >= 0) {
        real_diff = real_size - pre_real_size;
    }
    else {
        real_diff = 0;
    }
    if (real_diff != 0) {
        if (flb_log_check(5)) flb_log_print(5, "src/flb_input_chunk.c", 3589, "[input chunk] update output instances with new chunk size diff=%zd, records=%zu, input=%s", real_diff, n_records, flb_input_name(in));
        flb_input_chunk_update_output_instances(ic, real_diff);
    }
    if (ic->trace) {
        flb_chunk_trace_pre_output(ic->trace);
    }
    flb_input_chunk_protect(in, final_data_size);
    return 0;
}
