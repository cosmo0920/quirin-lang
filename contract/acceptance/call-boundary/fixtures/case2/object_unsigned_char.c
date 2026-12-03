// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2 (r117 stored-object control), invalid control: `unsigned char` holds 0 for a returned 256 (kept); 8 bits
// on every model.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    unsigned char rc;
    rc = rp_take(p);
    if (rc != 0)
        q_free(p);
}
