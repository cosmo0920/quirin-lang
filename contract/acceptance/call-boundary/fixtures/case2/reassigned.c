// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, invalid control: the result reassigned between the store and the test;
// a kept `p` leaks.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    int rc = rp_take(p);
    rc = 0;
    if (rc != 0)
        q_free(p);
}
