// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, positive: the initialized declaration tested next (rule 11r(10)).
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    int rc = rp_take(p);
    if (rc != 0)
        q_free(p);
}
