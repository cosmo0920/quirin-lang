// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, invalid control: the result reassigned inside the test; a transferred
// `p` is released.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    int rc = rp_take(p);
    if ((rc = 1) != 0)
        q_free(p);
}
