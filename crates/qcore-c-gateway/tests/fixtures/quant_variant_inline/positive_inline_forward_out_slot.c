/* SPDX-License-Identifier: Apache-2.0 */
/* Card QVI9 positive fixture: static inline out-slot wrapper forwarded into switch(rc). */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void qv_free(void *p);
void qv_log(const char *msg);
int qv_alloc_out(void *ctx, void **out_p);

static inline int wrap_alloc_out(void *ctx, void **out_p) {
    int rc = qv_alloc_out(ctx, out_p);
    qv_log("alloc");
    return rc;
}

int subject_inline_forward_out_slot(void *ctx) {
    void *buf = (void *)0;
    int rc = wrap_alloc_out(ctx, &buf);
    qv_log("caller");
    switch (rc) {
    case 0:
        qv_free(buf);
        break;
    default:
        break;
    }
    return rc;
}
