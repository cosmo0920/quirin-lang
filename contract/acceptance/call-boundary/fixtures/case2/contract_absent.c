// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, abstention: the callee has no contract.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    if (rp_take_undeclared(p) != 0)
        q_free(p);
}
