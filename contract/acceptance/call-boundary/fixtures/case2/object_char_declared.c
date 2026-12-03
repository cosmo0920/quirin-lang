// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2 (r117 stored-object control), invalid control: the
// declaration form of `object_char.c`; `char` holds 0 for a returned 256.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    char rc = rp_take(p);
    if (rc != 0)
        q_free(p);
}
