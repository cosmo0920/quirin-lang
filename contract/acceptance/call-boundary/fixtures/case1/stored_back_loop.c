// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, positive: the idiom inside `flb_task_running_print`'s loop.
#include "sds.h"

int caller(int n)
{
    flb_sds_t s = flb_sds_create_size(64);
    flb_sds_t tmp;
    int i;
    if (!s)
        return -1;
    for (i = 0; i < n; i++) {
        tmp = flb_sds_printf(&s, "%d ", i);
        if (!tmp) {
            flb_sds_destroy(s);
            return -1;
        }
        s = tmp;
    }
    flb_sds_destroy(s);
    return 0;
}
