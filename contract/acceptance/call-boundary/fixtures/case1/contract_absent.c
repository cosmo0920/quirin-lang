// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1, abstention: the slot handed to a callee with no contract.
#include "sds.h"

int caller(void)
{
    flb_sds_t s = flb_sds_create_size(64);
    flb_sds_t tmp;
    if (!s)
        return -1;
    tmp = sds_mutate_undeclared(&s);
    if (!tmp) {
        flb_sds_destroy(s);
        return -1;
    }
    s = tmp;
    flb_sds_destroy(s);
    return 0;
}
