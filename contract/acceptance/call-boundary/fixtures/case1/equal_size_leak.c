// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, invalid control: on the NULL arm `t` is released twice and the slot's
// string not at all: as many releases as duties, the wrong identities.
#include "sds.h"

int caller(const char *v)
{
    flb_sds_t s = flb_sds_create_size(64);
    flb_sds_t t;
    flb_sds_t tmp;
    if (!s)
        return -1;
    t = flb_sds_create("b");
    if (!t) {
        flb_sds_destroy(s);
        return -1;
    }
    tmp = flb_sds_printf(&s, "%s ", v);
    if (!tmp) {
        flb_sds_destroy(t);
        flb_sds_destroy(t);
        return -1;
    }
    s = tmp;
    flb_sds_destroy(s);
    flb_sds_destroy(t);
    return 0;
}
