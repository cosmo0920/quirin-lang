// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, abstention: the result passed straight to a reader that
// accepts NULL (`sds_peek`). Valid under the declarations; the nested call is
// outside the resource projection.
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create_size(64);
    if (!s)
        return -1;
    sds_peek(flb_sds_printf(&s, "%s ", v));
    flb_sds_destroy(s);
    return 0;
}
