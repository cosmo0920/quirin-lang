// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, positive: the result read untested by a reader that
// accepts NULL (`sds_peek`) before the slot changes. Valid under the
// declarations: the result is NULL or the slot's own string, still live.
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create_size(64);
    flb_sds_t tmp;
    if (!s)
        return -1;
    tmp = flb_sds_printf(&s, "%s ", v);
    sds_peek(tmp);
    flb_sds_destroy(s);
    return 0;
}
