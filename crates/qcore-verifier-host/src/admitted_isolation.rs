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

//! The fixed checker profile for an operator-admitted external release.
//!
//! Configuration cannot add a path, relax a ceiling or opt out of one of
//! the mechanisms. Execution requires a verified package in a dedicated,
//! immutable directory. The host controls the runtime and kernel.

use crate::{EnforcedLimits, ProcessProvider, ProviderFailure};

fn refuse(reason: impl std::fmt::Display) -> ProviderFailure {
    ProviderFailure::Protocol(format!("linux-admitted-v1 refused: {reason}"))
}

impl ProcessProvider {
    #[cfg(not(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_pointer_width = "64"
    )))]
    pub(super) fn admitted_limits(&self) -> Result<EnforcedLimits, ProviderFailure> {
        Err(refuse("requires native Linux x86-64"))
    }

    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_pointer_width = "64"
    ))]
    pub(super) fn admitted_limits(&self) -> Result<EnforcedLimits, ProviderFailure> {
        use crate::{DEFAULT_MAX_FRAME_BYTES, EnforcedRlimit, LimitSource};

        if self.confinement_policy.is_some() {
            return Err(refuse("custom filesystem grants are forbidden"));
        }
        let executable = self
            .verified_executable()
            .ok_or_else(|| refuse("requires a verified package"))?;
        let mut plan = self.linux_rlimit_v1_limits(self.profile)?;
        // A publisher can tighten these bounds. Refuse a larger declaration
        // instead of silently installing a different value from its manifest.
        if plan.wall_clock_ms > 30_000 || plan.stdout_bytes > DEFAULT_MAX_FRAME_BYTES {
            return Err(refuse("maximum deadline 30000 ms and maximum frame 4 MiB"));
        }
        for limit in &plan.rlimits {
            let ceiling = match limit.kind.as_str() {
                "memory_bytes" => 512 * 1024 * 1024,
                "cpu_seconds" => 31,
                "core_bytes" => 0,
                "max_open_files" => 64,
                _ => continue,
            };
            if limit.hard > ceiling {
                return Err(refuse(format!("{} exceeds {ceiling}", limit.kind)));
            }
        }
        if !self
            .manifest
            .limits
            .additional
            .contains_key("max_open_files")
        {
            plan.rlimits.push(EnforcedRlimit {
                kind: "max_open_files".into(),
                resource: "RLIMIT_NOFILE".into(),
                hard: 64,
                soft: 64,
                source: LimitSource::ProfileDefault,
            });
            plan.rlimits.sort_by(|a, b| a.kind.cmp(&b.kind));
        }
        if let Some(reason) = self.availability.landlock.forced_refusal("Landlock") {
            return Err(refuse(reason));
        }
        plan.confinement = Some(linux::policy(&self.package_root, executable.path())?);
        Ok(plan)
    }
}

#[cfg(all(
    target_os = "linux",
    not(all(target_arch = "x86_64", target_pointer_width = "64"))
))]
pub(super) fn install_filter(_: &mut std::process::Command) -> Result<(), ProviderFailure> {
    Err(refuse("requires native Linux x86-64"))
}

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
pub(super) use linux::install_filter;

#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
mod linux {
    use super::{ProviderFailure, refuse};
    use crate::{AdmittedPath, Confinement, PathAccess, PathState, confinement};
    use std::mem::offset_of;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::process::CommandExt;
    use std::path::Path;

    // ABI 3 mediates O_TRUNC in addition to reads, writes and execution.
    const MIN_ABI: u32 = 3;

    pub(super) fn policy(root: &str, executable: &Path) -> Result<Confinement, ProviderFailure> {
        let abi = confinement::linux::landlock_abi().map_err(refuse)?;
        if abi < MIN_ABI {
            return Err(refuse(format!("Landlock ABI {abi} below {MIN_ABI}")));
        }
        // Grant individual regular files. A whole-directory rule would also
        // admit FIFOs, device nodes and files added after planning. Never
        // follow package-supplied links or use filesystem_inputs as grants.
        let mut paths = Vec::new();
        let mut dirs = vec![Path::new(root).to_owned()];
        let mut entries = 0;
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).map_err(refuse)? {
                entries += 1;
                if entries > 1024 {
                    return Err(refuse("checker package exceeds 1024 entries"));
                }
                let entry = entry.map_err(refuse)?;
                let metadata = entry.metadata().map_err(refuse)?;
                let path = entry.path();
                if metadata.is_dir() {
                    dirs.push(path);
                } else if metadata.is_file() && metadata.nlink() == 1 {
                    paths.push(AdmittedPath {
                        path: path
                            .to_str()
                            .ok_or_else(|| refuse("non-UTF8 package path"))?
                            .to_owned(),
                        access: if path == executable {
                            PathAccess::ReadExecute
                        } else {
                            PathAccess::ReadOnly
                        },
                        state: PathState::Admitted,
                    });
                } else {
                    return Err(refuse("checker package contains a link or special file"));
                }
            }
        }
        if !paths.iter().any(|p| p.access == PathAccess::ReadExecute) {
            return Err(refuse("verified executable missing from checker package"));
        }
        paths.sort_by(|a, b| a.path.cmp(&b.path));
        // The loader needs execute permission. Shared libraries are read
        // through the standard architecture-specific system library paths.
        for (path, access) in [
            ("/lib64/ld-linux-x86-64.so.2", PathAccess::ReadExecute),
            ("/lib/ld-musl-x86_64.so.1", PathAccess::ReadExecute),
            ("/lib/x86_64-linux-gnu", PathAccess::ReadOnly),
            ("/usr/lib/x86_64-linux-gnu", PathAccess::ReadOnly),
            ("/bin/sh", PathAccess::ReadExecute),
            ("/etc/ld.so.cache", PathAccess::ReadOnly),
            ("/dev/null", PathAccess::ReadWrite),
        ] {
            paths.push(AdmittedPath {
                path: path.to_owned(),
                access,
                state: if Path::new(path).try_exists().map_err(refuse)? {
                    PathState::Admitted
                } else {
                    PathState::Absent
                },
            });
        }
        Ok(Confinement {
            filesystem_mechanism: "landlock".into(),
            network_mechanism: "seccomp-bpf-x86_64-v1 (no sockets, no descendants, close_range CLOEXEC)".into(),
            kernel_release: confinement::linux::kernel_release(),
            landlock_abi: abi,
            landlock_min_abi: MIN_ABI,
            handled_access_fs: format!("{:#x}", confinement::handled_access_fs(abi)),
            handled_access_net: format!("{:#x}", confinement::handled_access_net(abi)),
            network_access_declared: false,
            paths,
            unconfined: vec![
                "file metadata and timing, process identity, kernel and hardware side channels".into(),
                "the standard protocol pipes and contents of the immutable package and runtime grants".into(),
            ],
        })
    }

    // Linux classic BPF over seccomp_data. A syscall number must match
    // exactly after the architecture check, including the x32 tag bit.
    fn insn(code: u32, jt: u8, jf: u8, k: u32) -> libc::sock_filter {
        libc::sock_filter {
            code: code as u16,
            jt,
            jf,
            k,
        }
    }

    fn allowlist() -> Vec<libc::sock_filter> {
        use libc::*;
        const AUDIT_ARCH_X86_64: u32 = 0xc000_003e;
        let load = |offset| insn(BPF_LD | BPF_W | BPF_ABS, 0, 0, offset);
        let eq = |value, skip| insn(BPF_JMP | BPF_JEQ | BPF_K, 0, skip, value);
        let ret = |action| insn(BPF_RET | BPF_K, 0, 0, action);
        let allow = ret(SECCOMP_RET_ALLOW);
        let deny = ret(SECCOMP_RET_ERRNO | EPERM as u32);
        let mut program = vec![
            load(offset_of!(seccomp_data, arch) as u32),
            insn(BPF_JMP | BPF_JEQ | BPF_K, 1, 0, AUDIT_ARCH_X86_64),
            ret(SECCOMP_RET_KILL_PROCESS),
            load(offset_of!(seccomp_data, nr) as u32),
        ];
        for syscall in [
            SYS_read,
            SYS_write,
            SYS_readv,
            SYS_writev,
            SYS_pread64,
            SYS_close,
            SYS_dup,
            SYS_dup2,
            SYS_dup3,
            SYS_lseek,
            SYS_fstat,
            SYS_newfstatat,
            SYS_statx,
            SYS_poll,
            SYS_ppoll,
            SYS_brk,
            SYS_mmap,
            SYS_mprotect,
            SYS_munmap,
            SYS_mremap,
            SYS_madvise,
            SYS_arch_prctl,
            SYS_set_tid_address,
            SYS_set_robust_list,
            SYS_rseq,
            SYS_rt_sigaction,
            SYS_rt_sigprocmask,
            SYS_rt_sigreturn,
            SYS_sigaltstack,
            SYS_getpid,
            SYS_gettid,
            SYS_getppid,
            SYS_getuid,
            SYS_geteuid,
            SYS_getgid,
            SYS_getegid,
            SYS_getpgrp,
            SYS_getrandom,
            SYS_clock_gettime,
            SYS_clock_getres,
            SYS_gettimeofday,
            SYS_nanosleep,
            SYS_clock_nanosleep,
            SYS_sched_yield,
            SYS_getrlimit,
            SYS_getcwd,
            SYS_execve,
            SYS_exit,
            SYS_exit_group,
        ] {
            program.extend([eq(syscall as u32, 1), allow]);
        }
        // Keep only ordinary fd operations. No leases, signals, async
        // notifications, shared locks or pipe resizing.
        let args = offset_of!(seccomp_data, args) as u32;
        let fd_ops = [F_DUPFD, F_DUPFD_CLOEXEC, F_GETFD, F_SETFD, F_GETFL];
        program.push(eq(SYS_fcntl as u32, (fd_ops.len() * 2 + 2) as u8));
        program.push(load(args + 8));
        for op in fd_ops {
            program.extend([eq(op as u32, 1), allow]);
        }
        program.push(deny);
        // O_PATH bypasses the Landlock file-open check. Never expose such
        // a handle, even to a process without /proc or *at mutators.
        program.extend([
            eq(SYS_openat as u32, 3),
            load(args + 16),
            insn(BPF_JMP | BPF_JSET | BPF_K, 1, 0, O_PATH as u32),
            allow,
            deny,
        ]);
        program
    }

    pub(crate) fn install_filter(
        command: &mut std::process::Command,
    ) -> Result<(), ProviderFailure> {
        let mut instructions = allowlist();
        let len = u16::try_from(instructions.len()).map_err(refuse)?;
        // SAFETY: the child has its own fd table. Set CLOEXEC rather than
        // closing the spawn error channel. The owned instructions stay alive
        // across fork, and the closure issues only syscalls before exec.
        unsafe {
            command.pre_exec(move || {
                if libc::syscall(
                    libc::SYS_close_range,
                    3_u32,
                    u32::MAX,
                    libc::CLOSE_RANGE_CLOEXEC,
                ) != 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                let filter = libc::sock_fprog {
                    len,
                    filter: instructions.as_mut_ptr(),
                };
                if libc::syscall(
                    libc::SYS_seccomp,
                    libc::SECCOMP_SET_MODE_FILTER,
                    0_u32,
                    &raw const filter,
                ) != 0
                {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Ok(())
    }
}
