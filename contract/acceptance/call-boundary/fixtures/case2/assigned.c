// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, positive: the assignment form tested next.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    int rc;
    rc = rp_take(p);
    if (rc != 0)
        q_free(p);
}
