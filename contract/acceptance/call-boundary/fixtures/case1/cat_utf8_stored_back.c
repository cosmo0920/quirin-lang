// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, positive: `flb_sds_cat_utf8`, tested and stored back.
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create("a");
    flb_sds_t tmp;
    if (!s)
        return -1;
    tmp = flb_sds_cat_utf8(&s, v, 3);
    if (!tmp) {
        flb_sds_destroy(s);
        return -1;
    }
    s = tmp;
    flb_sds_destroy(s);
    return 0;
}
