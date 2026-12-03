// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, invalid control: the failure edge keeps `p` and never releases it.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    if (rp_take(p) != 0)
        return;
}
