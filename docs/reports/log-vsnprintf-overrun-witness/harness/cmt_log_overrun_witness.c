/* Native witness for LOG-VSNPRINTF-OVERRUN-WITNESS (cmetrics).
 *
 * Exercises the real, unmodified cmt_log_print() from the pinned Fluent Bit
 * source lib/cmetrics/src/cmt_log.c (26af7778b). The function writes
 *
 *     ret = vsnprintf(buf, CMT_LOG_BUF_SIZE - 1, fmt, args);  // buf[256]
 *     if (ret >= 0) { buf[ret] = '\0'; }                      // cmt_log.c:52
 *
 * vsnprintf returns the length the output WOULD have had (C99), not the number
 * of bytes written. A formatted message of 256 bytes or more makes ret >= 256,
 * so buf[ret] is a one-byte write past the end of the 256-byte stack array.
 *
 * This harness reproduces the exact production precondition (a cmt context with
 * log_cb set and a permitting log_level) and drives the real cmt_log_error()
 * macro, which the pinned library's own call sites use.
 *
 *   argv[1] == "overrun"  -> 300-byte message; expect ASan stack-buffer-overflow
 *   argv[1] == "control"  -> 100-byte message; expect clean exit (no report)
 */

#include <cmetrics/cmetrics.h>
#include <cmetrics/cmt_log.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* A real log callback. The production guard `if (!cmt->log_cb) return;` means
 * the overrun is only reached once this is non-NULL. We consume the message so
 * the compiler cannot elide the call. */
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
    struct cmt *cmt;
    char *payload;
    __SIZE_TYPE__ len;
    int overrun;

    if (argc < 2) {
        fprintf(stderr, "usage: %s overrun|control\n", argv[0]);
        return 2;
    }
    overrun = (strcmp(argv[1], "overrun") == 0);

    /* Same allocation shape as cmt_create(): calloc zero-fills the struct, so
     * every field (including log_cb) starts NULL. We then set exactly the two
     * fields cmt_log_print reads. */
    cmt = calloc(1, sizeof(struct cmt));
    if (cmt == NULL) {
        return 2;
    }
    cmt->log_cb = witness_log_cb;      /* satisfy the early-return guard */
    cmt->log_level = CMT_LOG_TRACE;    /* 5: accept the ERROR (1) message */

    /* 300 >= 256 drives buf[ret] out of bounds; 100 < 255 stays in bounds. */
    len = overrun ? (__SIZE_TYPE__) 300 : (__SIZE_TYPE__) 100;
    payload = malloc(len + 1);
    if (payload == NULL) {
        free(cmt);
        return 2;
    }
    memset(payload, 'A', len);
    payload[len] = '\0';

    fprintf(stderr, "[witness] cmt mode=%s payload_len=%zu buf_size=%d\n",
            overrun ? "overrun" : "control", (size_t) len, CMT_LOG_BUF_SIZE);
    fflush(stderr);

    /* Real public call path used by the pinned library's own call sites. */
    cmt_log_error(cmt, "%s", payload);

    fprintf(stderr, "[witness] returned from cmt_log_error (no overrun detected)\n");

    free(payload);
    free(cmt);
    return 0;
}
