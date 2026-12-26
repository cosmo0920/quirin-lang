/* SPDX-License-Identifier: Apache-2.0 */
/* Card QV10 positive fixture: neutral logging between call and rc test. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void *qv_alloc(void);
void qv_free(void *p);
void qv_log(const char *msg);
int qv_take(void *ctx, void *p);

int subject_delayed_logging(void *ctx) {
    void *p = qv_alloc();
    int rc = qv_take(ctx, p);
    qv_log("step");
    if (rc != 0) {
        qv_free(p);
    }
    return rc;
}
