// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, positive: independent disjoint work between the store and the test;
// it must not alter the result generation.
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create_size(64);
    flb_sds_t tmp;
    int n = 0;
    if (!s)
        return -1;
    tmp = flb_sds_printf(&s, "%s ", v);
    n = n + 1;
    if (!tmp) {
        flb_sds_destroy(s);
        return -1;
    }
    s = tmp;
    flb_sds_destroy(s);
    return n;
}
