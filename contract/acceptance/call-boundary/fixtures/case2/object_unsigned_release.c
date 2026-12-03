// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2 (r117 stored-object control), invalid control: `unsigned` is never `< 0`, so `p` released by a negative
// return is released again. 32 bits on every model.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    unsigned rc;
    rc = rp_release_on_error(p);
    if (rc < 0)
        return;
    q_free(p);
}
