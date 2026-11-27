# 🐸 Portfrog

A small, dependency-free Rust CLI for inspecting listening TCP and UDP sockets on Linux and macOS.

## Install

Requires stable Rust (1.65 or newer), plus `ss` from iproute2 on Linux or `lsof` on macOS.

```sh
cargo install --path .
portfrog list
```

## Usage

```sh
portfrog list
portfrog 8080
portfrog list --json
portfrog 8080 --json
portfrog free 8080
portfrog kill 8080
portfrog kill 8080 --yes
```

`free` tests whether TCP and UDP can bind to the IPv4 wildcard address right now. It does not reserve the port or guarantee future availability; IPv6-only sockets and platform socket options may produce different results.

`kill` sends SIGTERM, not SIGKILL, to every visible owner of matching sockets, after confirmation by default. It rechecks socket ownership before signaling, but PID reuse and races cannot be completely eliminated. It may terminate a process that serves other ports too. No privilege escalation is performed. Missing process IDs cause termination to be refused. Some sockets may be invisible without sufficient permissions. Linux enumerates listening TCP and unconnected UDP sockets; macOS enumerates listening TCP and visible UDP sockets. This is not a full connection tracker.

Exit codes: 0 success (or cancellation), 1 no matching socket for a port lookup or bind unavailable, 2 error.

## Development

```sh
cargo test --locked
cargo build --release --locked
```

MIT license.
