// SPDX-License-Identifier: Apache-2.0
// Acceptance case 1 (ATS2 review): the SDS printf prototypes at Fluent Bit
// 046accf6 (`cfl_sds.h`, `flb_sds.h`), declared in the fixture so no hosted
// header is read. `__SIZE_TYPE__` keeps the `usize` position readable under
// LLP64 as under LP64 (docs/development/windows-types.md).
typedef __SIZE_TYPE__ size_t;
typedef char *cfl_sds_t;
typedef char *flb_sds_t;
cfl_sds_t cfl_sds_create(const char *str);
void cfl_sds_destroy(cfl_sds_t s);
cfl_sds_t cfl_sds_printf(cfl_sds_t *sds, const char *fmt, ...);
flb_sds_t flb_sds_create(const char *str);
flb_sds_t flb_sds_create_size(size_t size);
void flb_sds_destroy(flb_sds_t s);
flb_sds_t flb_sds_printf(flb_sds_t *sds, const char *fmt, ...);
flb_sds_t flb_sds_cat_utf8(flb_sds_t *sds, const char *str, int str_len);
size_t flb_sds_len(flb_sds_t s);
flb_sds_t sds_mutate_undeclared(flb_sds_t *sds);
void sds_peek(const char *s);
