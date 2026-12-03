// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, invalid control: on the kept edge `r` is released twice and `p` not at
// all: as many releases as duties, the wrong identities.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    void *r = q_alloc();
    if (rp_take(p) != 0)
        q_free(r);
    q_free(r);
}
