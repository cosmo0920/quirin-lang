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

//! `quirin-audit prepare` (card **W44-QUIRIN-AUDIT-PREPARE**): the Fluent Bit
//! audit inputs, prepared by the same git, CMake and build invocations that
//! the two retired Python preparation scripts (the CMetrics Clang build and
//! the Cycle 19 Monkey inputs) ran.
//!
//! Two steps, each a line-by-line port of one script, with the script's flags,
//! defaults, refusals and output files:
//!
//! * `prepare clang-build`: an independent, revision-selected clone of the
//!   Fluent Bit checkout (`git clone --no-hardlinks --no-checkout`, then a
//!   detached checkout), CMake configuration with explicit Clang C and C++
//!   compilers and `-std=gnu17`, and the `cmetrics-static` build. It writes
//!   `cmetrics-audit.json.config` and `build-provenance.json`.
//! * `prepare monkey`: a byte-identified copy of the checkout's tracked
//!   `lib/monkey` files and a forced-Libevent CMake configuration. It writes
//!   the `qcore-monkey-inputs.json` marker and `configure.log`.
//!
//! `prepare` with no step runs both into `build/cycle19/clang/<commit>/`, the
//! layout `quirin-audit current` reads: `fluent-bit-clang-source`,
//! `fluent-bit-clang-production` and `monkey/` (Monkey prepared from the
//! clone). It adds `prepare.json`, which records both compilers (the C++
//! compiler included), CMake, the step records' digests and the argv.
//! `--run` then chains into `quirin-audit current` over those inputs, with
//! `--jobs N` and any arguments after `--` passed through. Card
//! **CURRENT-MONKEY-LINKED-CONFIGURATION**: the chained run passes
//! `--monkey-linked`, so Monkey is analysed as the Fluent Bit compile
//! database configures it (the configuration linked into `fluent-bit`); the
//! prepared Monkey database is passed too and only accounted for.
//!
//! Card **FLUENT-BIT-LINK-PREPARE**: `--link` (with `prepare` or `prepare
//! clang-build`) also builds and links the `fluent-bit` executable in the
//! same build tree and writes the link-resolution artifact and a candidate
//! rule 4c link map under `link-resolution/` ([`crate::link_resolution`]).
//! Without `--link` nothing is linked and every file is written as before.
//!
//! Card **AUDIT-WALL-TIME-MEASURE** (user decision 2026-12-04): `--build-jobs
//! N` sets the parallelism of every build `prepare` and `prepare clang-build`
//! run: the `cmetrics-static` build, the generated-inputs build and, with
//! `--link`, the link build and the object reproduction. It defaults to the
//! host's available parallelism (`std::thread::available_parallelism`, 2
//! when it cannot be read; the figure was a fixed `-j2` before, and the
//! link's default 2). `prepare monkey` builds nothing (Monkey is configured
//! only), so it refuses the flag. The job count reaches only `cmake --build`'s
//! `-jN`, which each step record's build argv shows as run; it changes no
//! configure command, compile command or generated file.
//!
//! The step records are written byte for byte as the scripts wrote them
//! (Python `json.dumps(indent=2)`, insertion order, ASCII escapes; see
//! [`quirin_audit_plugin::json_text::JsonText`]). Nothing here reads the network, edits the
//! upstream checkout or reuses its build: the clone is the checkout's own
//! committed objects, and a reused output is accepted only when its identity
//! checks pass. The prepare step is tooling; it proves no compiler
//! equivalence and changes no verdict.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use qcore_contract::profile_loader::sha256_hex;
use quirin_audit_plugin::json_text::JsonText;
use quirin_audit_plugin::tool_checkout::accept_default;
use serde_json::{Value, json};

/// Usage text of `quirin-audit prepare`.
pub const USAGE: &str = "usage: quirin-audit prepare [--fluent-bit DIR] [--revision REV] \
[--output DIR] [--clang PATH] [--clangxx PATH] [--cmake PATH] [--repository DIR] \
[--build-jobs N] [--link] [--verbose] [--pipeline] [--parallel-races] [--parallel-provider NAME_OR_DIR ...] [--array-bounds] [--bounds-provider NAME_OR_DIR ...] [--value-overflow] [--event-concurrency] [--fail-on-severity low|medium|high|critical] [--run [--jobs N] [--no-function-linker] [--clear-cache] [--fluent-bit-core | --fb-core | --fluent-bit-windows-core | --fb-windows-core | --fluent-bit-plugin | --fb-plugin | --fb-input-plugin | --fb-output-plugin | --fb-filter-plugin | --fb-other-plugin | --fb-windows-plugin] [-- CURRENT-ARGUMENTS...]]
       quirin-audit prepare --pipeline <MANIFEST.toml|MANIFEST.json> [--stage contracts|contract-union|parallel-races|array-bounds|value-overflow|event-concurrency]... [--output REPORT.json] [--verbose]
       quirin-audit prepare pipeline <MANIFEST.toml|MANIFEST.json> [--stage contracts|contract-union|parallel-races|array-bounds|value-overflow|event-concurrency]... [--output REPORT.json] [--verbose]
       quirin-audit prepare clang-build [--fluent-bit DIR] [--revision REV] [--output DIR] \
[--clang PATH] [--clangxx PATH] [--cmake PATH] [--repository DIR] [--build-jobs N] [--link] [--verbose]
       quirin-audit prepare monkey --fluent-bit DIR [--output DIR] [--clang PATH] \
[--clangxx PATH] [--cmake PATH] [--repository DIR] [--verbose]";

/// Fluent Bit core selection wired by `--fluent-bit-core` / `--fb-core`.
const FLUENT_BIT_CORE_SELECTION: &str = "contract/profiles/fluent-bit/core-throttle-selection.json";

/// Windows Fluent Bit core selection wired by `--fluent-bit-windows-core` / `--fb-windows-core`.
const FLUENT_BIT_WINDOWS_CORE_SELECTION: &str =
    "contract/profiles/fluent-bit/core-windows-selection.json";

/// Composed Fluent Bit plugin selection (disjoint union of input, output,
/// filter, and other plugin selections) wired by `--fluent-bit-plugin` / `--fb-plugin`.
const FLUENT_BIT_PLUGIN_SELECTION: &str = "contract/profiles/fluent-bit/plugin-selection.json";

/// Fluent Bit input plugin selection wired by `--fb-input-plugin`.
const FLUENT_BIT_INPUT_PLUGIN_SELECTION: &str =
    "contract/profiles/fluent-bit/plugin-input-selection.json";

/// Fluent Bit output plugin selection wired by `--fb-output-plugin`.
const FLUENT_BIT_OUTPUT_PLUGIN_SELECTION: &str =
    "contract/profiles/fluent-bit/plugin-output-selection.json";

/// Fluent Bit filter plugin selection wired by `--fb-filter-plugin`.
const FLUENT_BIT_FILTER_PLUGIN_SELECTION: &str =
    "contract/profiles/fluent-bit/plugin-filter-selection.json";

/// Fluent Bit processor, custom, and core plugin-lifecycle selection wired by
/// `--fb-other-plugin`.
const FLUENT_BIT_OTHER_PLUGIN_SELECTION: &str =
    "contract/profiles/fluent-bit/plugin-other-selection.json";

/// Windows-specific Fluent Bit plugin selection wired by `--fb-windows-plugin`.
const FLUENT_BIT_WINDOWS_PLUGIN_SELECTION: &str =
    "contract/profiles/fluent-bit/plugin-windows-selection.json";

/// The core and plugin presets share a library table with user checker bindings.
const FLUENT_BIT_CORE_LIBRARY_PROVIDERS: &str =
    "contract/profiles/fluent-bit/core-library-providers.json";

/// Files Monkey's CMake configuration writes into its source directory.
const GENERATED_SOURCE_FILES: [&str; 2] = ["include/monkey/mk_static_plugins.h", "monkey.service"];

/// Card **CURRENT-RUN-DEFECTS**: the CMake targets that generate, at build
/// time, sources and headers units of the compile database read. Without
/// them a configured-only build leaves 34 of Fluent Bit 046accf6's 1,419
/// units unpreprocessable: LuaJIT's buildvm outputs (`lj_vm.S`, `lj_bcdef.h`,
/// `lj_ffdef.h`, `lj_libdef.h`, `lj_recdef.h`, `lj_folddef.h`,
/// `buildvm_arch.h`, `luajit.h`), the flex/bison outputs of the record
/// accessor, stream processor and SQL processor grammars, and libbacktrace's
/// installed `backtrace.h`. The member-facts pre-pass (rule 12n) cannot read
/// such a unit, so it opens every invoked member. Only the targets the
/// configuration defines are built (a build without LuaJIT, a parser or
/// libbacktrace has no unit needing them); the step changes no compile
/// command and no tracked source file.
const GENERATED_INPUT_TARGETS: [&str; 8] = [
    "buildvm_arch_h",
    "lj_gen_headers",
    "lj_gen_folddef",
    "libluajit",
    "flb-ra-parser",
    "flb-sp-parser",
    "processor-sql-parser",
    "backtrace",
];

/// The [`GENERATED_INPUT_TARGETS`] a build's `help` target lists, in that
/// order. Reads both generators' listings: the Makefile generator's
/// `... NAME` lines and Ninja's `NAME: phony` lines.
fn generated_input_targets(help: &str) -> Vec<&'static str> {
    let listed = help
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            let name = line.strip_prefix("... ").unwrap_or(line);
            name.split([':', ' '])
                .next()
                .filter(|name| !name.is_empty())
        })
        .collect::<BTreeSet<_>>();
    GENERATED_INPUT_TARGETS
        .into_iter()
        .filter(|target| listed.contains(target))
        .collect()
}

/// Ninja `CUSTOM_COMMAND` targets that generate C headers (flex/bison parsers
/// such as `ra_parser.h` / `sql_parser.h` and LuaJIT `lj_*.h` headers) without
/// compiling `cmetrics-static` or other native archives under `clang-cl`.
fn generated_header_custom_targets(help: &str) -> Vec<&str> {
    help.lines()
        .filter_map(|line| {
            let target = line.trim().strip_suffix(": CUSTOM_COMMAND")?.trim();
            target.ends_with(".h").then_some(target)
        })
        .collect()
}

const CLANG_BUILD_SCOPE: &str = "Unmodified Clang GNU17 CMake command; bounded C resource/function audit, not GCC, code generation, executable-stack or whole-library safety equivalence.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    All,
    ClangBuild,
    Monkey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CheckerPreset {
    Core,
    WindowsCore,
    Plugin,
    InputPlugin,
    OutputPlugin,
    FilterPlugin,
    OtherPlugin,
    WindowsPlugin,
}

impl CheckerPreset {
    fn from_flag(flag: &str) -> Option<Self> {
        match flag {
            "--fluent-bit-core" | "--fb-core" => Some(Self::Core),
            "--fluent-bit-windows-core" | "--fb-windows-core" => Some(Self::WindowsCore),
            "--fluent-bit-plugin" | "--fb-plugin" => Some(Self::Plugin),
            "--fluent-bit-input-plugin" | "--fb-input-plugin" => Some(Self::InputPlugin),
            "--fluent-bit-output-plugin" | "--fb-output-plugin" => Some(Self::OutputPlugin),
            "--fluent-bit-filter-plugin" | "--fb-filter-plugin" => Some(Self::FilterPlugin),
            "--fluent-bit-other-plugin" | "--fb-other-plugin" => Some(Self::OtherPlugin),
            "--fluent-bit-windows-plugin" | "--fb-windows-plugin" => Some(Self::WindowsPlugin),
            _ => None,
        }
    }

    const fn selection(self) -> &'static str {
        match self {
            Self::Core => FLUENT_BIT_CORE_SELECTION,
            Self::WindowsCore => FLUENT_BIT_WINDOWS_CORE_SELECTION,
            Self::Plugin => FLUENT_BIT_PLUGIN_SELECTION,
            Self::InputPlugin => FLUENT_BIT_INPUT_PLUGIN_SELECTION,
            Self::OutputPlugin => FLUENT_BIT_OUTPUT_PLUGIN_SELECTION,
            Self::FilterPlugin => FLUENT_BIT_FILTER_PLUGIN_SELECTION,
            Self::OtherPlugin => FLUENT_BIT_OTHER_PLUGIN_SELECTION,
            Self::WindowsPlugin => FLUENT_BIT_WINDOWS_PLUGIN_SELECTION,
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Core => "--fluent-bit-core / --fb-core",
            Self::WindowsCore => "--fluent-bit-windows-core / --fb-windows-core",
            Self::Plugin => "--fluent-bit-plugin / --fb-plugin",
            Self::InputPlugin => "--fb-input-plugin",
            Self::OutputPlugin => "--fb-output-plugin",
            Self::FilterPlugin => "--fluent-bit-filter-plugin / --fb-filter-plugin",
            Self::OtherPlugin => "--fluent-bit-other-plugin / --fb-other-plugin",
            Self::WindowsPlugin => "--fluent-bit-windows-plugin / --fb-windows-plugin",
        }
    }

    const fn is_plugin(self) -> bool {
        !matches!(self, Self::Core | Self::WindowsCore)
    }
}

#[derive(Debug, Default, PartialEq)]
struct Options {
    fluent_bit: Option<PathBuf>,
    revision: Option<String>,
    output: Option<PathBuf>,
    clang: Option<String>,
    clangxx: Option<String>,
    cmake: Option<String>,
    repository: Option<PathBuf>,
    run: bool,
    jobs: Option<String>,
    forwarded: Vec<String>,
    link: bool,
    build_jobs: Option<usize>,
    verbose: bool,
    no_function_linker: bool,
    clear_cache: bool,
    preset: Option<CheckerPreset>,
    contract_scan_mode: Option<crate::contract_revision::ContractScanMode>,
    parallel_races: bool,
    parallel_providers: Vec<String>,
    fail_on_severity: Option<qcore_c_gateway::parallel_race::UnsafeSeverity>,
    array_bounds: bool,
    bounds_providers: Vec<String>,
    value_overflow: bool,
    event_concurrency: bool,
    pipeline: bool,
}

impl Options {
    fn checker_selection(&self) -> Option<&'static str> {
        self.preset.map(CheckerPreset::selection)
    }

    // Select the default `.qc` function-linker route unless the user opted out
    // with `--no-function-linker` or forwarded an explicit mode flag.
    // Stage 1 (`extract_gated`) joins user-crate checker verdicts when present.
    fn use_default_fragments(&self) -> bool {
        !self.no_function_linker
            && !self
                .forwarded
                .iter()
                .any(|arg| matches!(arg.as_str(), "--checkpoint-dir" | "--function-linker"))
    }
}

fn parse(arguments: &[String]) -> Result<(Step, Options), String> {
    let (step, rest) = match arguments.first().map(String::as_str) {
        Some("clang-build") => (Step::ClangBuild, &arguments[1..]),
        Some("monkey") => (Step::Monkey, &arguments[1..]),
        _ => (Step::All, arguments),
    };
    let mut options = Options::default();
    let mut index = 0;
    while index < rest.len() {
        let flag = rest[index].as_str();
        if flag == "--" {
            if !options.run {
                return Err(format!("`--` forwards arguments to --run only\n{USAGE}"));
            }
            options.forwarded = rest[index + 1..].to_vec();
            break;
        }
        if flag == "--link" {
            if step == Step::Monkey {
                return Err(format!(
                    "--link links fluent-bit; use `prepare --link` or `prepare clang-build --link`\n{USAGE}"
                ));
            }
            if options.link {
                return Err("--link is given twice".into());
            }
            options.link = true;
            index += 1;
            continue;
        }
        if flag == "--verbose" || flag == "-v" {
            options.verbose = true;
            index += 1;
            continue;
        }
        if flag == "--contract-scan-mode" {
            if step != Step::All {
                return Err(format!(
                    "--contract-scan-mode applies to `prepare --run`\n{USAGE}"
                ));
            }
            if options.contract_scan_mode.is_some() {
                return Err("--contract-scan-mode is given twice".into());
            }
            let raw = rest
                .get(index + 1)
                .ok_or("--contract-scan-mode requires `strict`, `signature`, or `loose`")?;
            options.contract_scan_mode =
                Some(crate::contract_revision::ContractScanMode::parse(raw)?);
            index += 2;
            continue;
        }
        if flag == "--no-function-linker" {
            if step != Step::All {
                return Err(format!(
                    "--no-function-linker applies to `prepare --run`\n{USAGE}"
                ));
            }
            options.no_function_linker = true;
            index += 1;
            continue;
        }
        if flag == "--clear-cache" {
            if step != Step::All {
                return Err(format!("--clear-cache applies to `prepare --run`\n{USAGE}"));
            }
            options.clear_cache = true;
            index += 1;
            continue;
        }
        if flag == "--pipeline" {
            if step != Step::All {
                return Err(format!(
                    "--pipeline applies to `prepare` / `prepare --run`\n{USAGE}"
                ));
            }
            if options.pipeline {
                return Err("--pipeline is given twice".into());
            }
            options.pipeline = true;
            index += 1;
            continue;
        }
        if flag == "--parallel-races" {
            if step != Step::All {
                return Err(format!(
                    "--parallel-races applies to `prepare --run` or `prepare --pipeline`\n{USAGE}"
                ));
            }
            if options.parallel_races {
                return Err("--parallel-races is given twice".into());
            }
            options.parallel_races = true;
            index += 1;
            continue;
        }
        if flag == "--parallel-provider" {
            if step != Step::All {
                return Err(format!(
                    "--parallel-provider applies to `prepare --pipeline`\n{USAGE}"
                ));
            }
            let spec = rest
                .get(index + 1)
                .ok_or("--parallel-provider requires a provider name or directory")?;
            options.parallel_providers.push(spec.clone());
            index += 2;
            continue;
        }
        if flag == "--array-bounds" {
            if step != Step::All {
                return Err(format!(
                    "--array-bounds applies to `prepare --run` or `prepare --pipeline`\n{USAGE}"
                ));
            }
            if options.array_bounds {
                return Err("--array-bounds is given twice".into());
            }
            options.array_bounds = true;
            index += 1;
            continue;
        }
        if flag == "--bounds-provider" {
            if step != Step::All {
                return Err(format!(
                    "--bounds-provider applies to `prepare --run` or `prepare --pipeline`\n{USAGE}"
                ));
            }
            let dir = rest
                .get(index + 1)
                .ok_or("--bounds-provider requires a provider name or directory")?;
            options.bounds_providers.push(dir.clone());
            index += 2;
            continue;
        }
        if flag == "--value-overflow" {
            if step != Step::All {
                return Err(format!(
                    "--value-overflow applies to `prepare --pipeline`\n{USAGE}"
                ));
            }
            if options.value_overflow {
                return Err("--value-overflow is given twice".into());
            }
            options.value_overflow = true;
            index += 1;
            continue;
        }
        if flag == "--event-concurrency" {
            if step != Step::All {
                return Err(format!(
                    "--event-concurrency applies to `prepare --pipeline`\n{USAGE}"
                ));
            }
            if options.event_concurrency {
                return Err("--event-concurrency is given twice".into());
            }
            options.event_concurrency = true;
            index += 1;
            continue;
        }
        if flag == "--fail-on-severity" {
            if step != Step::All {
                return Err(format!(
                    "--fail-on-severity applies to `prepare --run` or `prepare --pipeline`\n{USAGE}"
                ));
            }
            if options.fail_on_severity.is_some() {
                return Err("--fail-on-severity is given twice".into());
            }
            let raw = rest
                .get(index + 1)
                .ok_or("--fail-on-severity requires a level (low|medium|high|critical)")?;
            options.fail_on_severity = Some(
                qcore_c_gateway::parallel_race::UnsafeSeverity::parse_cli(raw)?,
            );
            index += 2;
            continue;
        }
        if let Some(preset) = CheckerPreset::from_flag(flag) {
            if step != Step::All {
                return Err(format!("{flag} applies to `prepare --run`\n{USAGE}"));
            }
            if let Some(existing) = options.preset {
                if existing == preset {
                    return Err(format!("{flag} is given twice"));
                }
                return Err(format!(
                    "{flag} cannot be combined with {}",
                    existing.label()
                ));
            }
            options.preset = Some(preset);
            index += 1;
            continue;
        }
        if flag == "--run" {
            if step != Step::All {
                return Err(format!(
                    "--run needs both steps; use `prepare --run`\n{USAGE}"
                ));
            }
            if options.run {
                return Err("--run is given twice".into());
            }
            options.run = true;
            index += 1;
            continue;
        }
        let value = rest
            .get(index + 1)
            .ok_or_else(|| format!("{flag} requires a value\n{USAGE}"))?
            .clone();
        let twice = || format!("{flag} is given twice");
        let set_text = |slot: &mut Option<String>| {
            if slot.replace(value.clone()).is_some() {
                return Err(twice());
            }
            Ok(())
        };
        let set_path = |slot: &mut Option<PathBuf>| {
            if slot.replace(PathBuf::from(&value)).is_some() {
                return Err(twice());
            }
            Ok(())
        };
        match flag {
            "--fluent-bit" => set_path(&mut options.fluent_bit)?,
            "--output" => set_path(&mut options.output)?,
            "--repository" => set_path(&mut options.repository)?,
            "--revision" if step != Step::Monkey => set_text(&mut options.revision)?,
            "--clang" => set_text(&mut options.clang)?,
            "--clangxx" => set_text(&mut options.clangxx)?,
            "--cmake" => set_text(&mut options.cmake)?,
            "--jobs" => {
                crate::parallel::resolve_jobs(Some(&value))?;
                set_text(&mut options.jobs)?;
            }
            "--build-jobs" => {
                let jobs = value
                    .parse::<usize>()
                    .ok()
                    .filter(|jobs| *jobs > 0)
                    .ok_or_else(|| {
                        format!("--build-jobs needs a positive integer, not `{value}`")
                    })?;
                if options.build_jobs.replace(jobs).is_some() {
                    return Err(twice());
                }
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
        index += 2;
    }
    if options.build_jobs.is_some() && step == Step::Monkey {
        return Err(format!(
            "--build-jobs sets the Fluent Bit builds' parallelism; prepare monkey builds nothing\n{USAGE}"
        ));
    }
    if options.jobs.is_some() && !options.run {
        return Err("--jobs sets the chained audit's job count; it needs --run".into());
    }
    if options.no_function_linker && !options.run {
        return Err("--no-function-linker controls the chained audit; it needs --run".into());
    }
    if options.parallel_races && !options.run && !options.pipeline {
        return Err(
            "--parallel-races controls the chained audit or pipeline; it needs --run or --pipeline"
                .into(),
        );
    }
    if !options.parallel_providers.is_empty() && !options.pipeline {
        return Err(
            "--parallel-provider configures the prepared pipeline; it needs --pipeline".into(),
        );
    }
    if options.array_bounds && !options.run && !options.pipeline {
        return Err(
            "--array-bounds controls the chained audit or pipeline; it needs --run or --pipeline"
                .into(),
        );
    }
    if !options.bounds_providers.is_empty() && !options.run && !options.pipeline {
        return Err(
            "--bounds-provider controls the chained audit or pipeline; it needs --run or --pipeline"
                .into(),
        );
    }
    if options.value_overflow && !options.pipeline {
        return Err(
            "--value-overflow configures the prepared pipeline; it needs --pipeline".into(),
        );
    }
    if options.event_concurrency && !options.pipeline {
        return Err(
            "--event-concurrency configures the prepared pipeline; it needs --pipeline".into(),
        );
    }
    if let Some(preset) = options.preset
        && !options.run
    {
        return Err(format!(
            "{} controls the chained audit; it needs --run",
            preset.label()
        ));
    }
    if step == Step::Monkey && options.fluent_bit.is_none() {
        return Err(format!(
            "prepare monkey requires --fluent-bit DIR (the checkout whose lib/monkey is copied)\n{USAGE}"
        ));
    }
    Ok((step, options))
}

/// Parse, prepare and optionally run. Returns the process exit code.
pub fn main(arguments: Vec<String>) -> ExitCode {
    match run(&arguments) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("audit preparation rejected: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[String]) -> Result<ExitCode, String> {
    if arguments.first().map(String::as_str) == Some("pipeline")
        || (arguments.first().map(String::as_str) == Some("--pipeline")
            && arguments.get(1).is_some_and(|next| !next.starts_with('-')))
    {
        return Ok(crate::pipeline::main(arguments[1..].to_vec()));
    }
    let (step, options) = parse(arguments)?;
    eprintln!("prepare: checking checkout and tools");
    let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
    let repository = repository_root(options.repository.as_deref(), &cwd)?;
    let tools = Tools {
        clang: options.clang.clone().unwrap_or_else(|| "clang".into()),
        clangxx: options.clangxx.clone().unwrap_or_else(|| "clang++".into()),
        cmake: options.cmake.clone().unwrap_or_else(|| "cmake".into()),
    };
    let revision = options.revision.clone().unwrap_or_else(|| "HEAD".into());
    let default_upstream = || {
        repository
            .parent()
            .map(|parent| parent.join("fluent-bit"))
            .ok_or_else(|| "the repository has no parent directory".to_owned())
    };
    match step {
        Step::ClangBuild => {
            let upstream = match &options.fluent_bit {
                Some(path) => path.clone(),
                None => default_upstream()?,
            };
            let prepared = prepare_clang_build(&ClangBuildRequest {
                repository: &repository,
                fluent_bit: &upstream,
                revision: &revision,
                output: options.output.as_deref(),
                tools: &tools,
                build_jobs: build_jobs(&options),
                skip_native_build: false,
            })?;
            println!("{}", prepared.config_path.display());
            if options.link {
                let linked = link(&prepared, &repository, &tools, &options)?;
                println!("{}", linked.artifact.display());
                println!("{}", linked.candidate.display());
            }
            Ok(ExitCode::SUCCESS)
        }
        Step::Monkey => {
            let upstream = options
                .fluent_bit
                .as_deref()
                .ok_or("prepare monkey requires --fluent-bit DIR")?;
            let prepared = prepare_monkey(&MonkeyRequest {
                repository: &repository,
                fluent_bit: upstream,
                output: options.output.as_deref(),
                tools: &tools,
            })?;
            println!("{}", prepared.database.display());
            Ok(ExitCode::SUCCESS)
        }
        Step::All => {
            let upstream = match &options.fluent_bit {
                Some(path) => path.clone(),
                None => default_upstream()?,
            };
            prepare_all(
                &options,
                arguments,
                &cwd,
                &repository,
                &upstream,
                &revision,
                &tools,
            )
        }
    }
}

/// Card FLUENT-BIT-LINK-PREPARE: link `fluent-bit` in the prepared build
/// tree and read the link (`--link`).
fn link(
    prepared: &ClangBuildPrepared,
    repository: &Path,
    tools: &Tools,
    options: &Options,
) -> Result<crate::link_resolution::LinkPrepared, String> {
    crate::link_resolution::prepare_link(&crate::link_resolution::LinkRequest {
        source: &prepared.source,
        build: &prepared.build,
        database: &prepared.database,
        cmake: &tools.cmake,
        jobs: build_jobs(options),
        output: &prepared.output.join("link-resolution"),
        profile_directory: &repository.join("contract/profiles/fluent-bit"),
    })
}

/// Card AUDIT-WALL-TIME-MEASURE: the parallelism of every build preparation
/// runs: `--build-jobs N`, else the host's available parallelism, else 2 (the
/// former fixed figure) when the host's cannot be read.
fn build_jobs(options: &Options) -> usize {
    options.build_jobs.unwrap_or_else(|| {
        std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get)
    })
}

/// `cmake --build BUILD --target TARGETS... -jJOBS`: the argv of each
/// `cmake --build` step of `prepare clang-build`, recorded as run.
fn cmake_build_command(cmake: &str, build: &str, targets: &[&str], jobs: usize) -> Vec<String> {
    let mut command: Vec<String> = vec![
        cmake.to_owned(),
        "--build".into(),
        build.to_owned(),
        "--target".into(),
    ];
    command.extend(targets.iter().map(|target| (*target).to_owned()));
    command.push(format!("-j{jobs}"));
    command
}

/// The QCore-C repository whose profiles and providers preparation names.
/// The scripts used their own location; the binary uses `--repository`, or the
/// working directory if it is a checkout of the tool's own repository (the
/// scripts there are run), and refuses one without the CMetrics profile.
fn repository_root(flag: Option<&Path>, cwd: &Path) -> Result<PathBuf, String> {
    let candidate = flag.map_or_else(|| cwd.to_owned(), |path| cwd.join(path));
    let root = strict_resolve(&candidate)?;
    if !root
        .join("contract/profiles/cmetrics-counter/profile.json")
        .is_file()
    {
        return Err(format!(
            "{} is not the QCore-C repository (no contract/profiles/cmetrics-counter/profile.json); \
             run from the repository root or pass --repository DIR",
            root.display()
        ));
    }
    if flag.is_none() {
        accept_default(&root, "--repository DIR")?;
    }
    Ok(root)
}

struct Tools {
    clang: String,
    clangxx: String,
    cmake: String,
}

struct ClangBuildRequest<'a> {
    repository: &'a Path,
    fluent_bit: &'a Path,
    revision: &'a str,
    output: Option<&'a Path>,
    tools: &'a Tools,
    /// Card AUDIT-WALL-TIME-MEASURE: `-jN` of both `cmake --build` steps.
    build_jobs: usize,
    /// Skip the POSIX `cmetrics-static` native compile and Make target-help
    /// scan (used on Windows `clang-cl` `--fb-windows-plugin` runs where CMake
    /// configure already emits `compile_commands.json` and generated headers).
    skip_native_build: bool,
}

struct ClangBuildPrepared {
    pin: String,
    upstream: PathBuf,
    output: PathBuf,
    source: PathBuf,
    build: PathBuf,
    database: PathBuf,
    config_path: PathBuf,
    provenance_path: PathBuf,
    clang: String,
    clangxx: String,
    compiler_version: String,
    configure: Vec<String>,
}

/// Port of the retired CMetrics Clang-build preparation script.
fn prepare_clang_build(request: &ClangBuildRequest) -> Result<ClangBuildPrepared, String> {
    let upstream = strict_resolve(request.fluent_bit)?;
    let profile_dir = request
        .repository
        .join("contract/profiles/cmetrics-counter");
    let profile: Value = serde_json::from_str(&read_text(&profile_dir.join("profile.json"))?)
        .map_err(|error| format!("{}: {error}", profile_dir.join("profile.json").display()))?;
    let pin = capture(
        "git",
        &[
            "-C",
            text(&upstream)?,
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{}^{{commit}}", request.revision),
        ],
    )?;
    let pinned = profile["pins"]["fluent-bit"]["git_commit"]
        .as_str()
        .ok_or("the CMetrics profile has no pins.fluent-bit.git_commit")?;
    let historical = pin == pinned;
    let output = resolve(&request.output.map_or_else(
        || {
            request
                .repository
                .join("build/cycle19/revisions")
                .join(&pin)
        },
        Path::to_owned,
    ))?;
    let source = output.join("fluent-bit-clang-source");
    let build = output.join("fluent-bit-clang-production");
    if output.starts_with(&upstream) || source == upstream {
        return Err("use an output outside the upstream checkout".into());
    }
    let (Some(clang), Some(clangxx)) = (which(&request.tools.clang), which(&request.tools.clangxx))
    else {
        return Err("both Clang C and C++ compilers are required".into());
    };
    let compiler_version = capture(&clang, &["--version"])?;
    if !compiler_version.contains("clang version") {
        return Err("C compiler does not identify itself as Clang".into());
    }
    create_dir_all(&output)?;
    if !source.exists() {
        eprintln!(
            "prepare: cloning {} into {}",
            upstream.display(),
            source.display()
        );
        // No shared object alternates: the persistent checkout is independent.
        capture(
            "git",
            &[
                "clone",
                "--no-hardlinks",
                "--no-checkout",
                text(&upstream)?,
                text(&source)?,
            ],
        )?;
        #[cfg(windows)]
        {
            capture(
                "git",
                &["-C", text(&source)?, "config", "core.longpaths", "true"],
            )?;
            // Preserve exact Git blob LF bytes on disk so pinned-byte checks
            // match `git show HEAD:<path>` on Windows hosts with autocrlf=true.
            capture(
                "git",
                &["-C", text(&source)?, "config", "core.autocrlf", "false"],
            )?;
        }
        capture("git", &["-C", text(&source)?, "checkout", "--detach", &pin])?;
    }
    eprintln!("prepare: validating source {}", source.display());
    if !source.join(".git").is_dir() {
        return Err("existing source is not an independent Git checkout".into());
    }
    if capture("git", &["-C", text(&source)?, "rev-parse", "HEAD"])? != pin {
        return Err("existing source has a different revision; choose a fresh output".into());
    }
    let tracked_changes = || {
        capture(
            "git",
            &[
                "-C",
                text(&source)?,
                "status",
                "--porcelain",
                "--untracked-files=no",
            ],
        )
    };
    #[cfg(windows)]
    let restore_eol_only = || -> Result<(), String> {
        // CMake's `configure_file` in `lib/msgpack-c` rewrites tracked headers
        // with CRLF on Windows. Restore them only when the diff is strictly
        // line-ending-only (`git diff --ignore-cr-at-eol --quiet` exits 0).
        if !tracked_changes()?.is_empty() {
            let eol_only = Command::new("git")
                .args([
                    "-C",
                    text(&source)?,
                    "diff",
                    "--ignore-cr-at-eol",
                    "--quiet",
                ])
                .status()
                .is_ok_and(|s| s.success());
            if eol_only {
                capture("git", &["-C", text(&source)?, "checkout", "--", "."])?;
            }
        }
        Ok(())
    };
    #[cfg(windows)]
    restore_eol_only()?;
    if !tracked_changes()?.is_empty() {
        return Err("existing source has tracked changes; choose a fresh output".into());
    }
    if source.join(".git/objects/info/alternates").exists() {
        return Err("existing source borrows Git objects; use an independent clone".into());
    }
    create_dir_all(&build)?;
    let cache = build.join("CMakeCache.txt");
    if cache.exists() {
        let values = cmake_cache(&read_text(&cache)?);
        let home = lookup_exact(&values, "CMAKE_HOME_DIRECTORY:INTERNAL");
        if !home.is_some_and(|cached| same_file(cached, text(&source).unwrap_or(""))) {
            return Err("build cache belongs to another source; choose a fresh output".into());
        }
        let cached = lookup_typed(&values, "CMAKE_C_COMPILER");
        if !cached.is_some_and(|cached| same_file(cached, &clang)) {
            return Err("build cache uses another compiler; choose a fresh output".into());
        }
    }
    let mut configure: Vec<String> = vec![
        request.tools.cmake.clone(),
        "-S".into(),
        text(&source)?.into(),
        "-B".into(),
        text(&build)?.into(),
    ];
    if crate::compile_db::is_clang_cl_driver(&clang) {
        configure.push("-G".into());
        configure.push("Ninja".into());
        configure.push(format!("-DCMAKE_C_COMPILER={clang}"));
        configure.push(format!("-DCMAKE_CXX_COMPILER={clangxx}"));
        configure.push("-DCMAKE_C_STANDARD=17".into());
        configure.push("-DCMAKE_C_FLAGS:STRING=/std:c17".into());
        if let Ok(openssl_root) = std::env::var("OPENSSL_ROOT_DIR")
            && !openssl_root.is_empty()
        {
            configure.push(format!("-DOPENSSL_ROOT_DIR={openssl_root}"));
        }
    } else {
        configure.push(format!("-DCMAKE_C_COMPILER={clang}"));
        configure.push(format!("-DCMAKE_CXX_COMPILER={clangxx}"));
        configure.push("-DCMAKE_C_STANDARD=17".into());
        configure.push("-DCMAKE_C_FLAGS:STRING=-std=gnu17".into());
    }
    configure.extend([
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into(),
        "-DFLB_DEV=ON".into(),
        "-DFLB_EXAMPLES=ON".into(),
    ]);
    logged(&configure, &build.join("configure.log"))?;
    let (native, generated) = if request.skip_native_build {
        let build_text = text(&build)?;
        let help = capture(
            &request.tools.cmake,
            &["--build", build_text, "--target", "help"],
        )?;
        let header_targets = generated_header_custom_targets(&help);
        let generated = (!header_targets.is_empty()).then(|| {
            cmake_build_command(
                &request.tools.cmake,
                build_text,
                &header_targets,
                request.build_jobs,
            )
        });
        if let Some(command) = &generated {
            logged(command, &build.join("generated-inputs-build.log"))?;
        }
        (Vec::new(), generated)
    } else {
        let native = cmake_build_command(
            &request.tools.cmake,
            text(&build)?,
            &["cmetrics-static"],
            request.build_jobs,
        );
        logged(&native, &build.join("native-build.log"))?;
        // Card CURRENT-RUN-DEFECTS: the build-time generated inputs, so every
        // unit of the database preprocesses under its own command.
        let build_text = text(&build)?;
        let help = capture(
            &request.tools.cmake,
            &["--build", build_text, "--target", "help"],
        )?;
        let generated_targets = generated_input_targets(&help);
        let generated = (!generated_targets.is_empty()).then(|| {
            cmake_build_command(
                &request.tools.cmake,
                build_text,
                &generated_targets,
                request.build_jobs,
            )
        });
        if let Some(command) = &generated {
            logged(command, &build.join("generated-inputs-build.log"))?;
        }
        (native, generated)
    };
    let database = build.join("compile_commands.json");
    let entries = JsonText::parse(&read_text(&database)?)
        .map_err(|error| format!("{}: {error}", database.display()))?;
    let JsonText::Array(entries) = entries else {
        return Err(format!("{} is not a JSON array", database.display()));
    };
    let selected_source = source.join("lib/cmetrics/src/cmt_counter.c");
    let mut selected = Vec::new();
    for entry in &entries {
        let file = entry
            .get("file")
            .and_then(JsonText::as_str)
            .ok_or("compile database entry without a file")?;
        if resolve(Path::new(file))? == selected_source {
            selected.push(entry.clone());
        }
    }
    if selected.len() != 1 {
        return Err("expected exactly one compiled cmt_counter.c entry".into());
    }
    #[cfg(windows)]
    restore_eol_only()?;
    if !tracked_changes()?.is_empty() {
        return Err("native build changed tracked source files".into());
    }
    let audit_path = profile_dir.join("audit.json");
    let mut config = JsonText::parse(&read_text(&audit_path)?)
        .map_err(|error| format!("{}: {error}", audit_path.display()))?;
    let config_path = build.join("cmetrics-audit.json.config");
    config.set("profile_directory", JsonText::string(text(&profile_dir)?))?;
    config.set("checkout", JsonText::string(text(&source)?))?;
    config.set("compile_database", JsonText::string(text(&database)?))?;
    config.set(
        "report",
        JsonText::string(text(&build.join("cmetrics-audit.json"))?),
    )?;
    if historical {
        let contracts = config
            .get_mut("source_contracts")
            .ok_or("audit.json has no source_contracts")?;
        contracts.set(
            "configuration",
            JsonText::string(text(&profile_dir.join("source-contracts.json"))?),
        )?;
        contracts.set(
            "source_rules",
            JsonText::string(text(&request.repository.join(
                "providers/quirin-provider-shared/contracts/library/source_projection.qv",
            ))?),
        )?;
    } else {
        config.set("source_revision_policy", JsonText::string("checkout_head"))?;
        config.remove("source_contracts")?;
    }
    write_text(&config_path, &config.to_indented_text()?)?;
    let provenance = JsonText::Object(vec![
        ("schema_version".into(), JsonText::Integer(1)),
        ("source_revision".into(), JsonText::string(&pin)),
        (
            "requested_revision".into(),
            JsonText::string(request.revision),
        ),
        (
            "source_revision_policy".into(),
            JsonText::string(if historical {
                "profile_pin"
            } else {
                "checkout_head"
            }),
        ),
        ("upstream".into(), JsonText::string(text(&upstream)?)),
        ("source".into(), JsonText::string(text(&source)?)),
        ("build".into(), JsonText::string(text(&build)?)),
        (
            "compiler_version".into(),
            JsonText::string(&compiler_version),
        ),
        (
            "configure_command".into(),
            JsonText::strings(configure.clone()),
        ),
        ("native_build_command".into(), JsonText::strings(native)),
        (
            "generated_inputs_build_command".into(),
            generated.map_or(JsonText::Null, JsonText::strings),
        ),
        (
            "compile_database_sha256".into(),
            JsonText::string(digest(&database)?),
        ),
        ("compile_entry".into(), selected.remove(0)),
        (
            "source_sha256".into(),
            JsonText::string(digest(&selected_source)?),
        ),
        (
            "cmake_cache_sha256".into(),
            JsonText::string(digest(&cache)?),
        ),
        (
            "static_library_sha256".into(),
            if request.skip_native_build {
                JsonText::Null
            } else {
                JsonText::string(digest(&build.join("library/libcmetrics.a"))?)
            },
        ),
        ("scope".into(), JsonText::string(CLANG_BUILD_SCOPE)),
    ]);
    let provenance_path = build.join("build-provenance.json");
    write_text(&provenance_path, &provenance.to_indented_text()?)?;
    Ok(ClangBuildPrepared {
        pin,
        upstream,
        output,
        source,
        build,
        database,
        config_path,
        provenance_path,
        clang,
        clangxx,
        compiler_version,
        configure,
    })
}

struct MonkeyRequest<'a> {
    repository: &'a Path,
    fluent_bit: &'a Path,
    output: Option<&'a Path>,
    tools: &'a Tools,
}

struct MonkeyPrepared {
    marker: PathBuf,
    database: PathBuf,
    command: Vec<String>,
}

/// Port of the retired Cycle 19 Monkey preparation script.
fn prepare_monkey(request: &MonkeyRequest) -> Result<MonkeyPrepared, String> {
    eprintln!("prepare: preparing Monkey inputs");
    let upstream = strict_resolve(request.fluent_bit)?;
    let out = resolve(
        &request
            .output
            .map_or_else(|| request.repository.join("build/cycle19"), Path::to_owned),
    )?;
    let clang = which(&request.tools.clang);
    let clangxx = which(&request.tools.clangxx);
    let (Some(clang), Some(clangxx)) = (clang, clangxx) else {
        return Err("explicit Clang C and C++ compilers are required for audit preparation".into());
    };
    if !capture(&clang, &["--version"])?.contains("clang version") {
        return Err("explicit Clang C and C++ compilers are required for audit preparation".into());
    }
    let cache = out.join("monkey-build/CMakeCache.txt");
    if cache.exists() {
        let values = cmake_cache(&read_text(&cache)?);
        for (key, expected) in [
            ("CMAKE_C_COMPILER", &clang),
            ("CMAKE_CXX_COMPILER", &clangxx),
        ] {
            if !lookup_typed(&values, key).is_some_and(|cached| same_file(cached, expected)) {
                return Err(
                    "existing Monkey build uses another compiler; choose a fresh --output directory"
                        .into(),
                );
            }
        }
    }
    let upstream_text = text(&upstream)?;
    let revision = capture("git", &["-C", upstream_text, "rev-parse", "HEAD"])?;
    if !capture(
        "git",
        &[
            "-C",
            upstream_text,
            "status",
            "--porcelain",
            "--",
            "lib/monkey",
        ],
    )?
    .is_empty()
    {
        return Err(
            "Fluent Bit lib/monkey has local changes; source revision would be ambiguous".into(),
        );
    }
    let marker = out.join("qcore-monkey-inputs.json");
    if out.exists() && !directory_is_empty(&out)? && !marker.exists() {
        return Err(format!(
            "{} is not a managed QCore Monkey input directory; choose a fresh output",
            out.display()
        ));
    }
    create_dir_all(&out)?;
    let source = out.join("monkey-source");
    let build = out.join("monkey-build");
    let tracked = run_raw(
        "git",
        &["-C", upstream_text, "ls-files", "-z", "--", "lib/monkey"],
    )?;
    let names: Vec<String> = tracked
        .split('\0')
        .filter(|name| !name.is_empty())
        .map(|name| {
            Path::new(name)
                .strip_prefix("lib/monkey")
                .map_err(|_| format!("{name} is not under lib/monkey"))
                .and_then(|relative| text(relative).map(str::to_owned))
        })
        .collect::<Result<_, _>>()?;
    if names.is_empty() {
        return Err("checkout has no tracked Monkey source files".into());
    }
    let upstream_monkey = upstream.join("lib/monkey");
    let source_hashes = file_hashes(&upstream_monkey, names.iter().map(String::as_str))?;
    let mut metadata = JsonText::Object(vec![
        ("schema_version".into(), JsonText::Integer(1)),
        ("source_revision".into(), JsonText::string(&revision)),
        ("upstream".into(), JsonText::string(upstream_text)),
        ("source".into(), JsonText::string(text(&source)?)),
        ("build".into(), JsonText::string(text(&build)?)),
        ("source_sha256".into(), hashes_json(&source_hashes)),
        ("status".into(), JsonText::string("configuring")),
    ]);
    if marker.exists() {
        let previous = JsonText::parse(&read_text(&marker)?)
            .map_err(|error| format!("{}: {error}", marker.display()))?;
        if !matches!(previous, JsonText::Object(_)) {
            return Err(format!("{} is not a JSON object", marker.display()));
        }
        let recorded: BTreeMap<String, Option<String>> = match previous.get("source_sha256") {
            None => BTreeMap::new(),
            Some(JsonText::Object(entries)) => entries
                .iter()
                .filter(|(name, _)| !GENERATED_SOURCE_FILES.contains(&name.as_str()))
                .map(|(name, digest)| (name.clone(), digest.as_str().map(str::to_owned)))
                .collect(),
            Some(_) => {
                return Err("managed input identity changed; use a fresh output directory".into());
            }
        };
        let expected: BTreeMap<String, Option<String>> = source_hashes
            .iter()
            .map(|(name, digest)| (name.clone(), Some(digest.clone())))
            .collect();
        if previous.get("source_revision").and_then(JsonText::as_str) != Some(revision.as_str())
            || recorded != expected
        {
            return Err("managed input identity changed; use a fresh output directory".into());
        }
    }
    if source.exists() {
        if file_hashes(&source, names.iter().map(String::as_str))? != source_hashes {
            return Err("persistent source copy changed; use a fresh output directory".into());
        }
    } else {
        write_text(&marker, &metadata.to_indented_text()?)?;
        for name in &names {
            let destination = source.join(name);
            if let Some(parent) = destination.parent() {
                create_dir_all(parent)?;
            }
            copy_with_times(&upstream_monkey.join(name), &destination)?;
        }
    }
    let known: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let extras = regular_files(&source)?;
    if extras.iter().any(|name| {
        !known.contains(name.as_str()) && !GENERATED_SOURCE_FILES.contains(&name.as_str())
    }) {
        return Err("persistent source copy has unexpected extra files".into());
    }
    write_text(&marker, &metadata.to_indented_text()?)?;
    let mut command: Vec<String> = vec![
        request.tools.cmake.clone(),
        "-S".into(),
        text(&source)?.into(),
        "-B".into(),
        text(&build)?.into(),
        format!("-DCMAKE_C_COMPILER={clang}"),
        format!("-DCMAKE_CXX_COMPILER={clangxx}"),
        "-DCMAKE_C_STANDARD=17".into(),
        "-DCMAKE_C_FLAGS:STRING=-std=gnu17".into(),
        "-DCMAKE_BUILD_TYPE=Debug".into(),
        "-DCMAKE_EXPORT_COMPILE_COMMANDS=ON".into(),
        "-DMK_EVENT_LOOP_LIBEVENT=ON".into(),
        "-DMK_EVENT_LOOP_EPOLL=OFF".into(),
        "-DMK_EVENT_LOOP_KQUEUE=OFF".into(),
        "-DMK_EVENT_LOOP_POLL=OFF".into(),
        "-DMK_EVENT_LOOP_SELECT=OFF".into(),
        "-DMK_WITHOUT_BIN=ON".into(),
        "-DMK_WITHOUT_CONF=ON".into(),
        "-DMK_TLS=OFF".into(),
        "-DMK_TESTS=OFF".into(),
    ];
    command.extend(
        [
            "AUTH",
            "CGI",
            "CHEETAH",
            "DIRLISTING",
            "FASTCGI",
            "LOGGER",
            "MANDRIL",
        ]
        .map(|name| format!("-DMK_PLUGIN_{name}=OFF")),
    );
    logged_with_order(&command, &out.join("configure.log"), true)?;
    let database = build.join("compile_commands.json");
    let entries = JsonText::parse(&read_text(&database)?)
        .map_err(|error| format!("{}: {error}", database.display()))?;
    let JsonText::Array(entries) = entries else {
        return Err(format!("{} is not a JSON array", database.display()));
    };
    let mut event = Vec::new();
    for entry in &entries {
        let file = entry
            .get("file")
            .and_then(JsonText::as_str)
            .ok_or("compile database entry without a file")?;
        if pure_posix(file).ends_with("/mk_core/mk_event.c") {
            event.push(entry);
        }
    }
    let libevent = |entry: &JsonText| match entry.get("command") {
        Some(JsonText::String(command)) => command.contains("-DMK_EVENT_LOOP_LIBEVENT"),
        Some(JsonText::Array(words)) => words
            .iter()
            .any(|word| word.as_str() == Some("-DMK_EVENT_LOOP_LIBEVENT")),
        _ => false,
    };
    if event.len() != 1 || !libevent(event[0]) {
        return Err("generated database lacks the unique Libevent mk_event.c entry".into());
    }
    for entry in &entries {
        let file = entry.get("file").and_then(JsonText::as_str).unwrap_or("");
        let directory = entry.get("directory").and_then(JsonText::as_str);
        let directory_ok = directory.is_some_and(|directory| Path::new(directory).is_dir());
        if !Path::new(file).is_file() || !directory_ok {
            return Err(
                "generated compile database has missing source or working directories".into(),
            );
        }
    }
    let generated: Vec<&str> = GENERATED_SOURCE_FILES
        .iter()
        .copied()
        .filter(|name| source.join(name).is_file())
        .collect();
    metadata.set("status", JsonText::string("configured"))?;
    metadata.set("cmake_command", JsonText::strings(command.clone()))?;
    metadata.set(
        "compile_entries",
        JsonText::Integer(i128::try_from(entries.len()).map_err(|error| error.to_string())?),
    )?;
    metadata.set(
        "compiler",
        JsonText::string(text(&resolve(Path::new(&clang))?)?),
    )?;
    metadata.set(
        "compiler_version",
        JsonText::string(capture(&clang, &["--version"])?),
    )?;
    metadata.set(
        "generated_source_sha256",
        hashes_json(&file_hashes(&source, generated)?),
    )?;
    metadata.set("compile_database", JsonText::string(text(&database)?))?;
    metadata.set(
        "compile_database_sha256",
        JsonText::string(digest(&database)?),
    )?;
    write_text(&marker, &metadata.to_indented_text()?)?;
    Ok(MonkeyPrepared {
        marker,
        database,
        command,
    })
}

/// Both steps into one output, the provenance record, and the optional run.
fn prepare_all(
    options: &Options,
    arguments: &[String],
    cwd: &Path,
    repository: &Path,
    fluent_bit: &Path,
    revision: &str,
    tools: &Tools,
) -> Result<ExitCode, String> {
    let upstream = strict_resolve(fluent_bit)?;
    let pin = capture(
        "git",
        &[
            "-C",
            text(&upstream)?,
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{revision}^{{commit}}"),
        ],
    )?;
    let output = match &options.output {
        Some(path) => path.clone(),
        None => repository.join("build/cycle19/clang").join(&pin),
    };
    let jobs = build_jobs(options);
    // A chained run checks its Clang before the long build, not after it.
    let audit_clang = if options.run {
        Some(chained_clang(tools)?)
    } else {
        None
    };
    let executable = if options.run {
        Some(std::env::current_exe().map_err(|error| error.to_string())?)
    } else {
        None
    };
    let windows_plugin_mode = options.preset == Some(CheckerPreset::WindowsPlugin);
    let windows_preset = matches!(
        options.preset,
        Some(CheckerPreset::WindowsPlugin | CheckerPreset::WindowsCore)
    );
    if options.checker_selection().is_some() && !windows_plugin_mode {
        let audit_bin = executable.as_deref().ok_or(
            "--fluent-bit-core / --fb-core / --fluent-bit-plugin / --fb-plugin requires --run",
        )?;
        prepare_user_crate_checkers(repository, audit_bin, options.verbose)?;
    }
    let started = Instant::now();
    if options.verbose {
        eprintln!(
            "[prepare] step 1/3: clang-build revision={pin} output={}",
            output.display()
        );
    }
    let clang_build = prepare_clang_build(&ClangBuildRequest {
        repository,
        fluent_bit: &upstream,
        revision,
        output: Some(&output),
        tools,
        build_jobs: jobs,
        skip_native_build: windows_preset && crate::compile_db::is_clang_cl_driver(&tools.clang),
    })?;
    if clang_build.pin != pin {
        return Err("the Fluent Bit revision moved during preparation".into());
    }
    if options.verbose {
        eprintln!(
            "[prepare] step 1/3 complete ({} ms): database={}",
            started.elapsed().as_millis(),
            clang_build.database.display()
        );
    }
    println!("{}", clang_build.config_path.display());
    let monkey_output = clang_build.output.join("monkey");
    let monkey = if windows_preset {
        None
    } else {
        let monkey_started = Instant::now();
        if options.verbose {
            eprintln!(
                "[prepare] step 2/3: monkey inputs output={}",
                monkey_output.display()
            );
        }
        let monkey = prepare_monkey(&MonkeyRequest {
            repository,
            fluent_bit: &clang_build.source,
            output: Some(&monkey_output),
            tools,
        })?;
        if options.verbose {
            eprintln!(
                "[prepare] step 2/3 complete ({} ms): database={}",
                monkey_started.elapsed().as_millis(),
                monkey.database.display()
            );
        }
        println!("{}", monkey.database.display());
        Some(monkey)
    };
    let linked = if options.link {
        let link_started = Instant::now();
        if options.verbose {
            eprintln!("[prepare] step 3/3: linking fluent-bit for link-resolution");
        }
        let linked = link(&clang_build, repository, tools, options)?;
        if options.verbose {
            eprintln!(
                "[prepare] step 3/3 complete ({} ms): artifact={}",
                link_started.elapsed().as_millis(),
                linked.artifact.display()
            );
        }
        println!("{}", linked.artifact.display());
        println!("{}", linked.candidate.display());
        Some(linked)
    } else {
        None
    };
    let reports = clang_build.output.join("reports");
    let current = chained_current_arguments(
        repository,
        &clang_build.source,
        &clang_build.database,
        monkey.as_ref().map(|m| m.database.as_path()),
        &clang_build.output,
        &reports,
        options,
    )?;
    if options.clear_cache && options.run && options.use_default_fragments() {
        let fragments_dir = clang_build.output.join("function-fragments");
        if fragments_dir.exists() {
            let store = qcore_c_gateway::function_fragment::BinaryFragmentStore::new(
                &fragments_dir,
                qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES,
            )?;
            let summary = store.clear_all()?;
            if options.verbose {
                eprintln!(
                    "[prepare] cleared {} cached file(s) (verdicts={} manifests={} objects={} unit_index={} temp={}) in {}",
                    summary.total(),
                    summary.verdict_files,
                    summary.manifest_files,
                    summary.object_files,
                    summary.unit_index_files,
                    summary.temp_files,
                    fragments_dir.display()
                );
            }
        }
    }
    if options.verbose && options.run {
        eprintln!(
            "[prepare] chaining into `quirin-audit {}`",
            current.join(" ")
        );
    }
    let version = |program: &str| capture(program, &["--version"]);
    let sha = |path: &Path| digest(path);
    let record = json!({
        "schema_version": 1,
        "tool": "quirin-audit prepare",
        "tool_version": env!("CARGO_PKG_VERSION"),
        "build_profile": if cfg!(debug_assertions) { "dev" } else { "release" },
        "argv": std::iter::once("quirin-audit".to_owned()).chain(std::iter::once("prepare".to_owned())).chain(arguments.iter().cloned()).collect::<Vec<_>>(),
        "cwd": cwd,
        "repository": repository,
        "upstream": clang_build.upstream,
        "requested_revision": revision,
        "source_revision": pin,
        "output": clang_build.output,
        "compilers": {
            "c": {
                "requested": tools.clang,
                "path": clang_build.clang,
                "resolved": resolve(Path::new(&clang_build.clang))?,
                "version": clang_build.compiler_version,
            },
            "cxx": {
                "requested": tools.clangxx,
                "path": clang_build.clangxx,
                "resolved": resolve(Path::new(&clang_build.clangxx))?,
                "version": version(&clang_build.clangxx)?,
            },
        },
        "cmake": {"program": tools.cmake, "version": version(&tools.cmake)?},
        "clang_build": {
            "source": clang_build.source,
            "build": clang_build.build,
            "configure_command": clang_build.configure,
            // Card AUDIT-WALL-TIME-MEASURE: the `-jN` of every build above
            // (the provenance record's build argv carries it as run).
            "build_jobs": jobs,
            "configuration": clang_build.config_path,
            "configuration_sha256": sha(&clang_build.config_path)?,
            "provenance": clang_build.provenance_path,
            "provenance_sha256": sha(&clang_build.provenance_path)?,
            "compile_database": clang_build.database,
            "compile_database_sha256": sha(&clang_build.database)?,
        },
        "monkey": match &monkey {
            Some(monkey) => json!({
                "output": monkey_output,
                "cmake_command": monkey.command,
                "marker": monkey.marker,
                "marker_sha256": sha(&monkey.marker)?,
                "compile_database": monkey.database,
                "compile_database_sha256": sha(&monkey.database)?,
            }),
            None => Value::Null,
        },
        "run": {
            "requested": options.run,
            "fluent_bit_core": options.preset == Some(CheckerPreset::Core),
            "fluent_bit_plugin": options.preset.is_some_and(CheckerPreset::is_plugin),
            "current_argv": options.run.then(|| current.clone()),
            "QCORE_CLANG": audit_clang,
        },
        "scope": "provenance of the preparation only; not an input to any verdict. The Clang CMake build is CMake's unmodified output of an independent clone and proves no GCC, code-generation or whole-library equivalence; the C++ compiler is used by preparation only, never by the audit",
    });
    let pipeline_manifest =
        build_prepared_pipeline_manifest(&clang_build.database, &reports, &current, options);
    let pipeline_manifest_path = clang_build.output.join("audit-pipeline.toml");
    let pipeline_manifest_text = crate::pipeline::format_manifest_toml(&pipeline_manifest)?;
    write_text(&pipeline_manifest_path, &pipeline_manifest_text)?;
    let mut pipeline_argv = vec![
        "prepare".to_owned(),
        "pipeline".to_owned(),
        text(&pipeline_manifest_path)?.to_owned(),
    ];
    if options.verbose {
        pipeline_argv.push("--verbose".to_owned());
    }

    let mut record = record;
    record["pipeline"] = json!({
        "manifest": pipeline_manifest_path,
        "manifest_sha256": sha(&pipeline_manifest_path)?,
        "requested": options.pipeline,
        "argv": pipeline_argv,
    });
    if let Some(linked) = linked {
        record["link_resolution"] = linked.record;
    }
    let record_path = clang_build.output.join("prepare.json");
    let record_text = serde_json::to_string_pretty(&record).map_err(|error| error.to_string())?;
    write_text(&record_path, &(record_text + "\n"))?;
    println!("{}", record_path.display());
    if options.pipeline {
        println!("{}", pipeline_manifest_path.display());
    }
    let Some(audit_clang) = audit_clang else {
        return Ok(ExitCode::SUCCESS);
    };
    create_dir_all(&reports)?;
    let executable = executable
        .as_deref()
        .ok_or("missing current executable for --run")?;
    let launch_args = if options.pipeline {
        &pipeline_argv
    } else {
        &current
    };
    eprintln!(
        "running: QCORE_CLANG={audit_clang} {} {}",
        executable.display(),
        launch_args.join(" ")
    );
    let status = Command::new(executable)
        .args(launch_args)
        .env("QCORE_CLANG", &audit_clang)
        .status()
        .map_err(|error| format!("{}: {error}", executable.display()))?;
    Ok(match status.code() {
        Some(0) => ExitCode::SUCCESS,
        Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
        None => ExitCode::FAILURE,
    })
}

/// Build the `providers/package.py checkers` invocation that installs the
/// user-crate checker plugins required by `providers/user-crates-load-path.json`.
fn user_crate_checkers_command(
    repository: &Path,
    audit_bin: &Path,
) -> Result<(&'static str, Vec<String>), String> {
    let python = if cfg!(windows) { "python" } else { "python3" };
    let script = repository.join("providers/package.py");
    Ok((
        python,
        vec![
            text(&script)?.into(),
            "checkers".into(),
            "--audit-bin".into(),
            text(audit_bin)?.into(),
        ],
    ))
}

/// Install and verify the user-crate checker plugins (`quirin-provider-libcurl`,
/// `quirin-provider-onigmo`, `quirin-provider-openssl`, `quirin-provider-sqlite`,
/// `quirin-provider-yyjson`, `quirin-provider-luajit`, `quirin-provider-wamr`)
/// before either Fluent Bit preset loads `providers/user-crates-load-path.json`.
fn prepare_user_crate_checkers(
    repository: &Path,
    audit_bin: &Path,
    verbose: bool,
) -> Result<(), String> {
    let started = Instant::now();
    eprintln!("prepare: building user-crate checker plugins");
    let (python, args) = user_crate_checkers_command(repository, audit_bin)?;
    let output = Command::new(python)
        .args(&args)
        .current_dir(repository)
        .output()
        .map_err(|error| format!("{python} {}: {error}", args.join(" ")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = [stderr.trim(), stdout.trim()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        return Err(format!(
            "user-crate checker preparation failed ({}): {detail}",
            output.status
        ));
    }
    if verbose {
        eprintln!(
            "[prepare] user-crate checker plugins ready ({} ms)",
            started.elapsed().as_millis()
        );
    }
    Ok(())
}

/// Build the `quirin-audit current` argv chained by `prepare --run`.
fn chained_current_arguments(
    repository: &Path,
    source: &Path,
    compile_database: &Path,
    monkey_database: Option<&Path>,
    output: &Path,
    reports: &Path,
    options: &Options,
) -> Result<Vec<String>, String> {
    let mut current: Vec<String> = vec![
        "current".into(),
        "--checkout".into(),
        text(source)?.into(),
        "--profile-directory".into(),
        text(&repository.join("contract/profiles/fluent-bit"))?.into(),
        "--compile-database".into(),
        text(compile_database)?.into(),
    ];
    if let Some(monkey_database) = monkey_database {
        current.extend([
            "--monkey-database".into(),
            text(monkey_database)?.into(),
            // Card CURRENT-MONKEY-LINKED-CONFIGURATION (user decision
            // 2026-11-08, "Analyse linked config"): Monkey is analysed as the
            // compile database configures it, the configuration linked into
            // fluent-bit; the standalone database above is only accounted for.
            "--monkey-linked".into(),
            "--monkey-source-report".into(),
            text(&reports.join("monkey-source.json"))?.into(),
        ]);
    }
    current.extend([
        "--report".into(),
        text(&reports.join("resource-diagnostics.json"))?.into(),
    ]);
    if options.preset == Some(CheckerPreset::WindowsPlugin) {
        current.extend([
            "--selection".into(),
            text(&repository.join(FLUENT_BIT_WINDOWS_PLUGIN_SELECTION))?.into(),
            "--contracts-only".into(),
            "--load-path".into(),
            text(&repository.join("providers/contract-load-path.json"))?.into(),
        ]);
    } else if let Some(selection) = options.checker_selection() {
        current.extend([
            "--selection".into(),
            text(&repository.join(selection))?.into(),
            "--library-providers".into(),
            text(&repository.join(FLUENT_BIT_CORE_LIBRARY_PROVIDERS))?.into(),
        ]);
    }
    if let Some(jobs) = &options.jobs {
        current.extend(["--jobs".into(), jobs.clone()]);
    }
    if options.use_default_fragments() {
        let fragments_dir = output.join("function-fragments");
        current.extend(["--function-linker".into(), text(&fragments_dir)?.into()]);
    }
    if let Some(scan_mode) = options.contract_scan_mode {
        current.extend(["--contract-scan-mode".into(), scan_mode.as_str().into()]);
    }
    if options.parallel_races
        && !options
            .forwarded
            .iter()
            .any(|arg| arg == "--parallel-races")
    {
        current.push("--parallel-races".into());
    }
    if options.array_bounds && !options.forwarded.iter().any(|arg| arg == "--array-bounds") {
        current.push("--array-bounds".into());
    }
    for dir in &options.bounds_providers {
        current.extend(["--bounds-provider".into(), dir.clone()]);
    }
    if let Some(level) = options.fail_on_severity
        && !options
            .forwarded
            .iter()
            .any(|arg| arg == "--fail-on-severity")
    {
        current.extend([
            "--fail-on-severity".into(),
            level.as_str().to_ascii_lowercase(),
        ]);
    }
    if options.verbose
        && !options
            .forwarded
            .iter()
            .any(|arg| arg == "--verbose" || arg == "-v")
    {
        current.push("--verbose".into());
    }
    current.extend(options.forwarded.iter().cloned());
    Ok(current)
}

/// Construct the `quirin-audit-pipeline-v1` manifest written by `prepare` to
/// `<output>/audit-pipeline.toml`, wiring the prepared `current` contract stage
/// followed by the post-contract `parallel-races` and `array-bounds` stages.
fn build_prepared_pipeline_manifest(
    compile_database: &Path,
    reports: &Path,
    current_argv: &[String],
    options: &Options,
) -> crate::pipeline::PipelineManifest {
    // Strip the leading `"current"` token and any post-contract pass flags so
    // the `contracts` stage runs the normal contract audit once and the
    // dedicated `parallel-races` / `array-bounds` stages run afterward.
    let mut contract_args = Vec::new();
    let mut i = usize::from(current_argv.first().map(String::as_str) == Some("current"));
    while i < current_argv.len() {
        match current_argv[i].as_str() {
            "--parallel-races" | "--array-bounds" => {
                i += 1;
            }
            "--bounds-provider" | "--fail-on-severity" => {
                i += 2;
            }
            _ => {
                contract_args.push(current_argv[i].clone());
                i += 1;
            }
        }
    }

    let parallel_enabled = options.pipeline || options.parallel_races;
    let array_bounds_enabled =
        options.pipeline || options.array_bounds || !options.bounds_providers.is_empty();
    let value_overflow_enabled = options.pipeline || options.value_overflow;
    let event_concurrency_enabled = options.pipeline || options.event_concurrency;

    crate::pipeline::PipelineManifest {
        schema: crate::pipeline::SCHEMA_V1.to_owned(),
        name: Some("prepared-audit-pipeline".to_owned()),
        compile_database: Some(compile_database.to_path_buf()),
        source_dirs: Vec::new(),
        output: Some(reports.join("pipeline-report.json")),
        fail_fast: false,
        stages: crate::pipeline::PipelineStages {
            contracts: Some(crate::pipeline::ContractsStageConfig {
                enabled: true,
                config: None,
                args: contract_args,
            }),
            contract_union: None,
            parallel_races: Some(crate::pipeline::ParallelRacesStageConfig {
                enabled: parallel_enabled,
                compile_database: None,
                source_dirs: Vec::new(),
                providers: options.parallel_providers.clone(),
                contracts: Vec::new(),
                fail_on_severity: options
                    .fail_on_severity
                    .map(|s| s.as_str().to_ascii_lowercase()),
                use_default_providers: true,
            }),
            array_bounds: Some(crate::pipeline::ArrayBoundsStageConfig {
                enabled: array_bounds_enabled,
                compile_database: None,
                source_dirs: Vec::new(),
                providers: options.bounds_providers.clone(),
                contracts: Vec::new(),
                show_unknown: true,
                use_default_providers: true,
            }),
            value_overflow: Some(crate::pipeline::ValueOverflowStageConfig {
                enabled: value_overflow_enabled,
                compile_database: None,
                source_dirs: Vec::new(),
                providers: options.bounds_providers.clone(),
                contracts: Vec::new(),
                show_unknown: true,
                use_default_providers: true,
            }),
            event_concurrency: Some(crate::pipeline::EventConcurrencyStageConfig {
                enabled: event_concurrency_enabled,
                compile_database: None,
                source_dirs: Vec::new(),
                contracts: Vec::new(),
                show_unknown: true,
            }),
        },
    }
}

/// The Clang the chained audit runs: the prepared C compiler. An explicit
/// `QCORE_CLANG` naming another executable refuses rather than letting the
/// audit reject every unit after the build.
fn chained_clang(tools: &Tools) -> Result<String, String> {
    let clang = which(&tools.clang).ok_or("both Clang C and C++ compilers are required")?;
    if let Some(configured) = std::env::var_os("QCORE_CLANG") {
        let configured = configured
            .into_string()
            .map_err(|value| format!("non-UTF-8 QCORE_CLANG {value:?}"))?;
        let found = which(&configured)
            .ok_or_else(|| format!("QCORE_CLANG `{configured}` cannot be resolved"))?;
        if !same_file(&found, &clang) {
            return Err(format!(
                "QCORE_CLANG ({configured}) is not the prepared C compiler ({clang}); the audit \
                 requires the compiler its compile database names"
            ));
        }
    }
    Ok(clang)
}

// ---- Python-equivalent helpers -------------------------------------------

fn text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| format!("non-UTF-8 path {}", path.display()))
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read(path)
        .map_err(|error| format!("{}: {error}", path.display()))
        .and_then(decode)
}

fn write_text(path: &Path, contents: &str) -> Result<(), String> {
    fs::write(path, contents).map_err(|error| format!("{}: {error}", path.display()))
}

fn create_dir_all(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|error| format!("{}: {error}", path.display()))
}

fn digest(path: &Path) -> Result<String, String> {
    fs::read(path)
        .map(|bytes| sha256_hex(&bytes))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Python's text mode: strict UTF-8 with universal newlines.
fn decode(bytes: Vec<u8>) -> Result<String, String> {
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    Ok(if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text
    })
}

/// `str.strip()`: Unicode whitespace plus the ASCII separators Python counts.
fn python_strip(text: &str) -> &str {
    text.trim_matches(|character: char| {
        character.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&character)
    })
}

/// `subprocess.run(..., check=True, text=True, capture_output=True).stdout`.
fn run_raw(program: &str, arguments: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(arguments)
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "command {:?} failed ({}): {}",
            std::iter::once(program)
                .chain(arguments.iter().copied())
                .collect::<Vec<_>>(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    decode(output.stdout)
}

/// The scripts' `capture`/`run`: checked, stripped standard output.
fn capture(program: &str, arguments: &[&str]) -> Result<String, String> {
    run_raw(program, arguments).map(|output| python_strip(&output).to_owned())
}

/// Stream combined output to the log while the command runs, retaining the
/// scripts' final UTF-8/universal-newline representation.
fn logged(command: &[String], path: &Path) -> Result<(), String> {
    logged_with_order(command, path, false)
}

/// Monkey's historical log places stdout before stderr. Keep a live stderr
/// sibling during execution, then concatenate the two in that same order.
/// An interrupted command leaves its available output on disk.
fn logged_with_order(command: &[String], path: &Path, separate_stderr: bool) -> Result<(), String> {
    let stdout = fs::File::create(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let stderr_path = path.with_extension("stderr.log");
    let stderr = if separate_stderr {
        fs::File::create(&stderr_path)
            .map_err(|error| format!("{}: {error}", stderr_path.display()))?
    } else {
        stdout.try_clone().map_err(|error| error.to_string())?
    };
    eprintln!(
        "prepare: running {}; live log: {}",
        command[0],
        path.display()
    );
    if separate_stderr {
        eprintln!("prepare: live stderr: {}", stderr_path.display());
    }
    let started = Instant::now();
    let status = Command::new(&command[0])
        .args(&command[1..])
        .stdout(stdout)
        .stderr(stderr)
        .status()
        .map_err(|error| format!("{}: {error}; see {}", command[0], path.display()))?;
    let mut contents = read_text(path)?;
    if separate_stderr {
        contents.push_str(&read_text(&stderr_path)?);
    }
    write_text(path, &contents)?;
    if separate_stderr {
        fs::remove_file(&stderr_path)
            .map_err(|error| format!("{}: {error}", stderr_path.display()))?;
    }
    eprintln!(
        "prepare: {} finished ({status}) in {:.1}s; log: {}",
        command[0],
        started.elapsed().as_secs_f64(),
        path.display()
    );
    if !status.success() {
        let code = status
            .code()
            .map_or_else(|| status.to_string(), |code| code.to_string());
        return Err(format!("command failed ({code}); see {}", path.display()));
    }
    Ok(())
}

/// Strip Windows' `\\?\` verbatim path prefix returned by `fs::canonicalize` so
/// external tools (`git clone`, `cmake`) accept the resolved path.
pub(crate) fn strip_windows_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(s) = path.to_str() {
            if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
                return PathBuf::from(format!(r"\\{unc}"));
            }
            if let Some(rest) = s.strip_prefix(r"\\?\") {
                return PathBuf::from(rest);
            }
        }
    }
    path
}

/// `Path.resolve(strict=True)`.
fn strict_resolve(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize()
        .map(strip_windows_verbatim)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// `Path.resolve()` (non-strict): symlinks resolved for the components that
/// exist, the rest applied lexically, relative paths against the working
/// directory.
fn resolve(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()
            .map_err(|error| error.to_string())?
            .join(path)
    };
    let mut resolved = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => resolved.push(component),
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            Component::Normal(name) => {
                let candidate = resolved.join(name);
                resolved = candidate
                    .canonicalize()
                    .map(strip_windows_verbatim)
                    .unwrap_or(candidate);
            }
        }
    }
    Ok(resolved)
}

fn same_file(left: &str, right: &str) -> bool {
    match (resolve(Path::new(left)), resolve(Path::new(right))) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

/// `PurePath(text).as_posix()` for the suffix test: repeated separators and
/// `.` components collapse.
fn pure_posix(text: &str) -> String {
    let path = Path::new(text);
    let mut out = String::new();
    for component in path.components() {
        match component {
            Component::RootDir => out.push('/'),
            other => {
                if !out.is_empty() && !out.ends_with('/') {
                    out.push('/');
                }
                out.push_str(&other.as_os_str().to_string_lossy());
            }
        }
    }
    out
}

/// `shutil.which(name)`: a name with a separator is checked as given;
/// otherwise the first executable, non-directory `PATH` entry, spelled as
/// `os.path.join(directory, name)`.
fn which(name: &str) -> Option<String> {
    let usable = |path: &Path| path.exists() && executable(path) && !path.is_dir();
    if name.chars().any(std::path::is_separator) {
        return usable(Path::new(name)).then(|| name.to_owned());
    }
    let search: OsString = std::env::var_os("PATH").unwrap_or_else(|| "/bin:/usr/bin".into());
    if search.is_empty() {
        return None;
    }
    let mut seen = BTreeSet::new();
    for directory in std::env::split_paths(&search) {
        if !seen.insert(directory.clone()) {
            continue;
        }
        let candidate = directory.join(name);
        if usable(&candidate) {
            return candidate.to_str().map(str::to_owned);
        }
    }
    None
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(path: &Path) -> bool {
    path.is_file()
}

/// `dict(line.split('=', 1) for line in text.splitlines() if ...)`: a key
/// keeps its first position and takes its last value.
fn cmake_cache(text: &str) -> Vec<(String, String)> {
    let mut values: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match values.iter_mut().find(|(name, _)| name == key) {
            Some((_, slot)) => value.clone_into(slot),
            None => values.push((key.to_owned(), value.to_owned())),
        }
    }
    values
}

fn lookup_exact<'a>(values: &'a [(String, String)], key: &str) -> Option<&'a str> {
    values
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// The first cache entry whose name before `:` is `key`.
fn lookup_typed<'a>(values: &'a [(String, String)], key: &str) -> Option<&'a str> {
    values
        .iter()
        .find(|(name, _)| name.split(':').next() == Some(key))
        .map(|(_, value)| value.as_str())
}

fn file_hashes<'a>(
    root: &Path,
    names: impl IntoIterator<Item = &'a str>,
) -> Result<BTreeMap<String, String>, String> {
    names
        .into_iter()
        .map(|name| Ok((name.to_owned(), digest(&root.join(name))?)))
        .collect()
}

fn hashes_json(hashes: &BTreeMap<String, String>) -> JsonText {
    JsonText::Object(
        hashes
            .iter()
            .map(|(name, digest)| (name.clone(), JsonText::string(digest)))
            .collect(),
    )
}

fn directory_is_empty(path: &Path) -> Result<bool, String> {
    Ok(fs::read_dir(path)
        .map_err(|error| format!("{}: {error}", path.display()))?
        .next()
        .is_none())
}

/// `shutil.copy2`: contents, permission bits and access/modification times.
fn copy_with_times(from: &Path, to: &Path) -> Result<(), String> {
    fs::copy(from, to)
        .map_err(|error| format!("{} -> {}: {error}", from.display(), to.display()))?;
    let metadata = fs::metadata(from).map_err(|error| format!("{}: {error}", from.display()))?;
    let times = fs::FileTimes::new()
        .set_accessed(metadata.accessed().map_err(|error| error.to_string())?)
        .set_modified(metadata.modified().map_err(|error| error.to_string())?);
    fs::File::options()
        .write(true)
        .open(to)
        .and_then(|file| file.set_times(times))
        .map_err(|error| format!("{}: {error}", to.display()))
}

/// `{p.relative_to(root) for p in root.rglob('*') if p.is_file()}`; directory
/// symlinks are not descended.
fn regular_files(root: &Path) -> Result<BTreeSet<String>, String> {
    let mut found = BTreeSet::new();
    let mut pending = vec![root.to_owned()];
    while let Some(directory) = pending.pop() {
        let entries = fs::read_dir(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            let path = entry.path();
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            if kind.is_dir() {
                pending.push(path.clone());
            }
            if path.is_file() {
                let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
                found.insert(text(relative)?.to_owned());
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    /// Card CURRENT-RUN-DEFECTS: the generated-input targets a build defines,
    /// read from either generator's `help` listing, in the fixed order;
    /// a target the configuration does not define is never asked for.
    #[test]
    fn generated_input_targets_are_the_listed_ones() {
        let make = "The following are some of the valid targets for this Makefile:\n\
                    ... all (the default if no target is provided)\n\
                    ... clean\n\
                    ... backtrace\n\
                    ... flb-ra-parser\n\
                    ... libluajit\n\
                    ... lj_gen_headers\n\
                    ... lj_gen_folddef\n\
                    ... buildvm_arch_h\n\
                    ... lj_vm.o\n";
        assert_eq!(
            generated_input_targets(make),
            [
                "buildvm_arch_h",
                "lj_gen_headers",
                "lj_gen_folddef",
                "libluajit",
                "flb-ra-parser",
                "backtrace"
            ]
        );
        let ninja = "all: phony\nflb-sp-parser: phony\nprocessor-sql-parser: phony\n\
                     libluajit.a: phony\n";
        assert_eq!(
            generated_input_targets(ninja),
            ["flb-sp-parser", "processor-sql-parser"]
        );
        assert!(generated_input_targets("... cmetrics-static\n... libluajit-extra\n").is_empty());
        let ninja_custom = "\
            C:/build/src/record_accessor/ra_parser.h: CUSTOM_COMMAND\n\
            C:/build/lib/nghttp2/doc/apiref.rst: CUSTOM_COMMAND\n\
            C:/build/lib/luajit-cmake/luajit.h: CUSTOM_COMMAND\n\
            flb-ra-parser: phony\n";
        assert_eq!(
            generated_header_custom_targets(ninja_custom),
            [
                "C:/build/src/record_accessor/ra_parser.h",
                "C:/build/lib/luajit-cmake/luajit.h",
            ]
        );
    }

    #[test]
    fn steps_and_flags_parse_and_misuse_refuses() {
        let (step, options) = parse(&args(&[
            "--fluent-bit",
            "../fluent-bit",
            "--clang",
            "/usr/lib/llvm-21/bin/clang",
            "--run",
            "--jobs",
            "4",
            "--",
            "--contracts-only",
        ]))
        .unwrap();
        assert_eq!(step, Step::All);
        assert!(options.run);
        assert_eq!(options.jobs.as_deref(), Some("4"));
        assert_eq!(options.forwarded, args(&["--contracts-only"]));
        assert_eq!(
            parse(&args(&["monkey", "--fluent-bit", "x"])).unwrap().0,
            Step::Monkey
        );
        assert_eq!(parse(&args(&["clang-build"])).unwrap().0, Step::ClangBuild);
        // Card FLUENT-BIT-LINK-PREPARE: `--link` is explicit, off by default.
        assert!(!parse(&args(&[])).unwrap().1.link);
        let (step, options) =
            parse(&args(&["clang-build", "--link", "--build-jobs", "6"])).unwrap();
        assert_eq!(step, Step::ClangBuild);
        assert!(options.link);
        assert_eq!(options.build_jobs, Some(6));
        assert!(parse(&args(&["--link", "--run"])).unwrap().1.link);
        assert_eq!(
            parse(&args(&["--run", "--fluent-bit-core"]))
                .unwrap()
                .1
                .preset,
            Some(CheckerPreset::Core)
        );
        assert_eq!(
            parse(&args(&["--run", "--fb-core"])).unwrap().1.preset,
            Some(CheckerPreset::Core)
        );
        for misuse in [
            &["monkey", "--fluent-bit", "x", "--link"][..],
            &["monkey", "--fluent-bit", "x", "--build-jobs", "2"],
            &["--build-jobs", "0"],
            &["--build-jobs", "two"],
            &["--link", "--build-jobs", "0"],
            &["--link", "--link"],
            &["--link", "--build-jobs", "2", "--build-jobs", "3"],
            &["--jobs", "2"],
            &["--run", "--jobs", "0"],
            &["--", "--contracts-only"],
            &["clang-build", "--run"],
            &["clang-build", "--fluent-bit-core"],
            &["monkey", "--fluent-bit", "x", "--fb-core"],
            &["--fluent-bit-core"],
            &["--fb-core"],
            &["--run", "--fb-core", "--fluent-bit-core"],
            &["--run", "--fb-core", "--fb-core"],
            &["monkey"],
            &["monkey", "--fluent-bit", "x", "--revision", "HEAD"],
            &["--clang", "a", "--clang", "b"],
            &["--output"],
            &["--frobnicate", "x"],
            &["--run", "--run"],
        ] {
            assert!(parse(&args(misuse)).is_err(), "{misuse:?}");
        }
    }

    #[test]
    fn checker_presets_use_the_route_that_joins_verdicts_and_respect_explicit_modes() {
        let repo = Path::new("/repo");
        let out = Path::new("/out");
        let argv = |options: &Options| {
            let monkey = (options.preset != Some(CheckerPreset::WindowsPlugin)).then_some(out);
            chained_current_arguments(repo, out, out, monkey, out, out, options).unwrap()
        };
        for (flag, selection) in [
            ("--fb-core", FLUENT_BIT_CORE_SELECTION),
            ("--fluent-bit-core", FLUENT_BIT_CORE_SELECTION),
            ("--fb-windows-core", FLUENT_BIT_WINDOWS_CORE_SELECTION),
            (
                "--fluent-bit-windows-core",
                FLUENT_BIT_WINDOWS_CORE_SELECTION,
            ),
            ("--fb-plugin", FLUENT_BIT_PLUGIN_SELECTION),
            ("--fluent-bit-plugin", FLUENT_BIT_PLUGIN_SELECTION),
            ("--fb-input-plugin", FLUENT_BIT_INPUT_PLUGIN_SELECTION),
            ("--fb-output-plugin", FLUENT_BIT_OUTPUT_PLUGIN_SELECTION),
            ("--fb-filter-plugin", FLUENT_BIT_FILTER_PLUGIN_SELECTION),
            ("--fb-other-plugin", FLUENT_BIT_OTHER_PLUGIN_SELECTION),
            ("--fb-windows-plugin", FLUENT_BIT_WINDOWS_PLUGIN_SELECTION),
            (
                "--fluent-bit-windows-plugin",
                FLUENT_BIT_WINDOWS_PLUGIN_SELECTION,
            ),
        ] {
            let options = parse(&args(&[
                "--run",
                "--jobs",
                "8",
                flag,
                "--verbose",
                "--clear-cache",
            ]))
            .unwrap()
            .1;
            assert!(options.use_default_fragments());
            let current = argv(&options);
            let value =
                |key: &str| &current[current.iter().position(|arg| arg == key).unwrap() + 1];
            assert_eq!(Path::new(value("--selection")), repo.join(selection));
            if options.preset == Some(CheckerPreset::WindowsPlugin) {
                assert!(current.iter().any(|arg| arg == "--contracts-only"));
                assert_eq!(
                    Path::new(value("--load-path")),
                    repo.join("providers/contract-load-path.json")
                );
            } else {
                assert_eq!(
                    Path::new(value("--library-providers")),
                    repo.join(FLUENT_BIT_CORE_LIBRARY_PROVIDERS)
                );
            }
            assert_eq!(value("--jobs"), "8");
            assert!(current.iter().any(|arg| arg == "--verbose"));
            assert_eq!(
                Path::new(value("--function-linker")),
                out.join("function-fragments")
            );

            let plain = parse(&args(&["--run", flag, "--no-function-linker"]))
                .unwrap()
                .1;
            assert!(!plain.use_default_fragments());
            assert!(!argv(&plain).iter().any(|arg| arg == "--function-linker"));

            // Forwarded explicit modes override the default fragments dir
            // without duplicating `--function-linker`.
            for mode in ["--checkpoint-dir", "--function-linker"] {
                let opts = parse(&args(&["--run", flag, "--", mode, "custom"]))
                    .unwrap()
                    .1;
                assert!(!opts.use_default_fragments());
                let current = argv(&opts);
                assert!(current.ends_with(&[mode.to_owned(), "custom".to_owned()]));
                assert_eq!(
                    current
                        .iter()
                        .filter(|arg| *arg == "--function-linker")
                        .count(),
                    usize::from(mode == "--function-linker")
                );
            }
        }
        for mode in ["--checkpoint-dir", "--function-linker"] {
            let opts = parse(&args(&["--run", "--clear-cache", "--", mode, "custom"]))
                .unwrap()
                .1;
            assert!(!opts.use_default_fragments());
        }
    }

    #[test]
    fn fluent_bit_core_gate_wires_selection_and_user_crate_providers() {
        let repo = Path::new("/repo");
        let source = Path::new("/out/source");
        let db = Path::new("/out/build/compile_commands.json");
        let monkey = Path::new("/out/monkey/compile_commands.json");
        let out = Path::new("/out");
        let reports = Path::new("/out/reports");

        let default_opts = parse(&args(&["--run"])).unwrap().1;
        let default_argv =
            chained_current_arguments(repo, source, db, Some(monkey), out, reports, &default_opts)
                .unwrap();
        assert!(!default_argv.iter().any(|arg| arg == "--selection"));
        assert!(!default_argv.iter().any(|arg| arg == "--library-providers"));
        assert!(default_argv.iter().any(|arg| arg == "--function-linker"));

        let opts = parse(&args(&["--run", "--no-function-linker"])).unwrap().1;
        let current =
            chained_current_arguments(repo, source, db, Some(monkey), out, reports, &opts).unwrap();
        assert!(!current.iter().any(|arg| arg == "--function-linker"));

        // Verify the tracked selection and library-providers documents exist and parse.
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let selection =
            crate::unit_selection::UnitSelection::load(&root.join(FLUENT_BIT_CORE_SELECTION))
                .expect("core-throttle-selection.json must parse");
        assert_eq!(selection.name, "fluent-bit-core-throttle");
        for required_file in [
            "src/flb_output_throttle.c",
            "src/tls/openssl.c",
            "src/flb_regex.c",
            "src/flb_router.c",
            "src/flb_sqldb.c",
            "src/flb_blob_db.c",
            "src/flb_json.c",
            "src/flb_pack.c",
            "src/flb_lua.c",
            "src/flb_luajit.c",
            "src/wasm/flb_wasm.c",
        ] {
            assert!(
                selection.groups[0].files.iter().any(|f| f == required_file),
                "core-throttle-selection.json must include `{required_file}`"
            );
        }
        let providers = crate::providers::LibraryProvidersFile::load(
            &root.join(FLUENT_BIT_CORE_LIBRARY_PROVIDERS),
        )
        .expect("core-library-providers.json must parse");
        let fb = &providers.libraries["fluent_bit"];
        for required in [
            "quirin-provider-openssl",
            "quirin-provider-libcurl",
            "quirin-provider-onigmo",
            "quirin-provider-sqlite",
            "quirin-provider-yyjson",
            "quirin-provider-luajit",
            "quirin-provider-wamr",
            "quirin-provider-cprofiles",
            "quirin-provider-cmetrics",
            "quirin-provider-ctraces",
            "quirin-provider-flb-simd",
            "quirin-provider-fluent-bit",
        ] {
            assert!(
                fb.providers.iter().any(|p| p == required),
                "core-library-providers.json must wire `{required}` into `fluent_bit`"
            );
        }
        assert!(
            providers.libraries.contains_key("monkey"),
            "core-library-providers.json must declare linked `monkey` because prepare --run passes --monkey-linked"
        );

        let (python, checker_args) =
            user_crate_checkers_command(repo, Path::new("/bin/quirin-audit")).unwrap();
        assert_eq!(python, if cfg!(windows) { "python" } else { "python3" });
        assert_eq!(
            checker_args,
            vec![
                repo.join("providers/package.py")
                    .to_string_lossy()
                    .into_owned(),
                "checkers".to_owned(),
                "--audit-bin".to_owned(),
                "/bin/quirin-audit".to_owned(),
            ]
        );
    }

    #[test]
    fn fluent_bit_plugin_gate_wires_selection_and_user_crate_providers() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        for (flag, expected_preset) in [
            ("--fluent-bit-plugin", CheckerPreset::Plugin),
            ("--fb-plugin", CheckerPreset::Plugin),
            ("--fb-input-plugin", CheckerPreset::InputPlugin),
            ("--fb-output-plugin", CheckerPreset::OutputPlugin),
            ("--fb-filter-plugin", CheckerPreset::FilterPlugin),
            ("--fb-other-plugin", CheckerPreset::OtherPlugin),
            ("--fb-windows-plugin", CheckerPreset::WindowsPlugin),
            ("--fluent-bit-windows-plugin", CheckerPreset::WindowsPlugin),
        ] {
            let (step, options) = parse(&args(&["--run", flag])).unwrap();
            assert_eq!(step, Step::All);
            assert_eq!(options.preset, Some(expected_preset));
        }
        assert!(parse(&args(&["--fb-plugin"])).is_err());
        assert!(parse(&args(&["--fb-input-plugin"])).is_err());
        assert!(parse(&args(&["--fb-output-plugin"])).is_err());
        assert!(parse(&args(&["--fb-filter-plugin"])).is_err());
        assert!(parse(&args(&["--fb-other-plugin"])).is_err());
        assert!(parse(&args(&["--fb-windows-plugin"])).is_err());
        let win_selection = crate::unit_selection::UnitSelection::load(
            &root.join(FLUENT_BIT_WINDOWS_PLUGIN_SELECTION),
        )
        .expect("plugin-windows-selection.json must parse");
        assert_eq!(win_selection.groups[0].files.len(), 30);
        assert!(parse(&args(&["--run", "--fb-core", "--fb-plugin"])).is_err());
        assert!(parse(&args(&["--run", "--fb-plugin", "--fb-core"])).is_err());
        assert!(parse(&args(&["--run", "--fb-plugin", "--fluent-bit-plugin"])).is_err());
        assert!(parse(&args(&["--run", "--fb-input-plugin", "--fb-output-plugin"])).is_err());

        // Verify the 4 split selections form a strict disjoint partition whose
        // union equals the composed plugin-selection.json (`--fb-plugin`).
        let split_selections = [
            FLUENT_BIT_INPUT_PLUGIN_SELECTION,
            FLUENT_BIT_OUTPUT_PLUGIN_SELECTION,
            FLUENT_BIT_FILTER_PLUGIN_SELECTION,
            FLUENT_BIT_OTHER_PLUGIN_SELECTION,
        ];
        let mut union = std::collections::BTreeSet::new();
        for path in split_selections {
            let split = crate::unit_selection::UnitSelection::load(&root.join(path))
                .unwrap_or_else(|e| panic!("{path} must parse: {e}"));
            let files: std::collections::BTreeSet<_> = split
                .groups
                .iter()
                .flat_map(|g| g.files.iter().cloned())
                .collect();
            assert!(!files.is_empty(), "{path} must not be empty");
            for file in files {
                assert!(
                    union.insert(file.clone()),
                    "duplicate file {file} across split plugin selections"
                );
            }
        }
        let selection =
            crate::unit_selection::UnitSelection::load(&root.join(FLUENT_BIT_PLUGIN_SELECTION))
                .expect("plugin-selection.json must parse");
        let composed: std::collections::BTreeSet<_> = selection
            .groups
            .iter()
            .flat_map(|g| g.files.iter().cloned())
            .collect();
        assert_eq!(
            composed, union,
            "plugin-selection.json must be the exact disjoint union of the 4 split selections"
        );
        assert_eq!(selection.name, "fluent-bit-plugin");
        for required_file in [
            "src/flb_filter.c",
            "src/flb_custom.c",
            "src/flb_plugin.c",
            "src/flb_plugin_proxy.c",
            "src/flb_processor.c",
            "src/flb_http_client.c",
            "src/flb_upstream.c",
            "plugins/in_elasticsearch/in_elasticsearch.c",
            "plugins/in_http/http.c",
            "plugins/in_opentelemetry/opentelemetry.c",
            "plugins/in_tail/tail.c",
            "plugins/filter_grep/grep.c",
            "plugins/filter_lua/lua.c",
            "plugins/filter_wasm/filter_wasm.c",
            "plugins/processor_content_modifier/cm.c",
            "plugins/processor_cumulative_to_delta/cumulative_to_delta.c",
            "plugins/processor_fts/fts.c",
            "plugins/processor_journald_otel/journald_otel.c",
            "plugins/processor_labels/labels.c",
            "plugins/processor_metrics_selector/selector.c",
            "plugins/processor_opentelemetry_envelope/otel_envelope.c",
            "plugins/processor_sampling/sampling.c",
            "plugins/processor_sql/sql.c",
            "plugins/processor_tda/tda.c",
            "plugins/out_es/es.c",
            "plugins/out_http/http.c",
            "plugins/out_loki/loki.c",
            "plugins/out_opentelemetry/opentelemetry.c",
            "plugins/out_s3/s3.c",
        ] {
            assert!(
                selection.groups[0].files.iter().any(|f| f == required_file),
                "plugin-selection.json must include `{required_file}`"
            );
        }
    }

    #[cfg(unix)]
    /// Card AUDIT-WALL-TIME-MEASURE: `--build-jobs N` sets every build's
    /// `-jN` with or without `--link` (Monkey builds nothing and refuses it);
    /// without it the host's available parallelism is used, never a fixed 2.
    #[test]
    fn build_jobs_reach_every_build_and_default_to_the_host() {
        for arguments in [
            &["--build-jobs", "8"][..],
            &["clang-build", "--build-jobs", "8"],
            &["--build-jobs", "8", "--link", "--run"],
        ] {
            let options = parse(&args(arguments)).unwrap().1;
            assert_eq!(options.build_jobs, Some(8), "{arguments:?}");
            assert_eq!(build_jobs(&options), 8, "{arguments:?}");
        }
        let host = std::thread::available_parallelism().map_or(2, std::num::NonZeroUsize::get);
        assert_eq!(build_jobs(&parse(&args(&[])).unwrap().1), host);
        assert_eq!(build_jobs(&parse(&args(&["--link"])).unwrap().1), host);
        assert_eq!(
            cmake_build_command("cmake", "/b", &["cmetrics-static"], 8),
            args(&[
                "cmake",
                "--build",
                "/b",
                "--target",
                "cmetrics-static",
                "-j8"
            ])
        );
        assert_eq!(
            cmake_build_command("cmake", "/b", &["libluajit", "backtrace"], 32),
            args(&[
                "cmake",
                "--build",
                "/b",
                "--target",
                "libluajit",
                "backtrace",
                "-j32"
            ])
        );
    }

    #[test]
    fn preparation_logs_are_readable_before_exit_and_keep_final_order_on_failure() {
        use std::time::{Duration, SystemTime, UNIX_EPOCH};
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "qcore-prepare-live-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        let path = root.join("configure.log");
        let worker_path = path.clone();
        let release = root.join("release");
        let command = if cfg!(windows) {
            let batch = root.join("live log.cmd");
            let script = r#"@echo off
>&2 echo err
echo out
for /l %%i in (1,1,20) do (
    if exist "%~dp0release" exit 7
    ping -n 2 127.0.0.1 >nul
)
exit 1
"#;
            fs::write(&batch, script.replace('\n', "\r\n")).unwrap();
            vec![
                "cmd.exe".into(),
                "/d".into(),
                "/v:off".into(),
                "/c".into(),
                batch.display().to_string(),
            ]
        } else {
            let script = r#"printf 'err\r\n' >&2
printf 'out\r\n'
n=0
while [ "$n" -lt 1000 ]; do
    [ -e "$1" ] && exit 7
    sleep 0.02
    n=$((n+1))
done
exit 1"#;
            vec![
                "/bin/sh".into(),
                "-c".into(),
                script.into(),
                "fixture".into(),
                release.display().to_string(),
            ]
        };
        let worker = std::thread::spawn(move || logged_with_order(&command, &worker_path, true));
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut observed = false;
        while Instant::now() < deadline && !worker.is_finished() {
            if fs::read(&path).ok().as_deref() == Some(b"out\r\n")
                && fs::read(path.with_extension("stderr.log")).ok().as_deref() == Some(b"err\r\n")
            {
                observed = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Always release before asserting: a failed observation cannot strand a child.
        fs::write(release, b"").unwrap();
        let error = worker.join().unwrap().unwrap_err();
        assert!(error.contains("command failed (7)"), "{error}");
        assert!(
            observed,
            "logs were not readable while the command was blocked"
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "out\nerr\n");
        assert!(!path.with_extension("stderr.log").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cmake_cache_keeps_the_first_position_and_the_last_value() {
        let values = cmake_cache(
            "# comment\n// doc=ignored\nCMAKE_C_COMPILER:FILEPATH=/a\nX:INTERNAL=1\n\
             CMAKE_C_COMPILER:FILEPATH=/b\nCMAKE_C_COMPILER:STRING=/c\nno equals\n",
        );
        assert_eq!(lookup_typed(&values, "CMAKE_C_COMPILER"), Some("/b"));
        assert_eq!(lookup_exact(&values, "X:INTERNAL"), Some("1"));
        assert_eq!(lookup_exact(&values, "doc"), None);
        assert_eq!(values.len(), 3);
    }

    #[test]
    fn helpers_follow_python_semantics() {
        assert_eq!(python_strip("\u{1c} x \n"), "x");
        assert_eq!(decode(b"a\r\nb\rc".to_vec()).unwrap(), "a\nb\nc");
        assert!(decode(vec![0xff]).is_err());
        assert_eq!(
            pure_posix("/a//b/./mk_core/mk_event.c"),
            "/a/b/mk_core/mk_event.c"
        );
        let missing = std::env::temp_dir().join("no-such-qcore-dir");
        assert_eq!(
            resolve(&missing.join("x/../y")).unwrap(),
            resolve(&missing).unwrap().join("y")
        );
        assert_eq!(which("/no-such-qcore-dir/clang"), None);
        assert_eq!(which("no-such-qcore-program-name"), None);
    }

    #[test]
    fn prepare_pipeline_flag_builds_round_trippable_manifest() {
        let args: Vec<String> = [
            "--pipeline",
            "--parallel-provider",
            "quirin-parallel-provider-fluent-bit",
            "--bounds-provider",
            "providers/quirin-bounds-provider-fluent-bit",
            "--fail-on-severity",
            "high",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let (step, options) = parse(&args).unwrap();
        assert_eq!(step, Step::All);
        assert!(options.pipeline);
        assert_eq!(
            options.parallel_providers,
            vec!["quirin-parallel-provider-fluent-bit"]
        );
        assert_eq!(
            options.bounds_providers,
            vec!["providers/quirin-bounds-provider-fluent-bit"]
        );
        assert_eq!(
            options.fail_on_severity,
            Some(qcore_c_gateway::parallel_race::UnsafeSeverity::High)
        );

        let current_argv: Vec<String> = [
            "current",
            "--checkout",
            "/tmp/fb",
            "--compile-database",
            "/tmp/fb/compile_commands.json",
            "--parallel-races",
            "--array-bounds",
            "--fail-on-severity",
            "high",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let manifest = build_prepared_pipeline_manifest(
            Path::new("/tmp/fb/compile_commands.json"),
            Path::new("/tmp/fb/reports"),
            &current_argv,
            &options,
        );
        let toml_text = crate::pipeline::format_manifest_toml(&manifest).unwrap();
        let dir = std::env::temp_dir().join(format!(
            "qcore_prepare_pipeline_test_{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("audit-pipeline.toml");
        fs::write(&path, &toml_text).unwrap();
        let loaded = crate::pipeline::load_manifest(&path).unwrap();
        let contracts = loaded.stages.contracts.unwrap();
        assert!(contracts.enabled);
        assert!(!contracts.args.iter().any(|a| a == "current"));
        assert!(!contracts.args.iter().any(|a| a == "--parallel-races"));
        assert!(!contracts.args.iter().any(|a| a == "--array-bounds"));
        let parallel = loaded.stages.parallel_races.unwrap();
        assert!(parallel.enabled);
        assert_eq!(parallel.fail_on_severity.as_deref(), Some("high"));
        let bounds = loaded.stages.array_bounds.unwrap();
        assert!(bounds.enabled);
        assert!(bounds.show_unknown);
        let overflow = loaded.stages.value_overflow.unwrap();
        assert!(overflow.enabled);
        assert!(overflow.show_unknown);
        let ev_conc = loaded.stages.event_concurrency.unwrap();
        assert!(ev_conc.enabled);
        assert!(ev_conc.show_unknown);
        let _ = fs::remove_dir_all(&dir);

        // Standalone `--event-concurrency` without `--pipeline` fails closed.
        let err = parse(&["--event-concurrency".to_owned()]).unwrap_err();
        assert!(err.contains("--pipeline"));
        let (_, opts_ev) =
            parse(&["--pipeline".to_owned(), "--event-concurrency".to_owned()]).unwrap();
        assert!(opts_ev.pipeline && opts_ev.event_concurrency);
    }
}
