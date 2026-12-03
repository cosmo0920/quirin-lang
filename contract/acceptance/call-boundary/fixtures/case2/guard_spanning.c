// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, invalid control: `>= 0` reaches the transferred class (0) and a kept one.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    int rc = rp_take(p);
    if (rc >= 0)
        q_free(p);
}
