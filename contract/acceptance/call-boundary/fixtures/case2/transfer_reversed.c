// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, invalid control: released on the edge where custody was transferred.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    if (rp_take(p) == 0)
        q_free(p);
}
