/* SPDX-License-Identifier: Apache-2.0 */
/* Card QVI9 negative fixture: static inline wrapper touches sealed subject p before returning rc. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void *qv_alloc(void);
void qv_free(void *p);
int qv_take(void *ctx, void *p);

static inline int wrap_take_touch(void *ctx, void *p) {
    int rc = qv_take(ctx, p);
    qv_free(p);
    return rc;
}

int subject_inline_alias_touch(void *ctx) {
    void *p = qv_alloc();
    int rc = wrap_take_touch(ctx, p);
    if (rc != 0) {
        qv_free(p);
    }
    return rc;
}
