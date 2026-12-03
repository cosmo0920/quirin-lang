#!/usr/bin/env python3
"""Collision probes for COPY-BIND-SOCKET-SHAPE-COLLISION.

usage: run.py <quirin-binary> <out-file>
Writes each probe program into OUT's directory (probes/) and records `quirin check`'s exit,
stdout and stderr for it, so base and tip can be diffed.
"""
import pathlib
import subprocess
import sys

PROBES = {
    # A buffer module that also creates a socket: buffer route is above socket.
    "p1-buffer-socket-create": "#import std.buffer;\n#import std.socket;\n\nfn main() -> unit effects { alloc, mut, io } {\n    let b = bytes(1);\n    let s = tcp;\n    drop b;\n    return;\n}\n",
    # Binding a reserved transport word.
    "p2-bind-reserved": "#import std.buffer;\n\nfn main() -> unit effects { alloc, mut } {\n    let tcp = 5;\n    let b = bytes(1);\n    drop b;\n    return;\n}\n",
    "p2b-bind-reserved-copy": "#import std.buffer;\n#import std.socket;\n\nfn main() -> unit effects { alloc, mut } {\n    let tcp = 5;\n    let b = bytes(1);\n    let c = tcp;\n    drop b;\n    return;\n}\n",
    # A record module (buffer route by declaration) that creates a socket.
    "p3-record-socket": "#import std.socket;\n#import std.fmt;\n#import std.io;\n\ntype P { x: i32 }\n\nfn main() -> unit effects { io, alloc } {\n    let s = tcp;\n    close s;\n    return;\n}\n",
    "p3b-record-socket-copy-only": "#import std.socket;\n#import std.fmt;\n#import std.io;\n\ntype P { x: i32 }\n\nfn main() -> unit effects { io, alloc } {\n    let p = P { x: 1 };\n    let s = tcp;\n    let a = p.x;\n    print dec a;\n    return;\n}\n",
    # scalar-calls route (record + >1 function) with a transport word at the copy source.
    "p4-scalar-calls-tcp": "#import std.fmt;\n#import std.io;\n#import std.socket;\ntype P { x: i32, y: i32 }\nfn twice(v: i32) -> i32 {\n    return v * 2;\n}\nfn main() -> unit effects { io } {\n    let q = tcp;\n    let t = twice(3);\n    print dec t;\n    return;\n}\n",
    "p5-buffer-noimport": "#import std.buffer;\n\nfn main() -> unit effects { alloc, mut } {\n    let b = bytes(1);\n    let s = tcp;\n    drop b;\n    return;\n}\n",
    # A copy of a socket on the socket route.
    "p6-socket-copy": "#import std.socket;\n\nfn main() -> unit effects { alloc, io } {\n    let s = tcp;\n    let t = s;\n    close t;\n    return;\n}\n",
    # A task module (scoped tasks) whose copy source is a transport word.
    "p7-udp-buffer": "#import std.buffer;\n#import std.socket;\n\nfn main() -> unit effects { alloc, mut, io } {\n    let b = bytes(1);\n    let s = udp;\n    drop b;\n    return;\n}\n",
    # A pure copy-bind on the buffer route (record), the copy's own home.
    "p8-record-copy": "#import std.fmt;\n#import std.io;\ntype P { x: i32, y: i32 }\nfn main() -> unit effects { io } {\n    let p = P { x: 1, y: 2 };\n    let q = p;\n    let a = q.x;\n    print dec a;\n    return;\n}\n",
    # The socket module with a scalar binding copied.
    "p9-socket-scalar-copy": "#import std.socket;\n\nfn main() -> unit effects { alloc, io } {\n    let n = 5;\n    let m = n;\n    let s = tcp;\n    close s;\n    return;\n}\n",
    # The task route, the scalar-calls route and a parameter binder: the same
    # collision on readers other than the buffer route's.
    "p10-task-bound-copy": "#import std.concurrency;\n#import std.fmt;\n#import std.io;\n#import std.socket;\nconcurrency checked;\ntype P { x: i32, y: i32 }\nfn work(a: i32) -> i32 {\n    return a;\n}\nfn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block, io } {\n    let p = P { x: 1, y: 2 };\n    let tcp = p;\n    let q = tcp;\n    let a = 1;\n    thread scope s {\n        let h = spawn s work(copy a)?;\n        let r = join move h?;\n        print dec r;\n        return 0;\n    }\n}\n",
    "p11-scalar-calls-bound-copy": "#import std.fmt;\n#import std.io;\n#import std.socket;\ntype P { x: i32, y: i32 }\nfn twice(v: i32) -> i32 {\n    return v * 2;\n}\nfn main() -> unit effects { io } {\n    let p = P { x: 1, y: 2 };\n    let tcp = p;\n    let q = tcp;\n    let t = twice(3);\n    print dec t;\n    return;\n}\n",
    "p12-scalar-calls-param": "#import std.fmt;\n#import std.io;\n#import std.socket;\ntype P { x: i32, y: i32 }\nfn twice(tcp: i32) -> i32 {\n    let v = tcp;\n    return v * 2;\n}\nfn main() -> unit effects { io } {\n    let t = twice(3);\n    print dec t;\n    return;\n}\n",
    "p13-task-unbound": "#import std.concurrency;\n#import std.fmt;\n#import std.io;\n#import std.socket;\nconcurrency checked;\nfn work(a: i32) -> i32 {\n    return a;\n}\nfn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block, io } {\n    let q = tcp;\n    let a = 1;\n    thread scope s {\n        let h = spawn s work(copy a)?;\n        let r = join move h?;\n        print dec r;\n        return 0;\n    }\n}\n",
    "p14-record-named-tcp": "#import std.fmt;\n#import std.io;\n#import std.socket;\ntype tcp { x: i32 }\nfn main() -> unit effects { io } {\n    let p = tcp { x: 1 };\n    let q = p;\n    let a = q.x;\n    print dec a;\n    return;\n}\n",
    "p15-socket-print-word": "#import std.socket;\n#import std.fmt;\n#import std.io;\n\nfn main() -> unit effects { alloc, io } {\n    let s = tcp;\n    close s;\n    let udp = 3;\n    print dec udp;\n    return;\n}\n",
}


def main() -> int:
    binary, out = sys.argv[1], pathlib.Path(sys.argv[2]).resolve()
    HERE = out.parent / "probes"
    HERE.mkdir(parents=True, exist_ok=True)
    lines = []
    for name, text in PROBES.items():
        path = HERE / f"{name}.qr"
        path.write_text(text, encoding="utf-8")
        run = subprocess.run([binary, "check", str(path.name)], cwd=HERE, capture_output=True, text=True)
        lines.append(f"== {name}\nexit {run.returncode}\nstdout: {run.stdout.strip()}\nstderr: {run.stderr.strip()}\n")
    out.write_text("\n".join(lines), encoding="utf-8")
    print(out.read_text())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
