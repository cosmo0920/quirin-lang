// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, invalid control: the direct spelling of the spanning guard.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    if (rp_take(p) >= 0)
        q_free(p);
}
