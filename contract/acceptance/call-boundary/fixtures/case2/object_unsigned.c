// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2 (r117 stored-object control), abstention: `unsigned rc != 0` holds exactly when the `int` result is
// nonzero (32 bits on every model), so the reading would be right, but
// rule 11r(11) reads only an object holding every `int`.
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    unsigned rc;
    rc = rp_take(p);
    if (rc != 0)
        q_free(p);
}
