// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, invalid control: the test removed; `p` is released after a transfer.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    int rc = rp_take(p);
    (void)rc;
    q_free(p);
}
