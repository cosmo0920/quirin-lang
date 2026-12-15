/* Native witness for LOG-VSNPRINTF-OVERRUN-WITNESS (ctraces).
 *
 * Exercises the real, unmodified ctr_log_print() from the pinned Fluent Bit
 * source lib/ctraces/src/ctr_log.c (26af7778b). It has the identical shape to
 * cmt_log_print:
 *
 *     ret = vsnprintf(buf, CTR_LOG_BUF_SIZE - 1, fmt, args);  // buf[256]
 *     if (ret >= 0) { buf[ret] = '\0'; }                      // ctr_log.c:49
 *
 * See cmt_log_overrun_witness.c for the mechanism. Same argv contract.
 */

#include <ctraces/ctraces.h>
#include <ctraces/ctr_log.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void witness_log_cb(void *ctx, int level, const char *file, int line,
                           const char *msg)
{
    volatile __SIZE_TYPE__ consumed;

    (void) ctx;
    (void) level;
    (void) file;
    (void) line;

    consumed = strlen(msg);
    (void) consumed;
}

int main(int argc, char **argv)
{
    struct ctrace *ctr;
    char *payload;
    __SIZE_TYPE__ len;
    int overrun;

    if (argc < 2) {
        fprintf(stderr, "usage: %s overrun|control\n", argv[0]);
        return 2;
    }
    overrun = (strcmp(argv[1], "overrun") == 0);

    ctr = calloc(1, sizeof(struct ctrace));
    if (ctr == NULL) {
        return 2;
    }
    ctr->log_cb = witness_log_cb;
    ctr->log_level = CTR_LOG_TRACE;

    len = overrun ? (__SIZE_TYPE__) 300 : (__SIZE_TYPE__) 100;
    payload = malloc(len + 1);
    if (payload == NULL) {
        free(ctr);
        return 2;
    }
    memset(payload, 'A', len);
    payload[len] = '\0';

    fprintf(stderr, "[witness] ctr mode=%s payload_len=%zu buf_size=%d\n",
            overrun ? "overrun" : "control", (size_t) len, CTR_LOG_BUF_SIZE);
    fflush(stderr);

    ctr_log_error(ctr, "%s", payload);

    fprintf(stderr, "[witness] returned from ctr_log_error (no overrun detected)\n");

    free(payload);
    free(ctr);
    return 0;
}
