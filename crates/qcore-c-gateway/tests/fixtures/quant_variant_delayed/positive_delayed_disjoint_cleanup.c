/* SPDX-License-Identifier: Apache-2.0 */
/* Card QV10 positive fixture: disjoint cleanup between call and rc test. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void *qv_alloc(void);
void qv_free(void *p);
int qv_take(void *ctx, void *p);

int subject_delayed_disjoint_cleanup(void *ctx) {
    void *p = qv_alloc();
    void *other = qv_alloc();
    int rc = qv_take(ctx, p);
    qv_free(other);
    if (rc != 0) {
        qv_free(p);
    }
    return rc;
}
