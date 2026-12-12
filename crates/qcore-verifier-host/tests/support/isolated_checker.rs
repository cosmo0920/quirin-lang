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

//! Single-process checker used by the host's native isolation test.
use std::io::{Error, ErrorKind, Read, Write};

unsafe extern "C" {
    fn fcntl(fd: i32, op: i32, ...) -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
    fn getppid() -> i32;
    fn setsid() -> i32;
    fn socket(domain: i32, kind: i32, protocol: i32) -> i32;
    fn shmget(key: i32, size: usize, flags: i32) -> i32;
    fn fork() -> i32;
}

fn denied(result: i32) {
    let error = Error::last_os_error();
    assert_eq!(result, -1);
    assert_eq!(error.raw_os_error(), Some(1), "{error}"); // EPERM
}

fn main() {
    let mut frame = Vec::new();
    std::io::stdin().read_to_end(&mut frame).unwrap();
    assert!(!frame.is_empty());
    let response = std::fs::read("response.bin").unwrap();
    // The SDK hashes the running image, without resolving arbitrary links.
    assert!(
        std::fs::read("/proc/self/exe")
            .unwrap()
            .starts_with(b"\x7fELF")
    );
    assert!(std::fs::read_link("/proc/self/exe").is_err());
    assert_eq!(
        std::fs::read("../outside/secret.txt").unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    for path in ["ran.marker", "../outside/write"] {
        assert_eq!(
            std::fs::write(path, b"denied").unwrap_err().kind(),
            ErrorKind::PermissionDenied
        );
    }
    std::fs::write("/dev/null", b"discard").unwrap();
    // SAFETY: only an fd validity query and calls without user pointers.
    // Signal zero issues a permissions query and sends no signal.
    unsafe {
        assert_eq!(fcntl(INHERITED_TEST_FD, 1), -1); // F_GETFD
        assert_eq!(Error::last_os_error().raw_os_error(), Some(9)); // EBADF
        denied(socket(2, 1, 0)); // AF_INET
        denied(socket(1, 1, 0)); // AF_UNIX
        denied(kill(getppid(), 0));
        denied(shmget(-1, 0, 0));
        denied(setsid());
        denied(fork());
    }
    std::io::stdout().write_all(&response).unwrap();
}
