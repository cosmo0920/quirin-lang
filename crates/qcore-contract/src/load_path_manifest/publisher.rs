// SPDX-License-Identifier: Apache-2.0

//! Publisher authority comes from the extending catalog, independently of
//! the provider's files and the signed release. The operator still reviews
//! one exact release. A trusted publisher cannot install its own updates.

use super::ProviderAdmission;
use ed25519_dalek::{Signature, VerifyingKey};
use qcore_schemas::sha256_hex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PublisherKey {
    #[serde(rename = "crate")]
    owner: String,
    ed25519: String,
}

/// Evidence retained in the admission, selection and audit report. The
/// fingerprint identifies the verified key but is never itself a trust root.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PublisherSignature {
    pub ed25519_sha256: String,
    pub signature: String,
}

fn decode<const N: usize>(hex: &str, kind: &str) -> Result<[u8; N], String> {
    if hex.len() != N * 2 || !hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(format!(
            "expected {N} bytes of lowercase hex for Ed25519 {kind}"
        ));
    }
    let mut result = [0; N];
    for (i, byte) in result.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|e| e.to_string())?;
    }
    Ok(result)
}

fn public_key(hex: &str) -> Result<VerifyingKey, String> {
    VerifyingKey::from_bytes(&decode(hex, "publisher key")?)
        .ok()
        .filter(|key| !key.is_weak())
        .ok_or_else(|| "invalid or weak Ed25519 publisher key".to_string())
}

// A list avoids the silent last-writer-wins behavior of a JSON map with
// repeated keys. Unused keys may stay pinned across release removal.
pub(super) fn keyring(keys: Vec<PublisherKey>) -> Result<BTreeMap<String, VerifyingKey>, String> {
    let mut ring = BTreeMap::new();
    for PublisherKey { owner, ed25519 } in keys {
        if !owner.starts_with("quirin-provider-") || owner == "quirin-provider-" {
            return Err(format!("invalid publisher key owner `{owner}`"));
        }
        if ring.insert(owner.clone(), public_key(&ed25519)?).is_some() {
            return Err(format!("duplicate publisher key for `{owner}`"));
        }
    }
    Ok(ring)
}

impl ProviderAdmission {
    /// Canonical Ed25519 message. Sorted maps and compact tuple encoding
    /// bind the full release identity, including an absent lock. The local
    /// staging path, review reason, and signature are not publisher inputs.
    ///
    /// # Errors
    /// Returns a serialization error if a release cannot be encoded.
    pub fn signing_payload(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&(
            "quirin.provider-release.ed25519/v1",
            &self.owner,
            &self.version,
            &self.settings_sha256,
            &self.modules_sha256,
            &self.lock_sha256,
            &self.packages,
        ))
        .map_err(|e| e.to_string())
    }

    /// Verify the detached signature against an independently selected key.
    /// The load path repeats verification using its own owner-key mapping.
    ///
    /// # Errors
    /// Refuses invalid keys, signatures and releases.
    pub fn authenticate(self, key: &str, signature: &str) -> Result<Self, String> {
        self.verify_publisher(&public_key(key)?, signature)
    }

    pub(super) fn verify_publisher(
        mut self,
        key: &VerifyingKey,
        signature: &str,
    ) -> Result<Self, String> {
        let sig = Signature::from_bytes(&decode(signature, "signature")?);
        key.verify_strict(&self.signing_payload()?, &sig)
            .map_err(|_| format!("publisher signature does not authenticate `{}`", self.owner))?;
        self.publisher = Some(PublisherSignature {
            ed25519_sha256: sha256_hex(key.as_bytes()),
            signature: signature.to_owned(),
        });
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::fmt::Write;

    fn hex(bytes: &[u8]) -> String {
        let mut out = String::new();
        for byte in bytes {
            write!(out, "{byte:02x}").unwrap();
        }
        out
    }

    #[test]
    fn release_payload_is_portable_and_binds_every_signed_field() {
        // Short stand-ins make the complete encoding visible. No file names
        // relative to the operator, catalog policy or signature are signed.
        let pin: ProviderAdmission = serde_json::from_str(
            r#"{
            "crate": "quirin-provider-acme",
            "version": "1.0.0",
            "settings": "stage/settings.json",
            "reason": "local review",
            "settings_sha256": "s",
            "modules_sha256": {"z.qv":"z", "a.qv":"a"},
            "lock_sha256": null,
            "packages": {"check":{"plugin_id":"acme.id","package_version":"2","package_digest":"d"}}
        }"#,
        )
        .unwrap();
        let payload = pin.signing_payload().unwrap();
        assert_eq!(payload, br#"["quirin.provider-release.ed25519/v1","quirin-provider-acme","1.0.0","s",{"a.qv":"a","z.qv":"z"},null,{"check":{"plugin_id":"acme.id","package_version":"2","package_digest":"d"}}]"#);
        let seed = SigningKey::from_bytes(&[7; 32]);
        let key = hex(seed.verifying_key().as_bytes());
        let sig = hex(&seed.sign(&payload).to_bytes());
        let mut local = pin.clone().authenticate(&key, &sig).unwrap();
        local.settings = "other/settings.json".into();
        local.reason = "second review".into();
        assert_eq!(local.signing_payload().unwrap(), payload);
        for field in [
            "crate",
            "version",
            "settings_sha256",
            "module",
            "lock",
            "plugin_id",
            "package_version",
            "package_digest",
        ] {
            let mut modified = serde_json::to_value(&pin).unwrap();
            let target = match field {
                "module" => &mut modified["modules_sha256"]["z.qv"],
                "lock" => &mut modified["lock_sha256"],
                "plugin_id" | "package_version" | "package_digest" => {
                    &mut modified["packages"]["check"][field]
                }
                _ => &mut modified[field],
            };
            *target = "replaced".into();
            let changed: ProviderAdmission = serde_json::from_value(modified).unwrap();
            assert!(changed.authenticate(&key, &sig).is_err(), "{field}");
        }
    }
}
