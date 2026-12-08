# MISSING-CONTRACTS-53-OPENSSL-ERR-BN-PROVIDER prediction

Written after the probe (`8a1800ea3`) and before the semantic commit, on base
`36efb14d0`. This is a prediction, not a measurement.

The card declares six of the row's ten OpenSSL functions in
`quirin-provider-openssl`, in the crate's own form (family modules,
flexible, version-ranged and bound to the crate's checker): `ERR_get_error`,
`BN_free`, `EVP_md5`, `EVP_default_properties_is_fips_enabled`,
`SSL_state_string_long` and `X509_STORE_add_cert`. It omits four fail-closed:
`OSSL_PROVIDER_try_load`, `BIO_new_mem_buf`, `RAND_bytes` and
`OPENSSL_thread_stop`. It changes no analyser code.

The crate is not on `providers/contract-load-path.json`. Its declarations are
loaded only through the generated user load path
`providers/user-crates-load-path.json`, behind the plugin firewall, where a
checker `Safe` is `Pending` (`plugin-claim-uncertified`). Routes that read the
shipped load path therefore cannot see these declarations.

The probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)) found that none of the
eight fluent-bit-system units calls any of the ten candidates. No system row
can move:

```measure-prediction
route system
none
```

This card does not run opt-in current; the integrator measures it once for
the whole batch. Opt-in current reads the shipped load path, so no row there
should move either. Under the user load path, a caller row blocked only by one
of the six declared calls could move from Unknown to Pending, never to Safe.
The calling units are `src/flb_hmac.c`, `src/flb_hash.c`, `src/flb_crypto.c`,
`src/flb_fips.c` and `src/tls/openssl.c`. None of the six returns an owned result, and only `BN_free`
releases, so no new leak candidate is expected. A `BN_free` of a pointer the
caller never acquired through a declaration is a release of an untracked
value.
