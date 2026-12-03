// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, abstention: a copy tested after the original changed. The copy still
// holds the result, but no admitted form reads a copy.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    int rc = rp_take(p);
    int copy = rc;
    rc = 1;
    if (copy != 0)
        q_free(p);
}
