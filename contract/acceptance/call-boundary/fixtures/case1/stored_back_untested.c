// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, invalid control: stored back without the test; a NULL result loses the
// slot's string.
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create_size(64);
    flb_sds_t tmp;
    if (!s)
        return -1;
    tmp = flb_sds_printf(&s, "%s ", v);
    s = tmp;
    flb_sds_destroy(s);
    return 0;
}
