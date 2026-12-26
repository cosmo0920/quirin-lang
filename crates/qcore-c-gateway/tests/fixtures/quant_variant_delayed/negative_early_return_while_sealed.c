/* SPDX-License-Identifier: Apache-2.0 */
/* Card QV10 negative fixture: early return on a path where variant is still sealed. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void *qv_alloc(void);
void qv_free(void *p);
int qv_take(void *ctx, void *p);

int subject_early_return_while_sealed(void *ctx, int flag) {
    void *p = qv_alloc();
    int rc = qv_take(ctx, p);
    if (flag) {
        return -1;
    }
    if (rc != 0) {
        qv_free(p);
    }
    return rc;
}
