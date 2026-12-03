// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2 (r117 stored-object control), invalid control: `_Bool` is never `< 0`, so `p` released by a negative
// return is released again. `_Bool` is 0 or 1 on every model.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    _Bool rc;
    rc = rp_release_on_error(p);
    if (rc < 0)
        return;
    q_free(p);
}
