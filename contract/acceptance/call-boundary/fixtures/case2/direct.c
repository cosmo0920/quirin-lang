// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, positive: the direct test.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    if (rp_take(p) != 0)
        q_free(p);
}
