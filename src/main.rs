use std::{io::{self, Write}, process::{Command, ExitCode}, net::{TcpListener, UdpSocket}};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Socket { protocol: String, local: String, port: u16, pid: Option<u32>, process: String, state: String }
fn port_of(s: &str) -> Option<u16> { s.rsplit_once(':')?.1.parse().ok() }
fn parse_ss(s: &str) -> Vec<Socket> {
    let mut out = Vec::new();
    for line in s.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() < 6 { continue; }
        let Some(port) = port_of(fields[4]) else { continue };
        let base = Socket { protocol: fields[0].into(), state: fields[1].into(), local: fields[4].into(), port, pid: None, process: "?".into() };
        let mut found = false;
        for entry in line.split("(\"").skip(1) {
            if let Some((name, tail)) = entry.split_once("\",pid=") {
                if let Some(pid) = tail.split(|c: char| !c.is_ascii_digit()).next().and_then(|v| v.parse().ok()) {
                    out.push(Socket { pid: Some(pid), process: name.into(), ..base.clone() }); found = true;
                }
            }
        }
        if !found { out.push(base); }
    }
    out
}
fn parse_lsof(s: &str, protocol: &str) -> Vec<Socket> {
    let (mut pid, mut name) = (None, String::new());
    let mut out = Vec::new();
    for line in s.lines() {
        let mut chars = line.chars();
        let Some(tag) = chars.next() else { continue };
        let value = chars.as_str();
        match tag {
            'p' => { pid = value.parse().ok(); name.clear(); },
            'c' => name = value.into(),
            'n' => { let local = value.split("->").next().unwrap_or(value); if let Some(port) = port_of(local) { out.push(Socket { protocol: protocol.into(), local: local.into(), port, pid, process: name.clone(), state: if protocol == "tcp" { "LISTEN" } else { "UDP" }.into() }); } },
            _ => {}
        }
    }
    out
}
fn collect() -> Result<Vec<Socket>, String> {
    let mut rows = if cfg!(target_os = "linux") {
        let output = Command::new("ss").args(["-H", "-l", "-t", "-u", "-n", "-p"]).output().map_err(|e| format!("ss (install iproute2): {e}"))?;
        if !output.status.success() { return Err(String::from_utf8_lossy(&output.stderr).into_owned()); }
        parse_ss(&String::from_utf8_lossy(&output.stdout))
    } else if cfg!(target_os = "macos") {
        let mut rows = Vec::new();
        for (protocol, args) in [("tcp", vec!["-nP", "-iTCP", "-sTCP:LISTEN", "-Fpcn"]), ("udp", vec!["-nP", "-iUDP", "-Fpcn"])] {
            let output = Command::new("lsof").args(args).output().map_err(|e| format!("lsof: {e}"))?;
            if !output.status.success() && !(output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty()) { return Err(String::from_utf8_lossy(&output.stderr).into_owned()); }
            rows.extend(parse_lsof(&String::from_utf8_lossy(&output.stdout), protocol));
        }
        rows
    } else { return Err("supported platforms: Linux and macOS".into()); };
    rows.sort_by_key(|r| (r.port, r.protocol.clone(), r.local.clone(), r.pid)); rows.dedup(); Ok(rows)
}
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() { match c { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)), c => out.push(c) } }
    out.push('"'); out
}
fn print_rows(rows: &[Socket], json: bool) {
    if json { let items: Vec<_> = rows.iter().map(|r| format!("{{\"protocol\":{},\"local\":{},\"port\":{},\"pid\":{},\"process\":{},\"state\":{}}}", quote(&r.protocol), quote(&r.local), r.port, r.pid.map(|v| v.to_string()).unwrap_or("null".into()), quote(&r.process), quote(&r.state))).collect(); println!("[{}]", items.join(",")); }
    else { println!("{:<7} {:<6} {:<25} {:<8} {:<18} STATE", "PROTO", "PORT", "LOCAL", "PID", "PROCESS"); for r in rows { println!("{:<7} {:<6} {:<25} {:<8} {:<18} {}", r.protocol, r.port, r.local, r.pid.map(|v| v.to_string()).unwrap_or("?".into()), r.process, r.state); } if rows.is_empty() { println!("No matching sockets found."); } }
}
fn parse_port(s: &str) -> Result<u16, String> { s.parse::<u16>().ok().filter(|p| *p != 0).ok_or_else(|| format!("Invalid port: {s} (expected 1–65535)")) }
fn help() { println!("portfrog 0.1.0\n\nUSAGE:\n  portfrog list [--json]\n  portfrog <PORT> [--json]\n  portfrog free <PORT> [--json]\n  portfrog kill <PORT> [--yes]\n\nfree checks IPv4 wildcard TCP and UDP binding.\nkill sends SIGTERM only after confirmation (unless --yes).\n"); }
fn run() -> Result<u8, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") { help(); return Ok(0); }
    if args == ["--version"] { println!("portfrog 0.1.0"); return Ok(0); }
    let json = args.iter().any(|a| a == "--json"); let yes = args.iter().any(|a| a == "--yes");
    let positional: Vec<&str> = args.iter().filter(|a| *a != "--json" && *a != "--yes").map(String::as_str).collect();
    match positional.as_slice() {
        [] | ["list"] if !yes => { print_rows(&collect()?, json); Ok(0) },
        ["free", p] if !yes => { let p = parse_port(p)?; let tcp = TcpListener::bind(("0.0.0.0", p)); let udp = UdpSocket::bind(("0.0.0.0", p)); let free = tcp.is_ok() && udp.is_ok(); if json { println!("{{\"port\":{p},\"tcp_bindable\":{},\"udp_bindable\":{}}}", tcp.is_ok(), udp.is_ok()); } else { println!("Port {p}: TCP {}, UDP {} (IPv4 wildcard)", if tcp.is_ok() {"bindable"} else {"unavailable"}, if udp.is_ok() {"bindable"} else {"unavailable"}); if let Err(e) = tcp { eprintln!("TCP: {e}"); } if let Err(e) = udp { eprintln!("UDP: {e}"); } } Ok(if free {0} else {1}) },
        ["kill", p] if !json => { let p = parse_port(p)?; let rows: Vec<_> = collect()?.into_iter().filter(|r| r.port == p).collect(); if rows.is_empty() { return Err("No matching sockets found".into()); } if rows.iter().any(|r| r.pid.is_none()) { return Err("Some process IDs are unavailable; refusing to terminate".into()); } let mut pids: Vec<_> = rows.iter().filter_map(|r| r.pid).collect(); pids.sort(); pids.dedup(); if pids.iter().any(|p| *p <= 1 || *p == std::process::id()) { return Err("Refusing protected PID".into()); } print_rows(&rows, false); if !yes { eprint!("Send SIGTERM to these processes? [y/N] "); io::stderr().flush().map_err(|e| e.to_string())?; let mut answer = String::new(); io::stdin().read_line(&mut answer).map_err(|e| e.to_string())?; if !matches!(answer.trim(), "y" | "Y" | "yes" | "YES") { println!("Cancelled."); return Ok(0); } } let current = collect()?; for pid in pids { if !rows.iter().filter(|r| r.pid == Some(pid)).all(|r| current.contains(r)) { return Err(format!("Socket ownership changed for PID {pid}; refusing to terminate")); } let status = Command::new("kill").args(["-TERM", &pid.to_string()]).status().map_err(|e| e.to_string())?; if !status.success() { return Err(format!("Could not signal PID {pid}")); } println!("SIGTERM sent to PID {pid}"); } Ok(0) },
        [p] if !yes => { let p = parse_port(p)?; let rows: Vec<_> = collect()?.into_iter().filter(|r| r.port == p).collect(); print_rows(&rows, json); Ok(if rows.is_empty() {1} else {0}) },
        _ => Err("Invalid arguments; see --help".into())
    }
}
fn main() -> ExitCode { match run() { Ok(code) => ExitCode::from(code), Err(e) => { eprintln!("portfrog: {e}"); ExitCode::from(2) } } }
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn linux_multiple_owners() { let rows = parse_ss("tcp LISTEN 0 128 127.0.0.1:8080 0.0.0.0:* users:((\"node\",pid=42,fd=3),(\"other\",pid=43,fd=4))\nudp UNCONN 0 0 [::]:53 [::]:*"); assert_eq!(rows.len(), 3); assert_eq!(rows[0].pid, Some(42)); assert_eq!(rows[2].port, 53); assert_eq!(rows[2].pid, None); }
    #[test] fn mac_records() { let rows = parse_lsof("p42\ncnode\nf1\nn127.0.0.1:8080\nf2\nn[::1]:8080\n", "tcp"); assert_eq!(rows.len(), 2); assert_eq!(rows[1].pid, Some(42)); }
    #[test] fn validation() { assert!(parse_port("0").is_err()); assert!(parse_port("65536").is_err()); assert_eq!(parse_port("65535"), Ok(65535)); assert_eq!(quote("a\n\""), "\"a\\u000a\\\"\""); }
}
