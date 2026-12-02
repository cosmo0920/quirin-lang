// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2 (r117 stored-object control), abstention: `_Bool rc != 0` holds exactly when the result is nonzero, but
// rule 11r(11) reads only an object holding every `int`.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    _Bool rc;
    rc = rp_take(p);
    if (rc != 0)
        q_free(p);
}
