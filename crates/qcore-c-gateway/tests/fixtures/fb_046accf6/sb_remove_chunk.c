static void sb_remove_chunk_from_segregated_backlog(struct cio_chunk *target_chunk,
                                                    struct sb_out_queue *backlog,
                                                    int destroy)
{
    struct mk_list *chunk_iterator_tmp;
    struct mk_list *chunk_iterator;
    struct sb_out_chunk *chunk;
    for (chunk_iterator = (&backlog->chunks)->next, chunk_iterator_tmp = chunk_iterator->next; chunk_iterator != (&backlog->chunks); chunk_iterator = chunk_iterator_tmp, chunk_iterator_tmp = chunk_iterator->next) {
        chunk = ({ const typeof( ((struct sb_out_chunk *)0)->_head ) *__mptr = (chunk_iterator); (struct sb_out_chunk *)( (char *)__mptr - __builtin_offsetof(struct sb_out_chunk, _head) );});
        if (chunk->chunk == target_chunk) {
            mk_list_del(&chunk->_head);
            if (chunk->size > backlog->ins->fs_backlog_chunks_size) {
                if (flb_log_check(2)) flb_log_print(2, ((void*)0), 0, "[storage backlog] filesystem chunk accounting underflow for " "output %s: current=%zu, subtract=%zu; resetting to zero", flb_output_name(backlog->ins), backlog->ins->fs_backlog_chunks_size, chunk->size);
                backlog->ins->fs_backlog_chunks_size = 0;
            }
            else {
                backlog->ins->fs_backlog_chunks_size -= chunk->size;
            }
            if (destroy) {
                sb_destroy_chunk(chunk);
            }
            break;
        }
    }
}
