// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, invalid control: a guard reaching both result classes; with a NULL
// result and a NULL `v` the slot is overwritten with NULL and its string
// leaks.
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create_size(64);
    flb_sds_t tmp;
    if (!s)
        return -1;
    tmp = flb_sds_printf(&s, "%s ", v);
    if (tmp || !v)
        s = tmp;
    flb_sds_destroy(s);
    return 0;
}
