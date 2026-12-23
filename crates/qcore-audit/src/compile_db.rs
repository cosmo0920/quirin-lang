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

//! Compilation-database ingestion, the inherited bounded option adapter, and
//! the compile-task identity that binds one accepted C import configuration.
use qcore_c_gateway::ClangIdentity;
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CCompilerDialect, CFrontendFlag, CPreprocessorOption, CSourceInput,
    LegacyFunctionScope, LegacySafetyCertificate,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct CompileEntry {
    pub directory: PathBuf,
    pub command: String,
    pub file: PathBuf,
}

/// Two compilation records describe the same compile task only when their
/// working directory and complete command agree exactly.
///
/// Real CMake databases carry several distinct commands for one source file
/// (static and shared targets, per-target export macros). Those are different
/// configurations that can preprocess to different code, so a caller must keep
/// them apart or reject; silently choosing one would let a convenient build
/// stand in for the one under audit. Textually different spellings of the same
/// command are treated as distinct, which over-rejects rather than under-rejects.
pub fn same_configuration(left: &CompileEntry, right: &CompileEntry) -> bool {
    left.directory == right.directory && left.command == right.command
}

/// Require exactly one distinct configuration for a selected source file.
pub fn select_unique_configuration<'a>(
    entries: &'a [CompileEntry],
    file: &Path,
) -> Result<&'a CompileEntry, String> {
    let distinct = select_configurations(entries, file)?;
    match distinct.as_slice() {
        [] => Err(format!(
            "compilation database contains no command for {}",
            file.display()
        )),
        [entry] => Ok(entry),
        many => Err(format!(
            "compilation database contains {} distinct configurations for {}; the audit will not choose one",
            many.len(),
            file.display()
        )),
    }
}

/// Every distinct configuration of `file` in the database, in database
/// order (card CELL-RESULT-SET-WRITTEN-SET-DERIVATION: a pin-time derivation
/// reads each one, so no configuration is chosen over another).
///
/// # Errors
///
/// Two spellings of the file (`input-path-alias`).
pub fn select_configurations<'a>(
    entries: &'a [CompileEntry],
    file: &Path,
) -> Result<Vec<&'a CompileEntry>, String> {
    let mut distinct = Vec::<&CompileEntry>::new();
    // Card AUDIT-CANONICAL-PATHS: records match by located path, and two
    // spellings of the file are refused (`input-path-alias`) rather than
    // merged by `same_configuration` below.
    for entry in crate::input_paths::select_exact(entries, file)? {
        if !distinct.iter().any(|kept| same_configuration(kept, entry)) {
            distinct.push(entry);
        }
    }
    Ok(distinct)
}

/// Schema of the recorded compile-task identity.
pub const COMPILE_TASK_IDENTITY_VERSION: u32 = 1;

/// Complete, ordered description of one accepted compile task.
///
/// It binds the Clang that actually performs the analysis (program, version and
/// default target), the driver the database declared, the compile working
/// directory, the main source path, the complete ordered argument vector, the
/// dialect, the ordered transported preprocessing options and legacy include/
/// definition fields, the analyzed function scope, the raw source bytes, the
/// effective preprocessing input, and the caller's named dependency digests
/// (contract manifest, source profile, compilation database, source rules).
///
/// Deliberate exclusions, recorded in `docs/reports/remaining-g01/README.md`:
/// individual header files are not enumerated, only bound by their effect on
/// the preprocessed token stream, which `-E -P` strips of line markers; a
/// distinct header file with identical relevant contents is therefore the same
/// task. The declared driver is recorded but never checked for equivalence with
/// the Clang that ran, except where `compiler_options` already demands the
/// configured Clang for explicit frontend build flags.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct CompileTaskIdentity {
    schema_version: u32,
    compiler: ClangIdentity,
    declared_driver: String,
    directory: PathBuf,
    file: PathBuf,
    arguments: Vec<String>,
    dialect: &'static str,
    function_scope: &'static str,
    /// How the primary input actually reached Clang. `directory`, `file` and
    /// `arguments` above describe the compile record; this describes what the
    /// gateway did with it. Without it, a unit transported through standard
    /// input — where file-name macros expand to `<stdin>` and quoted includes
    /// resolve elsewhere — would record the same identity as one Clang read
    /// from the declared path.
    source_input: CSourceInput,
    preprocessor_options: Vec<CPreprocessorOption>,
    include_paths: Vec<String>,
    definitions: Vec<String>,
    raw_source_sha256: String,
    preprocessed_source_sha256: Option<String>,
    preprocessing_error: Option<String>,
    dependencies: BTreeMap<String, String>,
    /// Card CG30-DIALECTS-FLAGS-TYPES (rule 11y): the digest of the dialect's
    /// registered AST differences, for a dialect that registers any (C23,
    /// C2y). Absent otherwise, so no earlier identity's digest moves.
    #[serde(skip_serializing_if = "Option::is_none")]
    dialect_differences_sha256: Option<String>,
}

/// The effective preprocessing input, or the rejection that replaced it.
/// A rejected task keeps an identity so its Unknown result stays attributable.
#[derive(Clone, Copy, Debug)]
pub enum EffectiveInput<'a> {
    Accepted(&'a str),
    Rejected(&'a str),
}

fn dialect_name(dialect: CCompilerDialect) -> &'static str {
    dialect.std_name()
}

fn scope_name(scope: LegacyFunctionScope) -> &'static str {
    match scope {
        LegacyFunctionScope::PreprocessedTranslationUnit => "preprocessed_translation_unit",
        LegacyFunctionScope::MainSourceDefinitions => "main_source_definitions",
    }
}

/// Bind one accepted compile task to everything the audit read to analyze it.
///
/// The entry must already have passed [`compiler_options`]: every argument is
/// then either transported into `unit` or structurally accounted for, so the
/// recorded argument vector is complete rather than a filtered projection.
pub fn compile_task_identity(
    entry: &CompileEntry,
    unit: &C11TranslationUnit<'_>,
    input: EffectiveInput<'_>,
    compiler: &ClangIdentity,
    dependencies: BTreeMap<String, String>,
) -> Result<CompileTaskIdentity, String> {
    let arguments = shell_words(&entry.command)?;
    let declared_driver = arguments
        .first()
        .filter(|driver| !driver.is_empty())
        .ok_or("empty compiler executable")?
        .clone();
    let (preprocessed_source_sha256, preprocessing_error) = match input {
        EffectiveInput::Accepted(text) => (Some(qcore_schemas::sha256_hex(text.as_bytes())), None),
        EffectiveInput::Rejected(error) => (None, Some(error.to_owned())),
    };
    Ok(CompileTaskIdentity {
        schema_version: COMPILE_TASK_IDENTITY_VERSION,
        compiler: compiler.clone(),
        declared_driver,
        directory: entry.directory.clone(),
        file: entry.file.clone(),
        arguments,
        dialect: dialect_name(unit.dialect),
        function_scope: scope_name(unit.function_scope),
        source_input: unit.input.clone(),
        preprocessor_options: unit.preprocessor_options.clone(),
        include_paths: unit.include_paths.clone(),
        definitions: unit.definitions.clone(),
        raw_source_sha256: qcore_schemas::sha256_hex(unit.source.as_bytes()),
        preprocessed_source_sha256,
        preprocessing_error,
        dependencies,
        dialect_differences_sha256:
            qcore_c_gateway::c_frontend_identity::dialect_differences_sha256(unit.dialect),
    })
}

impl CompileTaskIdentity {
    /// One digest over every bound component. Evidence recorded under a digest
    /// belongs to that task alone; any bound input that changes changes it.
    pub fn digest(&self) -> Result<String, String> {
        Ok(qcore_schemas::sha256_hex(
            &serde_json::to_vec(self).map_err(|error| error.to_string())?,
        ))
    }

    pub fn raw_source_sha256(&self) -> &str {
        &self.raw_source_sha256
    }

    pub fn preprocessed_source_sha256(&self) -> Option<&str> {
        self.preprocessed_source_sha256.as_deref()
    }

    pub fn dependencies(&self) -> &BTreeMap<String, String> {
        &self.dependencies
    }

    pub fn dependency(&self, name: &str) -> Option<&str> {
        self.dependencies.get(name).map(String::as_str)
    }

    /// Refuse an incomplete task identity at a certificate admission boundary.
    ///
    /// Ordinary report generation also records rejected preprocessing tasks,
    /// but a `Safe` certificate can only be bound to an accepted task whose
    /// compiler, target, build request, effective input and two audit trust
    /// dependencies are all present. Equality between two incomplete records
    /// is not provenance.
    pub fn validate_for_certificate(&self) -> Result<(), String> {
        let is_sha256 = |digest: &str| {
            digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
        };
        if self.schema_version != COMPILE_TASK_IDENTITY_VERSION {
            return Err("unsupported compile-task identity version".into());
        }
        if self.compiler.program().is_empty()
            || self.compiler.version().is_empty()
            || self.compiler.target().is_empty()
        {
            return Err(
                "compile-task identity has incomplete compiler or target provenance".into(),
            );
        }
        if self.declared_driver.is_empty()
            || self.directory.as_os_str().is_empty()
            || self.file.as_os_str().is_empty()
            || self.arguments.is_empty()
        {
            return Err("compile-task identity has incomplete build provenance".into());
        }
        if !is_sha256(&self.raw_source_sha256)
            || self
                .preprocessed_source_sha256
                .as_deref()
                .is_none_or(|digest| !is_sha256(digest))
            || self.preprocessing_error.is_some()
        {
            return Err("compile-task identity has no accepted effective input provenance".into());
        }
        for required in ["resource_contract_manifest", "source_profile"] {
            let digest = self.dependencies.get(required).ok_or_else(|| {
                format!("compile-task identity is missing `{required}` provenance")
            })?;
            if !is_sha256(digest) {
                return Err(format!(
                    "compile-task identity has malformed `{required}` provenance"
                ));
            }
        }
        if self
            .dependencies
            .iter()
            .any(|(name, digest)| name.is_empty() || digest.is_empty())
        {
            return Err("compile-task identity has an empty dependency provenance field".into());
        }
        Ok(())
    }

    /// Check that this otherwise complete task identity describes the gateway
    /// request and retained artifacts inside `certificate`.
    pub fn validate_certificate_binding(
        &self,
        certificate: &LegacySafetyCertificate,
    ) -> Result<(), String> {
        self.validate_for_certificate()?;
        let input = &certificate.target_scope.input_identity;
        let request = &certificate.target_scope.request;
        if self.raw_source_sha256 != input.raw_source_sha256
            || self.preprocessed_source_sha256.as_deref()
                != Some(input.preprocessed_source_sha256.as_str())
            || self.dialect != dialect_name(certificate.dialect)
            || self.function_scope != scope_name(certificate.function_scope)
            || self.source_input != request.input
            || self.preprocessor_options != request.preprocessor_options
            || self.include_paths != request.include_paths
            || self.definitions != request.definitions
        {
            return Err(
                "compile-task identity does not describe the certificate gateway request and artifacts"
                    .into(),
            );
        }
        Ok(())
    }

    /// Check an expected task against the prepared request and artifacts it is
    /// meant to authorize, before looking at any presented certificate.
    pub fn validate_prepared_binding(
        &self,
        prepared: &qcore_c_gateway::legacy_c::PreparedTranslationUnit,
    ) -> Result<(), String> {
        self.validate_for_certificate()?;
        let preprocessed = prepared
            .preprocessed_source()
            .map_err(|error| error.to_string())?;
        let preprocessed_sha256 = qcore_schemas::sha256_hex(preprocessed.as_bytes());
        if self.raw_source_sha256 != qcore_schemas::sha256_hex(prepared.raw_source().as_bytes())
            || self.preprocessed_source_sha256.as_deref() != Some(preprocessed_sha256.as_str())
            || self.dialect != dialect_name(prepared.dialect())
            || self.function_scope != scope_name(prepared.function_scope())
            || &self.source_input != prepared.input()
            || self.preprocessor_options != prepared.preprocessor_options()
            || self.include_paths != prepared.include_paths()
            || self.definitions != prepared.definitions()
        {
            return Err(
                "compile-task identity does not describe the expected prepared request and artifacts"
                    .into(),
            );
        }
        Ok(())
    }
}

pub struct CompilerOptions {
    pub include_paths: Vec<String>,
    pub definitions: Vec<String>,
    pub dialect: CCompilerDialect,
    pub preprocessor_options: Vec<CPreprocessorOption>,
    /// How the gateway must hand this entry's source to Clang.
    pub input: CSourceInput,
}

pub fn compiler_options_compatibility(entry: &CompileEntry) -> Result<CompilerOptions, String> {
    let words = shell_words(&entry.command)?;
    // The gateway preprocesses through stdin, so Clang cannot infer the normal
    // quoted-include search directory from the source filename.  Preserve that
    // part of the compilation-database contract explicitly.
    let mut include_paths = entry
        .file
        .parent()
        .map(|path| vec![path.to_string_lossy().into_owned()])
        .unwrap_or_default();
    let mut definitions = Vec::new();
    let mut dialect = CCompilerDialect::Gnu17;
    let mut cursor = 1;
    while cursor < words.len() {
        let word = &words[cursor];
        if word == "-I" || word == "-isystem" {
            cursor += 1;
            let path = words.get(cursor).ok_or("missing compiler include path")?;
            include_paths.push(resolve_path(&entry.directory, path));
        } else if let Some(path) = word.strip_prefix("-I") {
            include_paths.push(resolve_path(&entry.directory, path));
        } else if word == "-D" {
            cursor += 1;
            let definition = words.get(cursor).ok_or("missing compiler definition")?;
            if !definition.contains('$') {
                definitions.push(definition.clone());
            }
        } else if let Some(definition) = word.strip_prefix("-D") {
            if !definition.contains('$') {
                definitions.push(definition.to_owned());
            }
        } else if let Some(standard) = word.strip_prefix("-std=") {
            dialect = match standard {
                "gnu90" => CCompilerDialect::Gnu90,
                "c99" => CCompilerDialect::C99,
                "c11" => CCompilerDialect::C11,
                "gnu99" => CCompilerDialect::Gnu99,
                "gnu11" => CCompilerDialect::Gnu11,
                "gnu17" => CCompilerDialect::Gnu17,
                other => return Err(format!("unsupported compilation dialect `{other}`")),
            };
        }
        cursor += 1;
    }
    Ok(CompilerOptions {
        include_paths,
        definitions,
        dialect,
        preprocessor_options: Vec::new(),
        // The pinned Cycle 19 route keeps its archived standard-input
        // projection, including `<stdin>` file names. It is a declared
        // assumption of those artifacts, not an equivalence claim.
        input: CSourceInput::HistoricalStdin,
    })
}

fn resolve_path(directory: &Path, path: &str) -> String {
    let path = Path::new(path);
    if path.is_absolute() {
        path.to_string_lossy().into_owned()
    } else {
        directory.join(path).to_string_lossy().into_owned()
    }
}

/// Whether two spellings name one existing file: equal, or both resolving to
/// one canonical path. Shared with the member pre-pass's own-input test (card
/// AUDIT-CANONICAL-PATHS), so both find a unit's input word the same way.
pub(crate) fn same_existing_path(left: &Path, right: &Path) -> bool {
    left == right
        || left
            .canonicalize()
            .ok()
            .zip(right.canonicalize().ok())
            .is_some_and(|(left, right)| left == right)
}

pub fn shell_words(command: &str) -> Result<Vec<String>, String> {
    shell_words_with(command, cfg!(windows))
}

/// [`shell_words`] with the host's unquoted-backslash rule made explicit, so
/// both rules are tested on every host (card FIX-WINDOWS-CI). With
/// `windows_backslashes`, an unquoted backslash is a literal character (a
/// Windows path separator) except before a newline, where it continues the
/// line; otherwise it escapes the next character, as in a POSIX shell.
/// Quoting is the same under both rules.
pub(crate) fn shell_words_with(
    command: &str,
    windows_backslashes: bool,
) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut started = false;
    let mut characters = command.chars().peekable();
    while let Some(character) = characters.next() {
        match quote {
            Some('\'') => {
                if character == '\'' {
                    quote = None;
                } else {
                    word.push(character);
                }
            }
            Some('"') => match character {
                '"' => quote = None,
                '\\' => match characters.peek().copied() {
                    Some(next @ ('$' | '`' | '"' | '\\' | '\n')) => {
                        characters.next();
                        if next != '\n' {
                            word.push(next);
                        }
                    }
                    Some(_) => word.push('\\'),
                    None => return Err("unterminated quoting in compile command".into()),
                },
                '$' | '`' => return Err("shell expansion in compile command is unsupported".into()),
                _ => word.push(character),
            },
            None => match character {
                '\'' | '"' => {
                    quote = Some(character);
                    started = true;
                }
                '\\' if windows_backslashes => {
                    if characters.peek() == Some(&'\n') {
                        characters.next();
                    } else if characters.peek() == Some(&'"') {
                        characters.next();
                        word.push('"');
                        started = true;
                    } else {
                        word.push('\\');
                        started = true;
                    }
                }
                '\\' => {
                    let next = characters
                        .next()
                        .ok_or("unterminated quoting in compile command")?;
                    if next != '\n' {
                        word.push(next);
                        started = true;
                    }
                }
                // Windows Ninja `compile_commands.json` emits macro definitions
                // such as `-DSQLITE_API=__attribute__((visibility(\"default\")))`
                // and `/D_CRT_STDIO_INLINE=__declspec(dllexport)__inline` without
                // POSIX backslash-escaping of `(` and `)`.
                '(' | ')'
                    if windows_backslashes
                        && (word.starts_with("-D") || word.starts_with("/D")) =>
                {
                    word.push(character);
                    started = true;
                }
                '$' | '`' | ';' | '|' | '&' | '<' | '>' | '(' | ')' | '*' | '?' | '[' => {
                    return Err("shell expression in compile command is unsupported".into());
                }
                value if value.is_whitespace() => {
                    if started {
                        words.push(std::mem::take(&mut word));
                        started = false;
                    }
                }
                _ => {
                    word.push(character);
                    started = true;
                }
            },
            _ => unreachable!(),
        }
    }
    if quote.is_some() {
        return Err("unterminated quoting in compile command".into());
    }
    if started {
        words.push(word);
    }
    Ok(words)
}

/// Read actual compilation-database records atomically, rather than aligning
/// independent textual searches for similarly named fields.
pub fn compile_entries(database: &str) -> Result<Vec<CompileEntry>, String> {
    #[derive(serde::Deserialize)]
    struct Record {
        directory: PathBuf,
        file: PathBuf,
        command: Option<String>,
        arguments: Option<Vec<String>>,
    }
    let records: Vec<Record> = serde_json::from_str(database).map_err(|error| error.to_string())?;
    let mut entries = Vec::new();
    for record in records {
        if !record.directory.is_absolute() {
            return Err("compilation directory must be absolute".into());
        }
        let command =
            match (record.command, record.arguments) {
                (Some(command), None) => command,
                (None, Some(arguments)) if !arguments.is_empty() => arguments
                    .into_iter()
                    .map(|word| format!("'{}'", word.replace('\'', "'\\''")))
                    .collect::<Vec<_>>()
                    .join(" "),
                _ => return Err(
                    "each compile record must carry exactly one nonempty command or arguments list"
                        .into(),
                ),
            };
        if command.trim().is_empty() {
            return Err("empty compile command".into());
        }
        let file = if record.file.is_absolute() {
            record.file
        } else {
            record.directory.join(record.file)
        };
        entries.push(CompileEntry {
            directory: record.directory,
            file,
            command,
        });
    }
    Ok(entries)
}

// Resolve names without executing the compile-database executable. Only the
// gateway's validated Clang command is probed, by its existing discovery API.
fn executable_path(program: &str, directory: &Path) -> Result<PathBuf, String> {
    let path = Path::new(program);
    let selected = if path.is_absolute() {
        path.to_owned()
    } else if path.components().count() > 1 {
        directory.join(path)
    } else {
        let search = std::env::var_os("PATH").ok_or("PATH is unavailable")?;
        std::env::split_paths(&search)
            .flat_map(|search_directory| {
                let search_directory = if search_directory.is_absolute() {
                    search_directory
                } else {
                    directory.join(search_directory)
                };
                let mut candidates = vec![search_directory.join(path)];
                if cfg!(windows) && path.extension().is_none() {
                    candidates.push(search_directory.join(format!("{program}.exe")));
                }
                candidates
            })
            .find(|path| {
                #[cfg(unix)]
                let executable = {
                    use std::os::unix::fs::PermissionsExt;
                    path.metadata()
                        .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
                };
                #[cfg(not(unix))]
                let executable = true;
                path.is_file() && executable
            })
            .ok_or_else(|| format!("compiler executable `{program}` cannot be resolved"))?
    };
    selected.canonicalize().map_err(|error| error.to_string())
}

/// Whether `driver` names Clang's MSVC-compatible `clang-cl` driver.
pub fn is_clang_cl_driver(driver: &str) -> bool {
    let name = Path::new(driver)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    stem == "clang-cl"
}

fn is_clang_c_binary(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let stem = name.strip_suffix(".exe").unwrap_or(&name);
    stem == "clang" || stem == "clang-cl" || stem.starts_with("clang-")
}

/// Check driver identity without executing the program named by the database.
pub fn require_clang_driver(entry: &CompileEntry) -> Result<(), String> {
    let words = shell_words(&entry.command)?;
    let driver = words
        .first()
        .filter(|word| !word.is_empty())
        .ok_or("empty compiler executable")?;
    let name = Path::new(driver)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    if name.contains("++") {
        return Err("frontend build flags require the Clang C driver, not a C++ driver".into());
    }
    let command = qcore_c_gateway::clang_command()?;
    let actual = command
        .get_program()
        .to_str()
        .ok_or("non-UTF-8 Clang executable")?;
    let actual = executable_path(actual, &std::env::current_dir().map_err(|e| e.to_string())?)?;
    let declared = executable_path(driver, &entry.directory)?;
    let same_toolchain_clang_cl = is_clang_cl_driver(driver)
        && is_clang_c_binary(&actual)
        && declared.parent().is_some()
        && declared.parent() == actual.parent();
    if declared != actual && !same_toolchain_clang_cl {
        return Err(format!(
            "audit requires the configured Clang executable ({}); compilation database selects {driver}. Prepare an explicit Clang build with quirin-audit prepare and run quirin-audit current over it (prepare --run chains both); GCC compiler equivalence is unproven",
            actual.display()
        ));
    }
    Ok(())
}

// The shell parser has already rejected active shell expansion. Dollars inside
// one quoted C string are literal macro bytes, not a request to evaluate make
// or shell expressions. Retain the complete string, including doubled dollars.
fn literal_string_definition(value: &str) -> bool {
    let Some((_, replacement)) = value.split_once('=') else {
        return false;
    };
    let Some(interior) = replacement
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
    else {
        return false;
    };
    let mut escaped = false;
    for character in interior.chars() {
        if matches!(character, '\n' | '\r') {
            return false;
        }
        if escaped {
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '"' {
            return false;
        }
    }
    !escaped
}

/// The complete table of build options this gateway transports verbatim into
/// preprocessing, syntax and the typed AST.
///
/// This is an allowlist keyed on the exact spelling: an option absent from it
/// is refused by [`compiler_options`], never dropped. Every entry has a
/// recorded preservation argument in `docs/reports/remaining-g03-f/README.md`
/// (measured `-E -P` text and `-dM` macro-set effects). Adding a row means
/// supplying that argument, not widening a default.
fn frontend_flag(word: &str) -> Option<CFrontendFlag> {
    use qcore_c_gateway::legacy_c::COptimizationLevel as Level;
    Some(match word {
        "-Wall" => CFrontendFlag::AllWarnings,
        "-Wextra" => CFrontendFlag::ExtraWarnings,
        "-g" => CFrontendFlag::DebugInformation,
        "-fPIC" => CFrontendFlag::PositionIndependentCode,
        "-fPIE" => CFrontendFlag::PositionIndependentExecutable,
        "-Wa,--noexecstack" => CFrontendFlag::AssemblerNoExecStack,
        "-Wstrict-aliasing" => CFrontendFlag::StrictAliasingWarnings,
        "-Wstrict-prototypes" => CFrontendFlag::StrictPrototypes,
        "-Wundef" => CFrontendFlag::UndefinedIdentifierWarnings,
        "-Wmissing-prototypes" => CFrontendFlag::MissingPrototypes,
        "-Winit-self" => CFrontendFlag::InitSelf,
        "-Wmissing-field-initializers" => CFrontendFlag::MissingFieldInitializers,
        "-Wdeclaration-after-statement" => CFrontendFlag::DeclarationAfterStatement,
        "-Waddress" => CFrontendFlag::AddressComparisons,
        "-Woverride-init" => CFrontendFlag::OverrideInit,
        "-Wwrite-strings" => CFrontendFlag::WriteStrings,
        "-Wvla" => CFrontendFlag::VariableLengthArrays,
        "-Wformat" => CFrontendFlag::FormatWarnings,
        "-Wformat-security" => CFrontendFlag::FormatSecurityWarnings,
        "-Wno-pedantic" => CFrontendFlag::NoPedantic,
        "-Wno-unused-parameter" => CFrontendFlag::NoUnusedParameter,
        "-Wno-unused-function" => CFrontendFlag::NoUnusedFunction,
        "-Wno-pragmas" => CFrontendFlag::NoPragmas,
        "-Wno-void-pointer-to-enum-cast" => CFrontendFlag::NoVoidPointerToEnumCast,
        "-fno-strict-aliasing" => CFrontendFlag::NoStrictAliasing,
        "-ffunction-sections" => CFrontendFlag::FunctionSections,
        "-fdata-sections" => CFrontendFlag::DataSections,
        "-fsanitize=address,undefined" => CFrontendFlag::AddressUndefinedSanitizers,
        // A level is preprocessing-visible, so it is named exactly. Bare `-O`,
        // `-Ofast` and every other spelling stay refused rather than being
        // folded onto a neighbouring level.
        "-O0" => CFrontendFlag::Optimization(Level::None),
        "-O1" => CFrontendFlag::Optimization(Level::Level1),
        "-O2" => CFrontendFlag::Optimization(Level::Level2),
        "-O3" => CFrontendFlag::Optimization(Level::Level3),
        "-Os" => CFrontendFlag::Optimization(Level::Size),
        "-Oz" => CFrontendFlag::Optimization(Level::MinimumSize),
        "-Og" => CFrontendFlag::Optimization(Level::Debug),
        _ => return None,
    })
}

/// Keep only the compile records whose declared object output starts with an
/// explicitly configured prefix.
///
/// A multi-target CMake project records one command per (source, target) pair;
/// the commands differ only in `-o`, but the audit must not pick between them
/// on its own — that silent choice is exactly the defect recorded in
/// `docs/reports/remaining-g01/README.md`. This is the explicit alternative:
/// the audit configuration names the target's object directory and everything
/// else is discarded before selection. It narrows the database; it never merges
/// two configurations, so [`select_unique_configuration`] and
/// `select_profile_units` keep refusing any residual ambiguity.
pub fn select_object_prefix(
    entries: Vec<CompileEntry>,
    prefix: &str,
) -> Result<Vec<CompileEntry>, String> {
    if prefix.trim().is_empty() || prefix.starts_with('-') || prefix.contains('$') {
        return Err("compile-target object prefix must be a nonempty plain path fragment".into());
    }
    let mut kept = Vec::new();
    for entry in entries {
        if object_output_starts_with(&entry, prefix)? {
            kept.push(entry);
        }
    }
    if kept.is_empty() {
        return Err(format!(
            "compile-target object prefix `{prefix}` selects no compilation record"
        ));
    }
    Ok(kept)
}

/// Whether `entry`'s declared object output starts with `prefix`: the match
/// [`select_object_prefix`] applies, shared with the pinned route's declared
/// configurations (card CONF-07). A record declaring no output never matches.
pub fn object_output_starts_with(entry: &CompileEntry, prefix: &str) -> Result<bool, String> {
    let words = shell_words(&entry.command)?;
    // Recognise GNU `-o PATH` and `clang-cl` `/FoPATH` / `-FoPATH` / `/Fo PATH`.
    let output = words
        .windows(2)
        .find(|pair| pair[0] == "-o" || pair[0] == "/Fo" || pair[0] == "-Fo")
        .map(|pair| pair[1].clone())
        .or_else(|| {
            words.iter().find_map(|word| {
                word.strip_prefix("/Fo")
                    .or_else(|| word.strip_prefix("-Fo"))
                    .filter(|rest| !rest.is_empty())
                    .map(str::to_owned)
            })
        });
    Ok(output.is_some_and(|output| output.starts_with(prefix)))
}

/// Card CG30-DIALECTS-FLAGS-TYPES (rule 11y): the explicit target selections
/// of one command, each at most once, admitted together.
#[derive(Default)]
struct TargetSelection {
    identity: qcore_c_gateway::c_frontend_identity::CTargetIdentity,
}

impl TargetSelection {
    fn select_triple(&mut self, triple: &str) -> Result<(), String> {
        if self.identity.triple.is_some() {
            return Err(
                "unsupported compilation target: the command selects a target twice".into(),
            );
        }
        self.identity.triple = Some(qcore_c_gateway::c_frontend_identity::CTargetTriple::parse(
            triple,
        )?);
        Ok(())
    }

    fn select_abi(&mut self, abi: &str) -> Result<(), String> {
        if self.identity.abi.is_some() {
            return Err("unsupported compilation ABI: the command selects an ABI twice".into());
        }
        self.identity.abi = Some(qcore_c_gateway::c_frontend_identity::CAbiName::parse(abi)?);
        Ok(())
    }

    fn select_architecture(&mut self, architecture: &str) -> Result<(), String> {
        // Several `-arch` words keep their existing treatment; each must be
        // an LP64 architecture.
        let mut single = qcore_c_gateway::c_frontend_identity::CTargetIdentity {
            architecture: Some(architecture.to_owned()),
            ..Default::default()
        };
        single.admit()?;
        if self.identity.architecture.is_none() {
            self.identity.architecture = single.architecture.take();
        }
        Ok(())
    }

    /// Admit the selections; the `--target` and `-mabi` flags to transport
    /// (`-arch` is transported where it is read, as before).
    fn admit(self) -> Result<Vec<CFrontendFlag>, String> {
        self.identity.admit()?;
        let mut flags = Vec::new();
        if let Some(triple) = self.identity.triple {
            flags.push(CFrontendFlag::Target(triple));
        }
        if let Some(abi) = self.identity.abi {
            flags.push(CFrontendFlag::Abi(abi));
        }
        Ok(flags)
    }
}

/// Parse a `clang-cl` compile command into bounded gateway options, fail-closed
/// on any MSVC/CL flag whose preprocessing or semantic effect is not explicitly
/// modeled here.
fn parse_clang_cl_options(
    entry: &CompileEntry,
    words: &[String],
) -> Result<CompilerOptions, String> {
    use qcore_c_gateway::legacy_c::COptimizationLevel as Level;

    let mut options = CompilerOptions {
        include_paths: Vec::new(),
        definitions: Vec::new(),
        dialect: CCompilerDialect::C17,
        preprocessor_options: Vec::new(),
        input: CSourceInput::AnonymousText,
    };
    let mut cursor = 1;
    let mut spelled_input = None;
    let mut inputs = 0;
    let mut compile = 0;
    let mut outputs = 0;
    let mut after_double_dash = false;
    let mut target = TargetSelection::default();

    while cursor < words.len() {
        let word = &words[cursor];
        if !after_double_dash && word == "--" {
            after_double_dash = true;
            cursor += 1;
            continue;
        }
        if after_double_dash {
            if same_existing_path(
                Path::new(&resolve_path(&entry.directory, word)),
                &entry.file,
            ) {
                inputs += 1;
                spelled_input = Some(word.clone());
                cursor += 1;
                continue;
            }
            return Err(format!(
                "compiler option `{word}` cannot be preserved by the bounded gateway"
            ));
        }

        let pp_split = [
            ("/imsvc", "isystem"),
            ("-imsvc", "isystem"),
            ("-isystem", "isystem"),
            ("-iquote", "iquote"),
            ("/I", "I"),
            ("-I", "I"),
            ("/D", "D"),
            ("-D", "D"),
            ("/U", "U"),
            ("-U", "U"),
        ]
        .into_iter()
        .find_map(|(flag, kind)| word.strip_prefix(flag).map(|suffix| (kind, suffix)));

        if let Some((kind, suffix)) = pp_split {
            let value = if suffix.is_empty() {
                cursor += 1;
                words
                    .get(cursor)
                    .ok_or("missing compile option argument")?
                    .as_str()
            } else {
                suffix
            };
            if value.is_empty()
                || (value.contains('$') && !(kind == "D" && literal_string_definition(value)))
                || (kind == "I" && value == "-")
            {
                return Err("empty or unexpanded compiler option is unsupported".into());
            }
            if matches!(kind, "I" | "isystem" | "iquote") && value.starts_with('=') {
                return Err("sysroot-relative include paths are unsupported".into());
            }
            let option = match kind {
                "I" => CPreprocessorOption::Include(resolve_path(&entry.directory, value)),
                "isystem" => {
                    CPreprocessorOption::SystemInclude(resolve_path(&entry.directory, value))
                }
                "iquote" => {
                    CPreprocessorOption::QuoteInclude(resolve_path(&entry.directory, value))
                }
                "D" => CPreprocessorOption::Define(value.into()),
                "U" => CPreprocessorOption::Undefine(value.into()),
                _ => unreachable!(),
            };
            options.preprocessor_options.push(option);
        } else if let Some(std_arg) = word
            .strip_prefix("/std:")
            .or_else(|| word.strip_prefix("-std:"))
            .or_else(|| word.strip_prefix("-std="))
        {
            options.dialect = CCompilerDialect::from_std_name(std_arg)
                .ok_or_else(|| format!("unsupported compilation dialect `{std_arg}`"))?;
        } else if let Some(triple) = word.strip_prefix("--target=") {
            target.select_triple(triple)?;
        } else if word == "-target" {
            cursor += 1;
            let triple = words.get(cursor).ok_or("missing -target argument")?;
            target.select_triple(triple)?;
        } else if let Some(abi) = word.strip_prefix("-mabi=") {
            target.select_abi(abi)?;
        } else if word == "/c" || word == "-c" {
            compile += 1;
        } else if let Some(out) = word
            .strip_prefix("/Fo")
            .or_else(|| word.strip_prefix("-Fo"))
        {
            let value = if out.is_empty() {
                cursor += 1;
                words
                    .get(cursor)
                    .ok_or("missing compile output argument")?
                    .as_str()
            } else {
                out
            };
            if value.is_empty() || value.contains('$') {
                return Err("invalid compile output argument".into());
            }
            outputs += 1;
        } else if word == "-o" {
            cursor += 1;
            let value = words.get(cursor).ok_or("missing compile output argument")?;
            if value.is_empty() || value.starts_with('-') || value.contains('$') {
                return Err("invalid compile output argument".into());
            }
            outputs += 1;
        } else if let Some(pdb) = word
            .strip_prefix("/Fd")
            .or_else(|| word.strip_prefix("-Fd"))
        {
            let value = if pdb.is_empty() {
                cursor += 1;
                words
                    .get(cursor)
                    .ok_or("missing debug output argument")?
                    .as_str()
            } else {
                pdb
            };
            if value.is_empty() || value.contains('$') {
                return Err("invalid debug output argument".into());
            }
        } else if matches!(
            word.as_str(),
            "/nologo"
                | "-nologo"
                | "/showIncludes"
                | "-showIncludes"
                | "/FS"
                | "/TC"
                | "-TC"
                | "/utf-8"
                | "/Zc:preprocessor"
                | "/W0"
                | "/W1"
                | "/W2"
                | "/W3"
                | "/W4"
                | "/Wall"
                | "/WX"
                | "/w"
                | "/Ob0"
                | "/Ob1"
                | "/Ob2"
                | "-fdiagnostics-color=always"
                | "-fdiagnostics-color=auto"
                | "-fdiagnostics-color=never"
                // CMake subprojects such as `lib/jsmn` sometimes emit `-fPIC`
                // unconditionally even under Windows `clang-cl`, where PE/COFF
                // x64 rejects `-fPIC` and it has no preprocessing effect.
                | "-fPIC"
                | "-fpic"
                | "-fPIE"
                | "-fpie"
        ) || word
            .strip_prefix("/wd")
            .or_else(|| word.strip_prefix("-wd"))
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        {
            // Recorded in `CompileTaskIdentity.arguments`; no preprocessing change.
        } else if word == "/Zc:__STDC__" {
            options
                .preprocessor_options
                .push(CPreprocessorOption::Define("__STDC__=1".into()));
        } else if word == "/MD" || word == "-MD" {
            options
                .preprocessor_options
                .push(CPreprocessorOption::Define("_MT".into()));
            options
                .preprocessor_options
                .push(CPreprocessorOption::Define("_DLL".into()));
        } else if word == "/MDd" || word == "-MDd" {
            options
                .preprocessor_options
                .push(CPreprocessorOption::Define("_MT".into()));
            options
                .preprocessor_options
                .push(CPreprocessorOption::Define("_DLL".into()));
            options
                .preprocessor_options
                .push(CPreprocessorOption::Define("_DEBUG".into()));
        } else if word == "/MT" || word == "-MT" {
            options
                .preprocessor_options
                .push(CPreprocessorOption::Define("_MT".into()));
        } else if word == "/MTd" || word == "-MTd" {
            options
                .preprocessor_options
                .push(CPreprocessorOption::Define("_MT".into()));
            options
                .preprocessor_options
                .push(CPreprocessorOption::Define("_DEBUG".into()));
        } else if matches!(word.as_str(), "/Zi" | "/Z7" | "/Zd" | "-Zi" | "-Z7") {
            options
                .preprocessor_options
                .push(CPreprocessorOption::FrontendFlag(
                    CFrontendFlag::DebugInformation,
                ));
        } else if matches!(word.as_str(), "/Od" | "/O0" | "-Od") {
            options
                .preprocessor_options
                .push(CPreprocessorOption::FrontendFlag(
                    CFrontendFlag::Optimization(Level::None),
                ));
        } else if word == "/O1" {
            options
                .preprocessor_options
                .push(CPreprocessorOption::FrontendFlag(
                    CFrontendFlag::Optimization(Level::Level1),
                ));
        } else if matches!(word.as_str(), "/O2" | "/Ox") {
            options
                .preprocessor_options
                .push(CPreprocessorOption::FrontendFlag(
                    CFrontendFlag::Optimization(Level::Level2),
                ));
        } else if word == "/Os" {
            options
                .preprocessor_options
                .push(CPreprocessorOption::FrontendFlag(
                    CFrontendFlag::Optimization(Level::Size),
                ));
        } else if let Some(flag) = frontend_flag(word) {
            options
                .preprocessor_options
                .push(CPreprocessorOption::FrontendFlag(flag));
        } else if !word.starts_with('-')
            && !word.starts_with('/')
            && same_existing_path(
                Path::new(&resolve_path(&entry.directory, word)),
                &entry.file,
            )
        {
            inputs += 1;
            spelled_input = Some(word.clone());
        } else {
            return Err(format!(
                "compiler option `{word}` cannot be preserved by the bounded gateway"
            ));
        }
        cursor += 1;
    }

    if inputs != 1 || compile != 1 || outputs > 1 {
        return Err(
            "compile command requires one -c, one source input and at most one output".into(),
        );
    }
    options.input = CSourceInput::DeclaredFile {
        spelled: spelled_input.ok_or("compile command has no recorded source input")?,
        directory: entry.directory.clone(),
    };
    let target_flags = target.admit()?;
    if !target_flags.is_empty() {
        options.preprocessor_options.extend(
            target_flags
                .into_iter()
                .map(CPreprocessorOption::FrontendFlag),
        );
    }
    require_clang_driver(entry)?;
    Ok(options)
}

/// The configurable driver accepts only options whose preprocessing effects
/// this gateway can preserve. Existing pinned adapters retain their explicitly
/// bounded historical projection via `compiler_options_compatibility`.
pub fn compiler_options(entry: &CompileEntry) -> Result<CompilerOptions, String> {
    if !entry.directory.is_absolute() || !entry.file.is_absolute() {
        return Err("compile directory and source must be absolute".into());
    }
    let words = shell_words(&entry.command)?;
    let Some(driver) = words.first().filter(|word| !word.is_empty()) else {
        return Err("empty compiler executable".into());
    };
    if is_clang_cl_driver(driver) {
        return parse_clang_cl_options(entry, &words);
    }
    // Clang is given this entry's own input word, run from this entry's own
    // directory, so `__FILE__` and the includer-directory rule for quoted
    // includes answer exactly as they do for the recorded compile command. The
    // gateway no longer approximates the includer directory with `-iquote`:
    // that synthesized path loses to whatever directory a standard-input run
    // happens to start in.
    let mut options = CompilerOptions {
        include_paths: Vec::new(),
        definitions: Vec::new(),
        dialect: CCompilerDialect::Gnu17,
        preprocessor_options: Vec::new(),
        input: CSourceInput::AnonymousText,
    };
    let mut cursor = 1;
    let mut spelled_input = None;
    let mut inputs = 0;
    let mut compile = 0;
    let mut outputs = 0;
    let mut dependency_modes = 0;
    let mut dependency_outputs = 0;
    let mut explicit_dialect = false;
    let mut frontend_flags = false;
    let mut target = TargetSelection::default();
    while cursor < words.len() {
        let word = &words[cursor];
        let split = ["-isystem", "-iquote", "-I", "-D", "-U"]
            .into_iter()
            .find_map(|flag| word.strip_prefix(flag).map(|suffix| (flag, suffix)));
        if let Some((flag, suffix)) = split {
            let value = if suffix.is_empty() {
                cursor += 1;
                words
                    .get(cursor)
                    .ok_or("missing compile option argument")?
                    .as_str()
            } else {
                suffix
            };
            if value.is_empty()
                || (value.contains('$') && !(flag == "-D" && literal_string_definition(value)))
                || (flag == "-I" && value == "-")
            {
                return Err("empty or unexpanded compiler option is unsupported".into());
            }
            if matches!(flag, "-I" | "-isystem" | "-iquote") && value.starts_with('=') {
                return Err("sysroot-relative include paths are unsupported".into());
            }
            let option = match flag {
                "-I" => CPreprocessorOption::Include(resolve_path(&entry.directory, value)),
                "-isystem" => {
                    CPreprocessorOption::SystemInclude(resolve_path(&entry.directory, value))
                }
                "-iquote" => {
                    CPreprocessorOption::QuoteInclude(resolve_path(&entry.directory, value))
                }
                "-D" => CPreprocessorOption::Define(value.into()),
                "-U" => CPreprocessorOption::Undefine(value.into()),
                _ => unreachable!(),
            };
            options.preprocessor_options.push(option);
        } else if let Some(flag) = frontend_flag(word) {
            frontend_flags = true;
            options
                .preprocessor_options
                .push(CPreprocessorOption::FrontendFlag(flag));
        } else if let Some(prefix) = word.strip_prefix("-Wundef-prefix=") {
            if prefix.is_empty() || prefix.contains('$') {
                return Err("invalid -Wundef-prefix argument".into());
            }
            frontend_flags = true;
            options
                .preprocessor_options
                .push(CPreprocessorOption::FrontendFlag(
                    CFrontendFlag::UndefPrefix(prefix.into()),
                ));
        } else if word == "-arch" {
            cursor += 1;
            let architecture = words.get(cursor).ok_or("missing -arch argument")?;
            if architecture.is_empty()
                || architecture.starts_with('-')
                || architecture.contains('$')
            {
                return Err("invalid -arch argument".into());
            }
            frontend_flags = true;
            target.select_architecture(architecture)?;
            options
                .preprocessor_options
                .push(CPreprocessorOption::FrontendFlag(
                    CFrontendFlag::Architecture(architecture.clone()),
                ));
        } else if let Some(standard) = word.strip_prefix("-std=") {
            explicit_dialect = true;
            // Card CG30-DIALECTS-FLAGS-TYPES (rule 11y): the exact names of
            // the seven dialect identities; aliases stay refused.
            options.dialect = CCompilerDialect::from_std_name(standard)
                .ok_or_else(|| format!("unsupported compilation dialect `{standard}`"))?;
        } else if let Some(triple) = word.strip_prefix("--target=") {
            // Card CG30-DIALECTS-FLAGS-TYPES (rule 11y): a structured target.
            target.select_triple(triple)?;
        } else if word == "-target" {
            cursor += 1;
            let triple = words.get(cursor).ok_or("missing -target argument")?;
            target.select_triple(triple)?;
        } else if let Some(abi) = word.strip_prefix("-mabi=") {
            target.select_abi(abi)?;
        } else if word == "-MMD" {
            // Dependency-file emission is an output action, like -o. Keep it
            // in the compile-task identity but do not overwrite build outputs
            // during the gateway's preprocessing and syntax-only phases.
            dependency_modes += 1;
        } else if word == "-MF" {
            cursor += 1;
            let value = words
                .get(cursor)
                .ok_or("missing dependency output argument")?;
            if value.is_empty() || value.starts_with('-') || value.contains('$') {
                return Err("invalid dependency output argument".into());
            }
            dependency_outputs += 1;
        } else if word == "-o" {
            cursor += 1;
            let value = words.get(cursor).ok_or("missing compile output argument")?;
            if value.is_empty() || value.starts_with('-') || value.contains('$') {
                return Err("invalid compile output argument".into());
            }
            outputs += 1;
        } else if word == "-c" {
            compile += 1;
        } else if !word.starts_with('-')
            && same_existing_path(
                Path::new(&resolve_path(&entry.directory, word)),
                &entry.file,
            )
        {
            inputs += 1;
            spelled_input = Some(word.clone());
        } else {
            return Err(format!(
                "compiler option `{word}` cannot be preserved by the bounded gateway"
            ));
        }
        cursor += 1;
    }
    if inputs != 1 || compile != 1 || outputs > 1 {
        return Err(
            "compile command requires one -c, one source input and at most one output".into(),
        );
    }
    if !matches!((dependency_modes, dependency_outputs), (0, 0) | (1, 1)) {
        return Err("dependency outputs require exactly one paired -MMD and -MF".into());
    }
    options.input = CSourceInput::DeclaredFile {
        spelled: spelled_input.ok_or("compile command has no recorded source input")?,
        directory: entry.directory.clone(),
    };
    // Card CG30-DIALECTS-FLAGS-TYPES (rule 11y): the explicit selections are
    // admitted together, under the readers' LP64 premise, and transported.
    let target_flags = target.admit()?;
    if !target_flags.is_empty() {
        frontend_flags = true;
        options.preprocessor_options.extend(
            target_flags
                .into_iter()
                .map(CPreprocessorOption::FrontendFlag),
        );
    }
    if frontend_flags {
        if !explicit_dialect {
            return Err("frontend build flags require an explicit supported -std= dialect".into());
        }
        require_clang_driver(entry)?;
    }
    Ok(options)
}

fn parse_linemarker(line: &str) -> Option<(usize, String)> {
    let rest = line.strip_prefix('#')?.trim_start();
    let rest = rest.strip_prefix("line").map_or(rest, str::trim_start);
    let num_end = rest.find(|c: char| !c.is_ascii_digit())?;
    if num_end == 0 {
        return None;
    }
    let line_no: usize = rest[..num_end].parse().ok()?;
    let after_num = rest[num_end..].trim_start();
    let after_quote = after_num.strip_prefix('"')?;
    let mut filename = String::new();
    let mut chars = after_quote.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(escaped) = chars.next() {
                    filename.push(escaped);
                }
            }
            '"' => return Some((line_no, filename)),
            _ => filename.push(ch),
        }
    }
    None
}

fn is_main_file_marker(marker_file: &str, main_file: &Path) -> bool {
    if marker_file == "<stdin>" || marker_file.is_empty() {
        return true;
    }
    let marker_path = Path::new(marker_file);
    if marker_path == main_file {
        return true;
    }
    if let Some(main_str) = main_file.to_str() {
        let norm_marker = marker_file.replace('\\', "/");
        let norm_main = main_str.replace('\\', "/");
        if norm_marker == norm_main {
            return true;
        }
        if let Some(prefix) = norm_main.strip_suffix(&norm_marker)
            && prefix.ends_with('/')
        {
            return true;
        }
        if let Some(prefix) = norm_marker.strip_suffix(&norm_main)
            && prefix.ends_with('/')
        {
            return true;
        }
    }
    false
}

/// Extract only the main translation unit's preprocessed lines from Clang's
/// line-marked `-E` output, placing each line at its exact original 1-based
/// source line number so downstream diagnostics keep original coordinates.
#[must_use]
pub fn extract_main_file_from_line_marked(marked: &str, main_file: &Path) -> String {
    let mut out_lines: Vec<String> = Vec::new();
    let mut in_main = true;
    let mut cur_line: usize = 1;

    for raw_line in marked.lines() {
        if let Some((line_no, file)) = parse_linemarker(raw_line) {
            in_main = is_main_file_marker(&file, main_file);
            cur_line = line_no.max(1);
            continue;
        }
        if in_main {
            while out_lines.len() + 1 < cur_line {
                out_lines.push(String::new());
            }
            if out_lines.len() + 1 == cur_line {
                out_lines.push(raw_line.to_owned());
            } else if let Some(slot) = out_lines.get_mut(cur_line - 1)
                && !raw_line.trim().is_empty()
            {
                if !slot.is_empty() {
                    slot.push(' ');
                }
                slot.push_str(raw_line);
            }
        }
        cur_line = cur_line.saturating_add(1);
    }

    out_lines.join("\n")
}

fn load_one_c_unit(
    entry: &CompileEntry,
    pass_name: &str,
) -> Result<(String, String, bool), String> {
    let bytes = std::fs::read(&entry.file).map_err(|err| {
        format!(
            "{pass_name}: failed to read `{}`: {err}",
            entry.file.display()
        )
    })?;
    // Legacy C sources (e.g. Onigmo EUC-JP / Shift-JIS test suites) may contain
    // non-UTF-8 bytes inside string literals or comments; lossy decoding keeps
    // all 7-bit ASCII C syntax and line numbers intact.
    let raw_source = String::from_utf8_lossy(&bytes).into_owned();
    let unit_path = entry.file.display().to_string();

    if entry.command.trim().is_empty() {
        return Ok((unit_path, raw_source, false));
    }

    let opts = compiler_options(entry)
        .or_else(|_| compiler_options_compatibility(entry))
        .map_err(|err| {
            format!(
                "{pass_name}: failed to parse compile command for `{}`: {err}",
                entry.file.display()
            )
        })?;
    let unit = qcore_c_gateway::legacy_c::C11TranslationUnit {
        source: &raw_source,
        include_paths: opts.include_paths,
        definitions: opts.definitions,
        preprocessor_options: opts.preprocessor_options,
        dialect: opts.dialect,
        function_scope: LegacyFunctionScope::PreprocessedTranslationUnit,
        input: opts.input,
    };
    let marked = qcore_c_gateway::legacy_c::preprocess_with_line_markers(&unit).map_err(|err| {
        format!(
            "{pass_name}: Clang preprocessing failed for `{}`: {err}",
            entry.file.display()
        )
    })?;
    let preprocessed = extract_main_file_from_line_marked(&marked, &entry.file);
    Ok((unit_path, preprocessed, true))
}

/// Load C translation units for post-contract auditors (`parallel-races`,
/// `array-bounds`). Entries with a compile command (from `compile_commands.json`,
/// `prepare`, `current`, or `pipeline`) are preprocessed via Clang (`-E`) in
/// parallel across available cores with original line numbers preserved; raw
/// `--source-dir` entries (empty command) are read directly.
pub fn load_c_units_for_audit(
    entries: &[CompileEntry],
    pass_name: &str,
    verbose: bool,
) -> Result<Vec<(String, String)>, String> {
    load_c_units_for_audit_with_supplemental(entries, &[], pass_name, verbose)
}

/// Like [`load_c_units_for_audit`], but distinguishes `required` (selected)
/// units from `supplemental` (unselected cross-TU) units:
///
/// - Any failure in `required` fails closed and returns `Err`.
/// - Failures in `supplemental` (e.g. non-Win32 subproject targets such as
///   `lib/monkey/plugins/dirlisting/dirlisting.c` emitted into Windows
///   `compile_commands.json`) are skipped and reported under `verbose` without
///   blocking the audit of the selected units.
pub fn load_c_units_for_audit_with_supplemental(
    required: &[CompileEntry],
    supplemental: &[CompileEntry],
    pass_name: &str,
    verbose: bool,
) -> Result<Vec<(String, String)>, String> {
    let started = std::time::Instant::now();
    let required_len = required.len();
    let total = required_len + supplemental.len();
    let worker_count = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
        .min(total.max(1));

    let entry_at = |idx: usize| -> &CompileEntry {
        if idx < required_len {
            &required[idx]
        } else {
            &supplemental[idx - required_len]
        }
    };
    let any_command = required
        .iter()
        .chain(supplemental.iter())
        .any(|e| !e.command.trim().is_empty());

    type LoadedUnitResult = Result<(String, String, bool), String>;
    let results: Vec<LoadedUnitResult> = if worker_count <= 1 || !any_command {
        (0..total)
            .map(|idx| load_one_c_unit(entry_at(idx), pass_name))
            .collect()
    } else {
        let next_idx = std::sync::atomic::AtomicUsize::new(0);
        let slots: Vec<std::sync::Mutex<Option<LoadedUnitResult>>> =
            (0..total).map(|_| std::sync::Mutex::new(None)).collect();
        std::thread::scope(|scope| {
            for _ in 0..worker_count {
                scope.spawn(|| {
                    loop {
                        let idx = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if idx >= total {
                            break;
                        }
                        let res = load_one_c_unit(entry_at(idx), pass_name);
                        *slots[idx].lock().unwrap() = Some(res);
                    }
                });
            }
        });
        slots
            .into_iter()
            .map(|m| m.into_inner().unwrap().unwrap())
            .collect()
    };

    let mut units = Vec::with_capacity(total);
    let mut preprocessed_count = 0usize;
    let mut skipped_supplemental = 0usize;
    let mut first_skipped: Option<String> = None;
    for (idx, res) in results.into_iter().enumerate() {
        match res {
            Ok((path, source, was_preprocessed)) => {
                if was_preprocessed {
                    preprocessed_count += 1;
                }
                units.push((path, source));
            }
            Err(err) if idx >= required_len => {
                skipped_supplemental += 1;
                if first_skipped.is_none() {
                    first_skipped = Some(err);
                }
            }
            Err(err) => return Err(err),
        }
    }
    if verbose && skipped_supplemental > 0 {
        eprintln!(
            "[{pass_name}] skipped {skipped_supplemental} unselected supplemental unit(s) that failed preprocessing (e.g. non-platform targets){}",
            first_skipped
                .as_deref()
                .map(|msg| format!("; first: {}", msg.lines().next().unwrap_or(msg)))
                .unwrap_or_default()
        );
    }
    if verbose && preprocessed_count > 0 {
        eprintln!(
            "[{pass_name}] preprocessed {preprocessed_count}/{total} configured C units in {} ms",
            started.elapsed().as_millis(),
        );
    }
    Ok(units)
}

#[cfg(test)]
mod preprocess_tests {
    use super::*;

    #[test]
    fn extract_main_file_preserves_original_line_numbers_and_drops_headers() {
        let marked = concat!(
            "# 1 \"/proj/src/demo.c\"\n",
            "# 1 \"/usr/include/stdio.h\" 1 3 4\n",
            "typedef struct _IO_FILE FILE;\n",
            "extern int printf(const char *, ...);\n",
            "# 2 \"/proj/src/demo.c\" 2\n",
            "\n",
            "void f(void) {\n",
            "    char buf[32];\n",
            "    buf[0] = 0;\n",
            "}\n",
        );
        let out = extract_main_file_from_line_marked(marked, Path::new("/proj/src/demo.c"));
        let lines: Vec<&str> = out.lines().collect();
        assert!(!out.contains("_IO_FILE"));
        assert_eq!(lines.get(2).copied(), Some("void f(void) {"));
        assert_eq!(lines.get(3).copied(), Some("    char buf[32];"));
        assert_eq!(lines.get(4).copied(), Some("    buf[0] = 0;"));
    }

    #[test]
    fn load_c_units_preprocesses_external_header_macros_for_array_bounds() {
        let dir = std::env::temp_dir().join(format!(
            "qcore_preprocess_audit_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ext_defs.h"), "#define EXT_LEN 32\n").unwrap();
        let c_file = dir.join("use_ext.c");
        std::fs::write(
            &c_file,
            concat!(
                "#include \"ext_defs.h\"\n",
                "void fill(void) {\n",
                "    unsigned char buf[EXT_LEN];\n",
                "    for (int i = 0; i < EXT_LEN; i++) {\n",
                "        buf[i] = 0;\n",
                "    }\n",
                "}\n",
            ),
        )
        .unwrap();

        let entry = CompileEntry {
            directory: dir.clone(),
            file: c_file.clone(),
            command: format!(
                "clang -std=gnu17 -I{} -c {} -o use_ext.o",
                dir.display(),
                c_file.display()
            ),
        };
        let units = load_c_units_for_audit(&[entry], "array-bounds", false).unwrap();
        assert_eq!(units.len(), 1);
        assert!(
            units[0].1.contains("buf[32]"),
            "expected EXT_LEN to expand to 32 in preprocessed source, got:\n{}",
            units[0].1
        );
        let report = qcore_c_gateway::array_bounds::analyze_c_units_array_bounds(&units);
        assert_eq!(
            report.verdict,
            qcore_c_gateway::array_bounds::RefinementVerdict::Safe
        );
        assert_eq!(report.safe_accesses, 1);
        assert_eq!(report.unknown_accesses, 0);
        assert_eq!(report.unsafe_accesses, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn windows_shell_words_admits_parens_and_escaped_quotes_in_define_macros() {
        let words = shell_words_with(
            r#"clang-cl.exe -DSQLITE_API=__attribute__((visibility(\"default\"))) /D_CRT_STDIO_INLINE=__declspec(dllexport)__inline /c x.c"#,
            true,
        )
        .expect("Windows -D / /D macro values with parens and escaped quotes must parse");
        assert_eq!(
            words,
            vec![
                "clang-cl.exe",
                r#"-DSQLITE_API=__attribute__((visibility("default")))"#,
                "/D_CRT_STDIO_INLINE=__declspec(dllexport)__inline",
                "/c",
                "x.c",
            ]
        );
        // Unquoted parens outside -D / /D remain refused even on Windows, and
        // POSIX mode still refuses unquoted parens everywhere.
        assert!(shell_words_with("clang-cl.exe (foo) /c x.c", true).is_err());
        assert!(
            shell_words_with(
                r#"clang -DSQLITE_API=__attribute__((visibility("default"))) -c x.c"#,
                false,
            )
            .is_err()
        );
    }

    #[test]
    fn load_c_units_skips_failing_supplemental_but_fails_closed_on_required() {
        let dir =
            std::env::temp_dir().join(format!("qcore-supplemental-load-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.c");
        std::fs::write(&good, "int ok(void) { return 0; }\n").unwrap();
        let missing = dir.join("non_win32_missing.c");
        let good_entry = CompileEntry {
            directory: dir.clone(),
            file: good.clone(),
            command: String::new(),
        };
        let bad_entry = CompileEntry {
            directory: dir.clone(),
            file: missing,
            command: String::new(),
        };
        let loaded = load_c_units_for_audit_with_supplemental(
            std::slice::from_ref(&good_entry),
            std::slice::from_ref(&bad_entry),
            "parallel-races",
            false,
        )
        .expect("failing unselected supplemental entry must be skipped");
        assert_eq!(loaded.len(), 1);
        assert!(
            load_c_units_for_audit_with_supplemental(
                &[bad_entry],
                &[good_entry],
                "parallel-races",
                false,
            )
            .is_err(),
            "failing required selected entry must still fail closed"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
