/* SPDX-License-Identifier: Apache-2.0 */
/* Card QV10 negative fixture: touching/releasing subject while variant is sealed. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void *qv_alloc(void);
void qv_free(void *p);
void qv_log(const char *msg);
int qv_take(void *ctx, void *p);

int subject_alias_touch_while_sealed(void *ctx) {
    void *p = qv_alloc();
    int rc = qv_take(ctx, p);
    qv_free(p);
    if (rc != 0) {
        qv_log("failed");
    }
    return rc;
}
