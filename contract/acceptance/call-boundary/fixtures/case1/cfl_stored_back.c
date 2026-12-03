// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, positive: the CFL spelling of the idiom (`cfl_sds_printf`).
#include "sds.h"

int caller(int n)
{
    cfl_sds_t s = cfl_sds_create("a");
    cfl_sds_t tmp;
    if (!s)
        return -1;
    tmp = cfl_sds_printf(&s, "%d", n);
    if (!tmp) {
        cfl_sds_destroy(s);
        return -1;
    }
    s = tmp;
    cfl_sds_destroy(s);
    return 0;
}
