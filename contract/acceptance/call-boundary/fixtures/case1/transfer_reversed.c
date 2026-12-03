// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, invalid control: the result handed back on the NULL arm, so the slot's
// string is lost there.
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create_size(64);
    flb_sds_t tmp;
    if (!s)
        return -1;
    tmp = flb_sds_printf(&s, "%s ", v);
    if (!tmp) {
        s = tmp;
        return -1;
    }
    flb_sds_destroy(s);
    return 0;
}
