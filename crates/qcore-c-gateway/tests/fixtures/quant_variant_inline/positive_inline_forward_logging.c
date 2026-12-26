/* SPDX-License-Identifier: Apache-2.0 */
/* Card QVI9 positive fixture: static inline wrapper forwarding with neutral logging. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void *qv_alloc(void);
void qv_free(void *p);
void qv_log(const char *msg);
int qv_take(void *ctx, void *p);

static inline int wrap_take(void *ctx, void *p) {
    int rc = qv_take(ctx, p);
    qv_log("wrap");
    return rc;
}

int subject_inline_forward_logging(void *ctx) {
    void *p = qv_alloc();
    int rc = wrap_take(ctx, p);
    qv_log("caller");
    if (rc != 0) {
        qv_free(p);
    }
    return rc;
}
