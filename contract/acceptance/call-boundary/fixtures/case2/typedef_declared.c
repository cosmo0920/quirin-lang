// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, abstention: rule 11r(10)'s lexical check refuses a typedef name in the
// declaration form, although `status_t` is `int`.
#include "rp.h"

typedef int status_t;

void caller(void)
{
    void *p = q_alloc();
    status_t rc = rp_take(p);
    if (rc != 0)
        q_free(p);
}
