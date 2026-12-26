/* SPDX-License-Identifier: Apache-2.0 */
/* Card QV10 negative fixture: overwriting rc witness before opening variant. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void *qv_alloc(void);
void qv_free(void *p);
int qv_take(void *ctx, void *p);

int subject_rc_overwrite_while_sealed(void *ctx) {
    void *p = qv_alloc();
    int rc = qv_take(ctx, p);
    rc = 0;
    if (rc != 0) {
        qv_free(p);
    }
    return rc;
}
