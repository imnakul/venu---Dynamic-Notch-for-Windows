//! Optional read-only Codex app-server request. Use a native executable,
//! never a shell, and let Codex manage its own sign-in.
use super::Limits;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

fn executable() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let arch = std::env::consts::ARCH;
    let platform = if arch == "aarch64" { "arm64" } else { "x64" };
    let vendor = dirs::config_dir().map(|p| {
        p.join("npm/node_modules/@openai/codex/node_modules/@openai")
            .join(format!(
                "codex-win32-{platform}/vendor/{arch}-pc-windows-msvc"
            ))
    });
    let npm = vendor
        .into_iter()
        .flat_map(|dir| [dir.join("bin/codex.exe"), dir.join("codex/codex.exe")]);
    std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("codex.exe"))
        .chain(npm)
        .find(|p| p.is_file())
}

fn exchange(input: impl Read, mut output: impl Write) -> Option<Limits> {
    writeln!(output,r#"{{"id":1,"method":"initialize","params":{{"clientInfo":{{"name":"venu","title":"Venu","version":"{}"}}}}}}"#,env!("CARGO_PKG_VERSION")).ok()?;
    for line in BufReader::new(input.take(1024 * 1024)).lines() {
        let msg: serde_json::Value = serde_json::from_str(&line.ok()?).ok()?;
        match msg["id"].as_u64() {
            Some(1) if msg.get("result").is_some() => {
                output.write_all(b"{\"method\":\"initialized\"}\n{\"id\":2,\"method\":\"account/rateLimits/read\"}\n").ok()?;
            }
            Some(2) => {
                let result = &msg["result"];
                let data = result["rateLimitsByLimitId"]
                    .get("codex")
                    .unwrap_or(&result["rateLimits"]);
                return serde_json::from_value(data.clone()).ok();
            }
            Some(1) => return None,
            _ => {}
        }
    }
    None
}

pub(super) fn read() -> Option<Limits> {
    let mut child = Command::new(executable()?)
        .arg("app-server")
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let (tx, rx) = mpsc::channel();
    let input = child.stdout.take()?;
    let output = child.stdin.take()?;
    let _task = std::thread::Builder::new()
        .name("Codex limits".into())
        .spawn(move || {
            let _ = tx.send(exchange(input, output));
        });
    let result = rx.recv_timeout(Duration::from_secs(8)).ok().flatten();
    // Closing stdin lets Codex exit cleanly. Cap the wait for a stuck helper.
    for _ in 0..10 {
        if child.try_wait().ok().flatten().is_some() {
            return result;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[test]
fn uses_codex_bucket_and_actual_window() {
    let mut out = Vec::new();
    let data=br#"{"id":1,"result":{}}
{"method":"event"}
{"id":2,"result":{"rateLimitsByLimitId":{"codex":{"primary":{"windowDurationMins":15,"usedPercent":22,"resetsAt":4000}}}}}
"#;
    let limits = exchange(&data[..], &mut out).unwrap();
    assert_eq!(limits.current(100)[0].unwrap().window_minutes, 15);
    assert_eq!(limits.current(4000), [None; 2]);
    for line in out.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        serde_json::from_slice::<serde_json::Value>(line).unwrap();
    }
}
