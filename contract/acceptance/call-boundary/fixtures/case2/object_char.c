// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2 (r117 stored-object control), invalid control: `char` holds 0 for a returned 256 (kept), so a kept `p`
// leaks. 8 bits on every model; either signedness loses `int` values.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    char rc;
    rc = rp_take(p);
    if (rc != 0)
        q_free(p);
}
