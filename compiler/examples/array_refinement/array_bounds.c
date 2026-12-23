// SPDX-License-Identifier: Apache-2.0
//
// Example of Quirin's decidable array-size refinement checking on C code
// (`c.array.refinement.v1`).
//
// - `copy_env_value`: `sizeof(tmp)` upper-bound guard + `v_len <= 0` lower-bound
//   guard narrows `v_len` to `[1, 4095]`, proving `tmp[v_len] = '\0'` in bounds.
// - `copy_ipv6_host`: unsigned `__SIZE_TYPE__` (`lo = 0`) + `len < 46` narrows
//   `len` to `[0, 45]`, proving `addr_buf[len] = '\0'` in bounds.
// - `unguarded_vsnprintf`: `vsnprintf` can return `>= sizeof(buf)` on truncation;
//   checking only `ret >= 0` leaves `hi = None`, so Quirin keeps `buf[ret] = '\0'`
//   as `Unknown` (fail-closed) rather than silently clearing a real stack overflow.

int vsnprintf_stub(char *buf, __SIZE_TYPE__ cap);

void copy_env_value(int v_len) {
    char tmp[4096];
    if (v_len <= 0 || v_len >= (int)sizeof(tmp)) {
        return;
    }
    tmp[v_len] = '\0';
}

void copy_ipv6_host(__SIZE_TYPE__ len) {
    char addr_buf[46];
    if (len < 46) {
        addr_buf[len] = '\0';
    }
}

void unguarded_vsnprintf(void) {
    char buf[256];
    int ret = vsnprintf_stub(buf, 255);
    if (ret >= 0) {
        buf[ret] = '\0';
    }
}
