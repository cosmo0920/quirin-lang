// SPDX-License-Identifier: Apache-2.0
// Acceptance case 2 (ATS2 review): the synthetic `rp_*` and `q_*` callees
// (contracts.qv). No size, `long` or enumeration type appears at a contract
// position: every position is a pointer or `int`, the same on LP64 and LLP64.
void *q_alloc(void);
void q_free(void *p);
int rp_take(void *p);
int rp_release_on_error(void *p);
int rp_take_undeclared(void *p);
