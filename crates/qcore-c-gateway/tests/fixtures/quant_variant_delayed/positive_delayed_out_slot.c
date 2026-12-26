/* SPDX-License-Identifier: Apache-2.0 */
/* Card QV10 positive fixture: delayed test on conditional out-slot allocation. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void qv_free(void *p);
void qv_log(const char *msg);
int qv_alloc_out(void *ctx, void **out_p);

int subject_delayed_out_slot(void *ctx) {
    void *buf = (void *)0;
    int rc = qv_alloc_out(ctx, &buf);
    qv_log("alloc");
    if (rc == 0) {
        qv_free(buf);
    }
    return rc;
}
