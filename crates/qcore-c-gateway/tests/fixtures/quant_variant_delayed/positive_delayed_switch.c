/* SPDX-License-Identifier: Apache-2.0 */
/* Card QV10 positive fixture: delayed switch dispatch on sealed rc. */
/* Windows-types compliant (LLP64/LP64): no hosted headers, no plain long. */

void *qv_alloc(void);
void qv_free(void *p);
void qv_log(const char *msg);
int qv_take(void *ctx, void *p);

int subject_delayed_switch(void *ctx) {
    void *p = qv_alloc();
    int rc = qv_take(ctx, p);
    qv_log("sw");
    switch (rc) {
    case 0:
        break;
    default:
        qv_free(p);
        break;
    }
    return rc;
}
