// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, positive: independent disjoint work between the store and the test;
// it must not alter the result generation.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    int x;
    int rc = rp_take(p);
    x = 0;
    if (rc != 0)
        q_free(p);
    (void)x;
}
