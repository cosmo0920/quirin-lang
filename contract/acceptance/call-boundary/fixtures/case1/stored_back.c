// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, positive: `flb_task_running_print`'s idiom, tested and stored back.
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create_size(64);
    flb_sds_t tmp;
    if (!s)
        return -1;
    tmp = flb_sds_printf(&s, "%s ", v);
    if (!tmp) {
        flb_sds_destroy(s);
        return -1;
    }
    s = tmp;
    flb_sds_destroy(s);
    return 0;
}
