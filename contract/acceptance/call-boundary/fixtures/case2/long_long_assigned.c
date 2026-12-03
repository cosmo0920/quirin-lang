// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2, positive: an object Clang types as a signed integer type at least as wide
// as `int` (`long long` is 64 bits on LP64 and LLP64 alike).
#include "rp.h"

void caller(void)
{
    void *p = q_alloc();
    long long rc;
    rc = rp_take(p);
    if (rc != 0)
        q_free(p);
}
