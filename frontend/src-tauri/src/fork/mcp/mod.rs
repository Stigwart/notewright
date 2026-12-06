//! FORK: F13 - the bundled MCP server (`notewright-mcp`, its own crate in
//! the workspace): where it is, how to add it to an AI tool, and a test run.
//!
//! The test run speaks JSON-RPC to the server directly with `serde_json`
//! (three requests), so the app does not depend on the MCP SDK. Nothing
//! here reads meeting content; logs carry counts and causes only.

pub mod commands;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout};

/// The server's file name next to the app's executable (Tauri strips the
/// target triple when it bundles an `externalBin`).
pub const BINARY: &str = "notewright-mcp";
/// Set to a full path to use another build of the server (dev mode).
pub const ENV_OVERRIDE: &str = "NOTEWRIGHT_MCP";
/// The whole test run must finish within this.
pub const TEST_TIMEOUT: Duration = Duration::from_secs(10);
/// A protocol version every MCP server with an `initialize` handshake knows.
const PROTOCOL_VERSION: &str = "2025-06-18";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct McpInfo {
    /// The server binary was found.
    pub available: bool,
    /// Why it is not available, in plain English.
    pub message: Option<String>,
    /// Full path of the server binary.
    pub command: String,
    pub args: Vec<String>,
    /// `notewright`, or `notewright-dev` for Notewright Dev.
    pub server_name: String,
    /// `{"mcpServers": {...}}` for Claude Desktop's configuration file.
    pub claude_desktop_json: String,
    /// One line for a terminal.
    pub claude_code_command: String,
    /// The meetings folder the server reads (Settings → Storage & Export).
    pub meetings_folder: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct McpTest {
    pub ok: bool,
    /// Meetings the server can see, when the test got that far.
    pub meetings: Option<u64>,
    /// "Working – 5 tools, 142 meetings." or a plain reason.
    pub message: String,
}

impl McpTest {
    fn failed(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            meetings: None,
            message: message.into(),
        }
    }
}

/// `notewright-dev` for the Dev app's identity, so both can be set up side
/// by side; `notewright` otherwise.
pub fn server_name(identifier: &str) -> &'static str {
    if identifier.ends_with(".dev") {
        "notewright-dev"
    } else {
        "notewright"
    }
}

/// `NOTEWRIGHT_MCP` is honoured only in debug builds (dev mode and Notewright
/// Dev, which is built with `--debug`). In a release build its path would be
/// copied into the user's Claude configuration and outlive the variable
/// (review finding N5). Call with `cfg!(debug_assertions)`.
pub fn override_for_build(value: Option<OsString>, debug_build: bool) -> Option<OsString> {
    value.filter(|_| debug_build)
}

/// The server binary: `NOTEWRIGHT_MCP` if it names a file, else next to the
/// app's executable (as `summary_engine/sidecar.rs` finds `llama-helper`).
pub fn find_binary(env_override: Option<OsString>, exe_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = env_override.filter(|p| !p.is_empty()).map(PathBuf::from) {
        if path.is_file() {
            return Some(path);
        }
    }
    let bundled = exe_dir?.join(BINARY);
    bundled.is_file().then_some(bundled)
}

pub fn server_args(data_dir: &Path) -> Vec<String> {
    vec![
        "--data-dir".to_string(),
        data_dir.to_string_lossy().to_string(),
    ]
}

/// The `mcpServers` entry, built as JSON (never by joining strings) so any
/// path is written correctly.
pub fn claude_desktop_json(server_name: &str, command: &str, args: &[String]) -> String {
    let mut servers = serde_json::Map::new();
    servers.insert(
        server_name.to_string(),
        json!({ "command": command, "args": args }),
    );
    serde_json::to_string_pretty(&json!({ "mcpServers": servers })).unwrap_or_default()
}

/// One shell word: single quotes, with any single quote written as `'\''`.
/// Nothing inside single quotes is special to `sh`, `bash` or `zsh`.
pub fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The `claude mcp add` line for the card. Decision P-7: `--scope user` (an
/// option of `claude mcp add`, so before the name and the `--`) adds the
/// server for the user, so it works in every folder, not just the one the
/// command is run in.
pub fn claude_code_command(server_name: &str, command: &str, args: &[String]) -> String {
    let mut line = format!(
        "claude mcp add --scope user {} -- {}",
        server_name,
        shell_quote(command)
    );
    for arg in args {
        line.push(' ');
        if arg.starts_with("--") {
            line.push_str(arg);
        } else {
            line.push_str(&shell_quote(arg));
        }
    }
    line
}

/// Everything the Settings card shows.
pub fn info(
    identifier: &str,
    binary: Option<PathBuf>,
    data_dir: &Path,
    meetings_folder: &Path,
) -> McpInfo {
    let name = server_name(identifier);
    let args = server_args(data_dir);
    let (available, message, command) = match binary {
        Some(path) => (true, None, path.to_string_lossy().to_string()),
        None => (
            false,
            Some(format!(
                "The MCP server ({}) is missing from this copy of Notewright, so AI tools cannot be connected. Reinstall Notewright to restore it.",
                BINARY
            )),
            String::new(),
        ),
    };
    McpInfo {
        available,
        message,
        claude_desktop_json: claude_desktop_json(name, &command, &args),
        claude_code_command: claude_code_command(name, &command, &args),
        command,
        args,
        server_name: name.to_string(),
        meetings_folder: meetings_folder.to_string_lossy().to_string(),
    }
}

// ---------------------------------------------------------------- test run

struct Session {
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
}

impl Session {
    async fn send(&mut self, message: Value) -> Result<(), String> {
        let mut line = message.to_string();
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|_| "The MCP server stopped before answering.".to_string())?;
        self.stdin
            .flush()
            .await
            .map_err(|_| "The MCP server stopped before answering.".to_string())
    }

    /// Sends a request and waits for the reply with the same id, skipping
    /// any notifications the server sends meanwhile.
    async fn request(&mut self, id: u64, method: &str, params: Value) -> Result<Value, String> {
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .await?;
        loop {
            let line = self
                .stdout
                .next_line()
                .await
                .ok()
                .flatten()
                .ok_or_else(|| "The MCP server stopped before answering.".to_string())?;
            let message: Value = serde_json::from_str(&line)
                .map_err(|_| "The MCP server sent a reply that could not be read.".to_string())?;
            if message.get("id") != Some(&json!(id)) {
                continue;
            }
            if message.get("error").is_some() {
                log::warn!("MCP test: the server refused {}", method);
                return Err(format!(
                    "The MCP server refused the \"{}\" request.",
                    method
                ));
            }
            return message
                .get("result")
                .cloned()
                .ok_or_else(|| "The MCP server sent a reply that could not be read.".to_string());
        }
    }
}

/// `initialize`, `tools/list`, then `list_meetings`: (tools, meetings).
async fn converse(session: &mut Session) -> Result<(usize, u64), String> {
    session
        .request(
            1,
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "notewright-settings-test", "version": env!("CARGO_PKG_VERSION") },
            }),
        )
        .await?;
    session
        .send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await?;
    let tools = session
        .request(2, "tools/list", json!({}))
        .await?
        .get("tools")
        .and_then(Value::as_array)
        .map(Vec::len)
        .ok_or_else(|| "The MCP server sent a reply that could not be read.".to_string())?;
    let result = session
        .request(
            3,
            "tools/call",
            json!({ "name": "list_meetings", "arguments": { "limit": 1 } }),
        )
        .await?;
    let text = result
        .get("content")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|c| c.get("text"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if result.get("isError") == Some(&Value::Bool(true)) {
        // The server's own plain message, e.g. the meetings folder is missing.
        return Err(if text.is_empty() {
            "The MCP server could not list the meetings.".to_string()
        } else {
            text.to_string()
        });
    }
    let meetings = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v.get("total").and_then(Value::as_u64))
        .ok_or_else(|| "The MCP server sent a reply that could not be read.".to_string())?;
    Ok((tools, meetings))
}

fn spawn(command: &Path, args: &[String]) -> std::io::Result<Child> {
    tokio::process::Command::new(command)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
}

/// Starts the server, runs the three requests within `timeout`, and always
/// stops the process afterwards.
pub async fn run_test(command: &Path, args: &[String], timeout: Duration) -> McpTest {
    run_test_with_pid(command, args, timeout).await.0
}

/// [`run_test`], also giving the server's process id (when it started) so a
/// test can check the process is gone afterwards.
async fn run_test_with_pid(
    command: &Path,
    args: &[String],
    timeout: Duration,
) -> (McpTest, Option<u32>) {
    let mut child = match spawn(command, args) {
        Ok(child) => child,
        Err(e) => {
            log::warn!("MCP test: could not start the server: {}", e);
            return (
                McpTest::failed("The MCP server could not be started."),
                None,
            );
        }
    };
    let pid = child.id();
    (run_spawned(&mut child, timeout).await, pid)
}

async fn run_spawned(child: &mut Child, timeout: Duration) -> McpTest {
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill().await;
        return McpTest::failed("The MCP server could not be started.");
    };
    let mut session = Session {
        stdin,
        stdout: BufReader::new(stdout).lines(),
    };
    let outcome = tokio::time::timeout(timeout, converse(&mut session)).await;
    drop(session);
    let _ = child.kill().await;
    match outcome {
        Ok(Ok((tools, meetings))) => {
            log::info!("MCP test passed: {} tools, {} meetings", tools, meetings);
            McpTest {
                ok: true,
                meetings: Some(meetings),
                message: format!(
                    "Working – {} tool{}, {} meeting{}.",
                    tools,
                    if tools == 1 { "" } else { "s" },
                    meetings,
                    if meetings == 1 { "" } else { "s" }
                ),
            }
        }
        Ok(Err(message)) => {
            log::warn!("MCP test failed: {}", message);
            McpTest::failed(message)
        }
        Err(_) => {
            log::warn!("MCP test timed out after {:?}", timeout);
            let seconds = timeout.as_millis().div_ceil(1000);
            McpTest::failed(format!(
                "The MCP server did not answer within {} second{}.",
                seconds,
                if seconds == 1 { "" } else { "s" }
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn the_server_name_follows_the_app_identity() {
        assert_eq!(server_name("com.stigwart.notewright"), "notewright");
        assert_eq!(server_name("com.stigwart.notewright.dev"), "notewright-dev");
        assert_eq!(server_name("com.stigwart.notewright.devices"), "notewright");
    }

    const AWKWARD: &str = "/Users/o'brien/Library/Application Support/com.stigwart.notewright.dev";
    const AWKWARD_BIN: &str =
        "/Applications/Notewright \"Dev\" $HOME `x`.app/Contents/MacOS/notewright-mcp";

    #[test]
    fn the_desktop_snippet_is_valid_json_that_round_trips_awkward_paths() {
        let args = server_args(Path::new(AWKWARD));
        let text = claude_desktop_json("notewright-dev", AWKWARD_BIN, &args);
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            value,
            json!({ "mcpServers": { "notewright-dev": {
                "command": AWKWARD_BIN,
                "args": ["--data-dir", AWKWARD],
            }}})
        );
        assert!(text.contains('\n'), "pretty-printed");
        let back_slash = claude_desktop_json("notewright", "C:\\a\\b", &[]);
        assert_eq!(
            serde_json::from_str::<Value>(&back_slash).unwrap()["mcpServers"]["notewright"]
                ["command"],
            "C:\\a\\b"
        );
    }

    #[test]
    fn the_claude_code_command_survives_the_shell() {
        let args = server_args(Path::new(AWKWARD));
        let line = claude_code_command("notewright-dev", AWKWARD_BIN, &args);
        // Decision P-7: added for the user, so it works in every folder.
        assert!(line.starts_with("claude mcp add --scope user notewright-dev -- '/Applications/"));
        // Let a real shell split the line and print each word on its own line.
        let script = line.replacen("claude mcp add", "printf '%s\\n'", 1);
        let output = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(&script)
            .output()
            .unwrap();
        let words: Vec<String> = String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        assert_eq!(
            words,
            vec![
                "--scope",
                "user",
                "notewright-dev",
                "--",
                AWKWARD_BIN,
                "--data-dir",
                AWKWARD
            ]
        );
    }

    #[test]
    fn the_binary_is_found_by_override_or_next_to_the_app() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(find_binary(None, Some(dir.path())), None);
        assert_eq!(find_binary(None, None), None);
        let bundled = dir.path().join(BINARY);
        std::fs::write(&bundled, "").unwrap();
        assert_eq!(find_binary(None, Some(dir.path())), Some(bundled.clone()));
        let other = dir.path().join("my build");
        std::fs::write(&other, "").unwrap();
        assert_eq!(
            find_binary(Some(other.clone().into_os_string()), Some(dir.path())),
            Some(other)
        );
        assert_eq!(
            find_binary(Some("/no/such/file".into()), Some(dir.path())),
            Some(bundled.clone()),
            "an override that names nothing is ignored"
        );
        assert_eq!(
            find_binary(Some("".into()), Some(dir.path())),
            Some(bundled)
        );
    }

    #[test]
    fn the_override_is_honoured_in_debug_builds_only() {
        // Review finding N5: in a release build the override's path would be
        // copied into the user's Claude configuration.
        let value = Some(OsString::from("/tmp/my-server"));
        assert_eq!(override_for_build(value.clone(), true), value);
        assert_eq!(override_for_build(value, false), None);
        assert_eq!(override_for_build(None, true), None);
    }

    #[test]
    fn info_without_the_binary_explains_and_still_names_the_folder() {
        let info = info(
            "com.stigwart.notewright.dev",
            None,
            Path::new("/data"),
            Path::new("/Users/x/Documents/Meetings Dev"),
        );
        assert!(!info.available);
        assert!(info.message.unwrap().contains("missing"));
        assert_eq!(info.server_name, "notewright-dev");
        assert_eq!(info.meetings_folder, "/Users/x/Documents/Meetings Dev");
        let info = super::info(
            "com.stigwart.notewright",
            Some(PathBuf::from("/A/notewright-mcp")),
            Path::new("/data dir"),
            Path::new("/m"),
        );
        assert!(info.available && info.message.is_none());
        assert_eq!(info.command, "/A/notewright-mcp");
        assert_eq!(info.args, vec!["--data-dir", "/data dir"]);
        assert_eq!(
            info.claude_code_command,
            "claude mcp add --scope user notewright -- '/A/notewright-mcp' --data-dir '/data dir'"
        );
    }

    /// A stand-in server: a shell script with this body.
    fn fake_server(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{}", body)).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    /// Answers `initialize` (after a notification) and `tools/list`, then
    /// `list_meetings` with `list_result`, reading each request line first.
    fn answering(list_result: &str) -> String {
        format!(
            r#"read line
echo '{{"jsonrpc":"2.0","method":"notifications/message","params":{{}}}}'
echo '{{"jsonrpc":"2.0","id":1,"result":{{"protocolVersion":"2025-06-18","capabilities":{{"tools":{{}}}},"serverInfo":{{"name":"notewright","version":"0.1.0"}}}}}}'
read line
read line
echo '{{"jsonrpc":"2.0","id":2,"result":{{"tools":[{{"name":"a"}},{{"name":"b"}},{{"name":"c"}},{{"name":"d"}},{{"name":"e"}}]}}}}'
read line
echo '{list_result}'
read line
"#
        )
    }

    #[tokio::test]
    async fn a_working_server_reports_tools_and_meetings() {
        let dir = tempfile::tempdir().unwrap();
        let ok = r#"{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{\"meetings\":[],\"total\":142}"}]}}"#;
        let server = fake_server(dir.path(), "ok", &answering(ok));
        let test = run_test(&server, &[], Duration::from_secs(10)).await;
        assert_eq!(
            test,
            McpTest {
                ok: true,
                meetings: Some(142),
                message: "Working – 5 tools, 142 meetings.".into()
            }
        );
    }

    #[tokio::test]
    async fn a_tool_error_is_passed_on_in_plain_words() {
        let dir = tempfile::tempdir().unwrap();
        let err = r#"{"jsonrpc":"2.0","id":3,"result":{"isError":true,"content":[{"type":"text","text":"The meetings folder /Volumes/X is not available."}]}}"#;
        let server = fake_server(dir.path(), "folder", &answering(err));
        let test = run_test(&server, &[], Duration::from_secs(10)).await;
        assert_eq!(
            test,
            McpTest::failed("The meetings folder /Volumes/X is not available.")
        );
    }

    #[tokio::test]
    async fn a_server_that_exits_is_a_plain_failure() {
        let dir = tempfile::tempdir().unwrap();
        let server = fake_server(dir.path(), "exits", "exit 3\n");
        let test = run_test(&server, &[], Duration::from_secs(10)).await;
        assert_eq!(
            test,
            McpTest::failed("The MCP server stopped before answering.")
        );
        let garbage = fake_server(
            dir.path(),
            "garbage",
            "read line\necho 'hello'\nread line\n",
        );
        assert_eq!(
            run_test(&garbage, &[], Duration::from_secs(10)).await,
            McpTest::failed("The MCP server sent a reply that could not be read.")
        );
        let missing = run_test(&dir.path().join("nothing"), &[], Duration::from_secs(10)).await;
        assert_eq!(
            missing,
            McpTest::failed("The MCP server could not be started.")
        );
    }

    #[tokio::test]
    async fn a_hanging_server_times_out_and_is_killed() {
        // Review 2, S4: the test used to read a pid file the stand-in wrote,
        // which under load could still be unwritten when the timeout killed
        // it. Now the pid comes from the spawn itself, and the `sleep` the
        // stand-in becomes carries a unique argument that `pgrep` can find.
        let dir = tempfile::tempdir().unwrap();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let marker = format!("sleep 30.{}{:09}", std::process::id(), nanos);
        let server = fake_server(dir.path(), "hangs", &format!("exec {}\n", marker));
        let started = std::time::Instant::now();
        let (test, pid) = run_test_with_pid(&server, &[], Duration::from_millis(500)).await;
        assert!(started.elapsed() < Duration::from_secs(5));
        assert_eq!(
            test,
            McpTest::failed("The MCP server did not answer within 1 second.")
        );
        let pid = pid.expect("the stand-in server was started");
        let alive = std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success();
        assert!(!alive, "the server process was stopped");
        let found = std::process::Command::new("pgrep")
            .args(["-f", &marker])
            .output()
            .unwrap();
        assert_eq!(
            found.status.code(),
            Some(1),
            "no process is left running the stand-in's sleep (pgrep found {:?})",
            String::from_utf8_lossy(&found.stdout)
        );
    }

    /// The staged server (Tauri needs it to build this crate at all), so
    /// the hand-written conversation is checked against the real SDK.
    fn staged_server() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join(format!("{}-{}", BINARY, env!("TAURI_ENV_TARGET_TRIPLE")))
    }

    /// The newest modification time among the server crate's sources.
    fn newest_source(dir: &Path) -> std::time::SystemTime {
        let mut newest = std::time::SystemTime::UNIX_EPOCH;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let time = if path.is_dir() {
                newest_source(&path)
            } else {
                std::fs::metadata(&path).unwrap().modified().unwrap()
            };
            newest = newest.max(time);
        }
        newest
    }

    /// The hash saved beside the staged server by every script that stages
    /// it (`setup-worktree.sh`, `dev-build.sh`, `dev.sh`, `release.sh`, all
    /// through `mcp-source-hash.sh`).
    fn staged_hash_file() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("binaries")
            .join("notewright-mcp.sources-sha256")
    }

    /// Whether the staged server was built from the current sources: the
    /// saved hash of the sources it was built from matches the sources now,
    /// or (no saved hash, or a different one) it is newer than every source
    /// file. Review 2, N19: times alone made a `touch` look like a change.
    /// Review 3, S6: the saved hash is trusted only when it was written at the
    /// same time as or after the staged server; an older hash file describes
    /// an earlier build, so the time rule decides.
    fn staged_is_current(
        saved_hash: Option<&str>,
        current_hash: Option<&str>,
        hash_written: Option<std::time::SystemTime>,
        staged: std::time::SystemTime,
        newest_source: std::time::SystemTime,
    ) -> bool {
        let hash_describes_staged = hash_written.is_some_and(|written| written >= staged);
        let same_sources = hash_describes_staged
            && matches!(
                (saved_hash.map(str::trim), current_hash.map(str::trim)),
                (Some(saved), Some(now)) if !saved.is_empty() && saved == now
            );
        same_sources || staged >= newest_source
    }

    #[test]
    fn a_touched_source_with_the_same_content_is_still_current() {
        let t0 = std::time::SystemTime::UNIX_EPOCH;
        let later = t0 + Duration::from_secs(60);
        // Hash saved with (after) the staged server. Touched after staging,
        // content unchanged: current.
        assert!(staged_is_current(
            Some("abc\n"),
            Some("abc"),
            Some(t0),
            t0,
            later
        ));
        // Content changed after staging: not current.
        assert!(!staged_is_current(
            Some("abc"),
            Some("def"),
            Some(t0),
            t0,
            later
        ));
        // No saved hash, or the hash could not be worked out: times decide.
        assert!(!staged_is_current(None, Some("abc"), None, t0, later));
        assert!(!staged_is_current(Some("abc"), None, Some(t0), t0, later));
        assert!(!staged_is_current(Some(""), Some(""), Some(t0), t0, later));
        assert!(staged_is_current(None, None, None, later, t0));
        assert!(staged_is_current(
            Some("abc"),
            Some("def"),
            Some(t0),
            later,
            t0
        ));
    }

    /// Review 3, S6: a hash file older than the staged server describes an
    /// earlier build, so a match proves nothing about the staged binary.
    #[test]
    fn a_hash_saved_before_a_later_restage_is_not_trusted() {
        let t0 = std::time::SystemTime::UNIX_EPOCH;
        let later = t0 + Duration::from_secs(60);
        let latest = t0 + Duration::from_secs(120);
        // Setup saved H1 at t0; another script staged a build of other
        // sources at `later`; the sources went back to H1 at `latest` (a
        // checkout makes them newer than the staged server): not current.
        assert!(!staged_is_current(
            Some("h1"),
            Some("h1"),
            Some(t0),
            later,
            latest
        ));
        // The same, sources older than the re-staged server: the time rule
        // says current.
        assert!(staged_is_current(
            Some("h1"),
            Some("h1"),
            Some(t0),
            latest,
            later
        ));
        // Hash file time unknown: not trusted either.
        assert!(!staged_is_current(
            Some("h1"),
            Some("h1"),
            None,
            later,
            latest
        ));
        // Hash saved with the re-stage (same time or newer): trusted.
        assert!(staged_is_current(
            Some("h1"),
            Some("h1"),
            Some(later),
            later,
            latest
        ));
        assert!(staged_is_current(
            Some("h1"),
            Some("h1"),
            Some(latest),
            later,
            latest
        ));
    }

    /// Review finding N10: this test runs whatever is staged in `binaries/`,
    /// so after a change to the server it would silently test the old one.
    fn assert_staged_server_is_current() {
        let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../notewright-mcp");
        let sources = newest_source(&crate_dir.join("src"))
            .max(newest_source(&crate_dir.join("tests")))
            .max(
                std::fs::metadata(crate_dir.join("Cargo.toml"))
                    .unwrap()
                    .modified()
                    .unwrap(),
            );
        let staged = std::fs::metadata(staged_server())
            .and_then(|m| m.modified())
            .unwrap_or_else(|_| panic!("No MCP server is staged at {}. Run scripts/fork/setup-worktree.sh <main checkout> first.", staged_server().display()));
        let saved = std::fs::read_to_string(staged_hash_file()).ok();
        let hash_written = std::fs::metadata(staged_hash_file())
            .and_then(|m| m.modified())
            .ok();
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/fork/mcp-source-hash.sh");
        let current = std::process::Command::new("bash")
            .arg(&script)
            .arg(&crate_dir)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
        assert!(
            staged_is_current(
                saved.as_deref(),
                current.as_deref(),
                hash_written,
                staged,
                sources
            ),
            "The staged MCP server ({}) was built from older notewright-mcp sources, so this test would check an old server. Run scripts/fork/setup-worktree.sh <main checkout> again to rebuild and stage it.",
            staged_server().display()
        );
    }

    #[tokio::test]
    async fn the_real_server_passes_the_test_run_on_a_made_up_folder() {
        assert_staged_server_is_current();
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let mut index = String::new();
        for (id, title) in [("m-1", "Made-up sync"), ("m-2", "Made-up review")] {
            let dir = root.path().join(id).join("raw");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("meeting.json"),
                json!({ "title": title, "start": "2026-12-01T10:00:00+00:00" }).to_string(),
            )
            .unwrap();
            index.push_str(&format!(
                "{}\n",
                json!({ "id": id, "paths": { "metadata": format!("{}/raw/meeting.json", id) } })
            ));
        }
        std::fs::write(root.path().join("meetings.jsonl"), index).unwrap();
        std::fs::write(
            data.path().join("export_settings.json"),
            json!({ "settings": { "root": root.path() } }).to_string(),
        )
        .unwrap();

        let test = run_test(
            &staged_server(),
            &server_args(data.path()),
            Duration::from_secs(10),
        )
        .await;
        assert_eq!(
            test,
            McpTest {
                ok: true,
                meetings: Some(2),
                message: "Working – 5 tools, 2 meetings.".into()
            }
        );

        let gone = root.path().join("Unplugged");
        std::fs::write(
            data.path().join("export_settings.json"),
            json!({ "settings": { "root": gone } }).to_string(),
        )
        .unwrap();
        let test = run_test(
            &staged_server(),
            &server_args(data.path()),
            Duration::from_secs(10),
        )
        .await;
        assert_eq!(
            test,
            McpTest::failed(format!(
                "The meetings folder {} is not available.",
                gone.display()
            ))
        );
    }
}
