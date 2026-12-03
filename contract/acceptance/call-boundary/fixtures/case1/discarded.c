// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, positive: the result discarded (rule 12x's bounded reading).
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create_size(64);
    if (!s)
        return -1;
    flb_sds_printf(&s, "%s ", v);
    flb_sds_destroy(s);
    return 0;
}
