// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, abstention: the call inside a connective is no accepted test.
#include "rp.h"

void caller(int c)
{
    void *p = q_alloc();
    if (c && rp_take(p) == 0)
        return;
    q_free(p);
}
