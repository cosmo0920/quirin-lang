// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The build's half of the pin (card `W48-QRLIB-LINKAGE`, user decision 5):
//! immediately before linking, every file a generated manifest pins is hashed
//! again, and the linker is handed exactly the artifact the manifest names —
//! never a library search (`-l`), never another path.
//!
//! For an `ld` script the script is re-read and must name exactly the pinned
//! inputs, in order and with the same `AS_NEEDED` marks, each hashing to its
//! pinned digest. A dynamic link's runtime library is not hashed: the OS owns
//! it, and the manifest states its identity as a premise.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use qcore_core::ffi::{CheckedHeaderIdentity, FfiCertificate};
use qcore_core::native_library::{LinkageKind, NativeLibraryManifest};

use super::artifact::{TargetFacts, read_artifact, static_external_undefined};
use super::ld_script;

/// Why a link is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkRefusal {
    /// The manifest is a hand-written v1 one, with no linkage section.
    NotGenerated { library: String },
    /// A pinned file cannot be read.
    Unreadable { reference: String, reason: String },
    /// A pinned file's bytes no longer hash to the pinned digest.
    DigestMismatch {
        reference: String,
        pinned: String,
        measured: String,
    },
    /// The artifact's script no longer names exactly the pinned inputs.
    ScriptDiffers { reference: String, reason: String },
    /// The build asked to link a file other than the pinned artifact.
    OtherArtifact { pinned: String, requested: String },
    /// A static archive's transitive external undefined references could not
    /// be re-read or verified (card `W48-QRLIB-STATIC-REFERENCES`).
    StaticReferencesUnverifiable { reference: String, reason: String },
    /// A static manifest's declared `undefined` premises do not match the
    /// archive's actual transitive external undefined references (card
    /// `W48-QRLIB-STATIC-REFERENCES`).
    UndefinedReferencesMismatch {
        reference: String,
        declared: Vec<String>,
        measured: Vec<String>,
    },
    /// A checked FFI header cannot be read on disk at build time (card
    /// `W48-QR-FFI-HEADER-IDENTITY-AT-BUILD`).
    HeaderUnreadable {
        header: String,
        path: String,
        reason: String,
    },
    /// A checked FFI header's bytes on disk no longer hash to the SHA-256
    /// recorded at check time (card `W48-QR-FFI-HEADER-IDENTITY-AT-BUILD`).
    HeaderDigestChanged {
        header: String,
        path: String,
        checked: String,
        measured: String,
    },
}

impl fmt::Display for LinkRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotGenerated { library } => write!(
                f,
                "`{library}`'s manifest is a hand-written v1 manifest; a link is made only against a generated one"
            ),
            Self::Unreadable { reference, reason } => {
                write!(f, "the pinned file `{reference}` cannot be read: {reason}")
            }
            Self::DigestMismatch {
                reference,
                pinned,
                measured,
            } => write!(
                f,
                "the pinned file `{reference}` hashes to {measured}, not the pinned {pinned}; the build does not link a different artifact"
            ),
            Self::ScriptDiffers { reference, reason } => {
                write!(f, "the pinned script `{reference}` {reason}")
            }
            Self::OtherArtifact { pinned, requested } => write!(
                f,
                "the build asked to link `{requested}`, and the manifest pins `{pinned}`; only the pinned artifact is linked"
            ),
            Self::StaticReferencesUnverifiable { reference, reason } => write!(
                f,
                "the static archive `{reference}`'s undefined references cannot be verified: {reason}"
            ),
            Self::UndefinedReferencesMismatch {
                reference,
                declared,
                measured,
            } => write!(
                f,
                "the static archive `{reference}` has external undefined references {:?}, but the manifest declares {:?}; every pulled member's external undefined reference must be named as a premise",
                measured, declared
            ),
            Self::HeaderUnreadable {
                header,
                path,
                reason,
            } => write!(
                f,
                "the checked FFI header `{header}` (`{path}`) cannot be read at build time: {reason}"
            ),
            Self::HeaderDigestChanged {
                header,
                path,
                checked,
                measured,
            } => write!(
                f,
                "the checked FFI header `{header}` (`{path}`) hashes to {measured}, not the checked {checked}; the build refuses a header whose bytes changed after checking"
            ),
        }
    }
}

impl std::error::Error for LinkRefusal {}

/// A verified link: the one path to hand the linker, and every digest checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkPlan {
    pub library: String,
    /// The artifact's resolved path: the only library input of the link.
    pub input: PathBuf,
    /// `(reference, digest)` of every file verified, the artifact first.
    pub verified: Vec<(String, String)>,
}

fn digest(bytes: &[u8]) -> String {
    format!("sha256:{}", qcore_schemas::digest::sha256_hex(bytes))
}

/// Verify a generated manifest's pins against the files on disk.
///
/// `resolve` maps a recorded reference to the path it names (a relative
/// artifact against the manifest's own directory; a script input is absolute).
///
/// # Errors
///
/// A [`LinkRefusal`].
pub fn plan(
    manifest: &NativeLibraryManifest,
    resolve: &dyn Fn(&str) -> PathBuf,
) -> Result<LinkPlan, LinkRefusal> {
    let library = manifest.identity.library.clone();
    let Some(linkage) = &manifest.linkage else {
        return Err(LinkRefusal::NotGenerated { library });
    };
    let read = |reference: &str| -> Result<Vec<u8>, LinkRefusal> {
        std::fs::read(resolve(reference)).map_err(|error| LinkRefusal::Unreadable {
            reference: reference.to_owned(),
            reason: error.to_string(),
        })
    };
    let check = |reference: &str, bytes: &[u8], pinned: &str| -> Result<(), LinkRefusal> {
        let measured = digest(bytes);
        if measured == pinned {
            Ok(())
        } else {
            Err(LinkRefusal::DigestMismatch {
                reference: reference.to_owned(),
                pinned: pinned.to_owned(),
                measured,
            })
        }
    };
    let artifact = &manifest.identity.artifact;
    let bytes = read(artifact)?;
    check(artifact, &bytes, &manifest.identity.hash)?;
    let mut verified = vec![(artifact.clone(), manifest.identity.hash.clone())];
    let mut verified_bytes: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let is_script = ld_script::is_ld_script(&bytes);
    if is_script || !linkage.inputs.is_empty() {
        let named = if is_script {
            ld_script::read(&bytes).map_err(|error| LinkRefusal::ScriptDiffers {
                reference: artifact.clone(),
                reason: format!("no longer reads: {error}"),
            })?
        } else {
            Vec::new()
        };
        let pinned: Vec<(&str, bool)> = linkage
            .inputs
            .iter()
            .map(|input| (input.reference.as_str(), input.as_needed))
            .collect();
        let found: Vec<(&str, bool)> = named
            .iter()
            .map(|input| (input.path.as_str(), input.as_needed))
            .collect();
        if pinned != found {
            return Err(LinkRefusal::ScriptDiffers {
                reference: artifact.clone(),
                reason: "no longer names exactly the pinned inputs".into(),
            });
        }
        for input in &linkage.inputs {
            let input_bytes = read(&input.reference)?;
            check(&input.reference, &input_bytes, &input.digest)?;
            verified.push((input.reference.clone(), input.digest.clone()));
            verified_bytes.insert(input.reference.clone(), input_bytes);
        }
    }
    verified_bytes.insert(artifact.clone(), bytes);
    if linkage.kind == LinkageKind::Static {
        let facts = TargetFacts::from_triple(&linkage.target).ok_or_else(|| {
            LinkRefusal::StaticReferencesUnverifiable {
                reference: artifact.clone(),
                reason: format!(
                    "target `{}` is neither an ELF, Mach-O nor COFF target",
                    linkage.target
                ),
            }
        })?;
        let loader = |reference: &str| {
            verified_bytes
                .get(reference)
                .cloned()
                .ok_or_else(|| format!("pinned file `{reference}` was not loaded"))
        };
        let read = read_artifact(artifact, &loader, &facts).map_err(|error| {
            LinkRefusal::StaticReferencesUnverifiable {
                reference: artifact.clone(),
                reason: error.to_string(),
            }
        })?;
        let bound_objects: Vec<String> = manifest
            .contracted
            .values()
            .map(|entry| {
                entry
                    .export
                    .as_ref()
                    .map_or_else(|| facts.object_name(&entry.symbol), |e| e.symbol.clone())
            })
            .collect();
        let measured =
            static_external_undefined(&read.static_members, &bound_objects).map_err(|reason| {
                LinkRefusal::StaticReferencesUnverifiable {
                    reference: artifact.clone(),
                    reason,
                }
            })?;
        if linkage.undefined_references != measured {
            return Err(LinkRefusal::UndefinedReferencesMismatch {
                reference: artifact.clone(),
                declared: linkage.undefined_references.clone(),
                measured,
            });
        }
    }
    Ok(LinkPlan {
        library,
        input: resolve(artifact),
        verified,
    })
}

impl LinkPlan {
    /// Refuse any library input but the pinned artifact.
    ///
    /// # Errors
    ///
    /// [`LinkRefusal::OtherArtifact`].
    pub fn admit(&self, requested: &std::path::Path) -> Result<(), LinkRefusal> {
        if requested == self.input {
            Ok(())
        } else {
            Err(LinkRefusal::OtherArtifact {
                pinned: self.input.display().to_string(),
                requested: requested.display().to_string(),
            })
        }
    }
}

/// One checked FFI header verified on disk immediately before building emitted
/// FFI C (card `W48-QR-FFI-HEADER-IDENTITY-AT-BUILD`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedFfiHeader {
    /// The header reference as written in `struct!`.
    pub header: String,
    /// The resolved on-disk path that was re-hashed.
    pub path: PathBuf,
    /// The verified SHA-256 digest (`sha256:<64 hex>`).
    pub digest: String,
}

fn normalize_sha256(raw: &str) -> String {
    if raw.starts_with("sha256:") {
        raw.to_owned()
    } else {
        format!("sha256:{raw}")
    }
}

/// Verify every checked FFI header recorded in `certificate` against the
/// on-disk file selected by `resolve`, immediately before invoking the C
/// compiler (card `W48-QR-FFI-HEADER-IDENTITY-AT-BUILD`).
///
/// Fails closed if any checked header is missing/unreadable or if its on-disk
/// SHA-256 differs from the digest recorded at check time — even when every
/// listed struct member's type, offset, and `sizeof` remain unchanged.
///
/// # Errors
///
/// [`LinkRefusal::HeaderUnreadable`] or [`LinkRefusal::HeaderDigestChanged`].
pub fn verify_ffi_headers_in(
    certificate: &FfiCertificate,
    resolve: &dyn Fn(&CheckedHeaderIdentity) -> PathBuf,
) -> Result<Vec<VerifiedFfiHeader>, LinkRefusal> {
    let mut verified = Vec::new();
    for checked in certificate.checked_headers() {
        let path = resolve(&checked);
        let bytes = std::fs::read(&path).map_err(|error| LinkRefusal::HeaderUnreadable {
            header: checked.header.clone(),
            path: path.display().to_string(),
            reason: error.to_string(),
        })?;
        let expected = normalize_sha256(&checked.sha256);
        let measured = digest(&bytes);
        if measured != expected {
            return Err(LinkRefusal::HeaderDigestChanged {
                header: checked.header,
                path: path.display().to_string(),
                checked: expected,
                measured,
            });
        }
        verified.push(VerifiedFfiHeader {
            header: checked.header,
            path,
            digest: measured,
        });
    }
    Ok(verified)
}

/// Verify every checked FFI header recorded in `certificate` against its
/// recorded on-disk `header_path` (card `W48-QR-FFI-HEADER-IDENTITY-AT-BUILD`).
///
/// # Errors
///
/// [`LinkRefusal::HeaderUnreadable`] or [`LinkRefusal::HeaderDigestChanged`].
pub fn verify_ffi_headers(
    certificate: &FfiCertificate,
) -> Result<Vec<VerifiedFfiHeader>, LinkRefusal> {
    verify_ffi_headers_in(certificate, &|checked| PathBuf::from(&checked.path))
}

/// Verify every checked FFI header recorded in `certificate` against the
/// on-disk file the C compiler will `#include` given `-I` `include_dirs`
/// (card `W48-QR-FFI-HEADER-IDENTITY-AT-BUILD`).
///
/// For each checked header, searches `include_dirs` in order for the first
/// matching file (matching the compiler's `-I` search), falling back to the
/// recorded `header_path` if `include_dirs` is empty or does not contain the
/// header. Any missing/unreadable file or digest mismatch refuses fail-closed.
///
/// # Errors
///
/// [`LinkRefusal::HeaderUnreadable`] or [`LinkRefusal::HeaderDigestChanged`].
pub fn verify_ffi_headers_with_includes(
    certificate: &FfiCertificate,
    include_dirs: &[PathBuf],
) -> Result<Vec<VerifiedFfiHeader>, LinkRefusal> {
    verify_ffi_headers_in(certificate, &|checked| {
        let header_path = Path::new(&checked.header);
        if header_path.is_absolute() {
            return header_path.to_path_buf();
        }
        for dir in include_dirs {
            let candidate = dir.join(header_path);
            if candidate.exists() {
                return candidate;
            }
        }
        PathBuf::from(&checked.path)
    })
}
