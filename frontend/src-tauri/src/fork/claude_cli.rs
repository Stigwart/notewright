//! FORK: CS-1 - summaries through the owner's Claude subscription.
//!
//! Runs the official, unmodified `claude` command-line tool that is already
//! installed and signed in on this Mac: the prompt goes in on standard input
//! and the answer comes back as JSON. Notewright never reads, copies or stores
//! the Claude login; the tool handles its own sign-in. Variables that would
//! make the tool bill an API key or another cloud account are removed from
//! its environment, and a tool that is not signed in with a Claude account is
//! refused before any meeting text is sent.
//!
//! Nothing here logs prompt or answer text.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

/// The provider's name in settings and the database.
pub const PROVIDER_ID: &str = "claude-subscription";

/// One summary call. The tool is killed when this runs out.
const RUN_TIMEOUT: Duration = Duration::from_secs(600);
/// The sign-in check.
const STATUS_TIMEOUT: Duration = Duration::from_secs(20);

pub const NOT_INSTALLED: &str = "Claude is not installed on this Mac. Install Claude Code, sign in with your Claude account, then try again.";
pub const SIGNED_OUT: &str = "Claude is not signed in. Open Terminal, run \"claude\", sign in with your Claude account, then try again.";
pub const NOT_SUBSCRIPTION: &str = "Claude is signed in with an API key, not a Claude subscription, so Notewright did not use it. Open Terminal, run \"claude\", type /login and sign in with your Claude account.";
/// Starts like the other providers' timeout errors so `fork::llm` sorts it the same way.
const TIMED_OUT: &str = "LLM request timed out: Claude did not answer within 10 minutes.";
const CANCELLED: &str = "Summary generation was cancelled";

/// Removed from the tool's environment: each of these makes it bill an API
/// key or a cloud account in place of the Claude subscription, or sends the
/// request somewhere other than Anthropic.
const BILLING_ENV: [&str; 8] = [
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_CUSTOM_HEADERS",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CODE_USE_FOUNDRY",
    "ANTHROPIC_MODEL",
];

/// What the settings screen shows about the tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaudeCliStatus {
    /// `ready`, `missing`, `signed_out`, `not_subscription` or `unknown`.
    pub state: &'static str,
    /// A plain sentence for the screen.
    pub message: String,
    /// The plan the tool reports (for example "max"), when ready.
    pub plan: Option<String>,
}

impl ClaudeCliStatus {
    fn new(state: &'static str, message: impl Into<String>, plan: Option<String>) -> Self {
        Self {
            state,
            message: message.into(),
            plan,
        }
    }
}

/// Where the tool is usually installed. An app opened from the Dock does not
/// get the Terminal's PATH, so these are tried after the PATH.
fn usual_places(home: &Path) -> Vec<PathBuf> {
    vec![
        home.join(".local/bin/claude"),
        home.join(".claude/local/claude"),
        PathBuf::from("/opt/homebrew/bin/claude"),
        PathBuf::from("/usr/local/bin/claude"),
        home.join(".npm-global/bin/claude"),
    ]
}

fn first_file(places: &[PathBuf]) -> Option<PathBuf> {
    places.iter().find(|p| p.is_file()).cloned()
}

fn find_binary() -> Option<PathBuf> {
    which::which("claude")
        .ok()
        .or_else(|| dirs::home_dir().and_then(|home| first_file(&usual_places(&home))))
}

/// An empty folder to run the tool in, so it picks up no project files.
fn neutral_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("notewright-claude");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn base_command(binary: &Path) -> Command {
    let mut command = Command::new(binary);
    for name in BILLING_ENV {
        command.env_remove(name);
    }
    command
        .current_dir(neutral_dir())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

/// Only names a model could have; anything else falls back to Sonnet (CS-2).
fn safe_model(model: &str) -> &str {
    let model = model.trim();
    let ok = !model.is_empty()
        && !model.starts_with('-')
        && model
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '[' | ']'));
    if ok {
        model
    } else {
        "sonnet"
    }
}

/// The arguments for one answer: no tools, no connectors, no skills, no saved
/// session and none of the user's or a project's Claude settings.
fn run_args(model: &str, system_prompt: &str) -> Vec<String> {
    vec![
        "-p".into(),
        format!("--system-prompt={}", system_prompt),
        "--tools".into(),
        String::new(),
        "--strict-mcp-config".into(),
        "--disable-slash-commands".into(),
        "--no-session-persistence".into(),
        "--setting-sources".into(),
        String::new(),
        "--model".into(),
        safe_model(model).into(),
        "--output-format".into(),
        "json".into(),
    ]
}

#[derive(Deserialize)]
struct AuthStatus {
    #[serde(rename = "loggedIn", default)]
    logged_in: bool,
    #[serde(rename = "authMethod", default)]
    auth_method: Option<String>,
    #[serde(rename = "subscriptionType", default)]
    subscription_type: Option<String>,
}

/// Reads what `claude auth status` printed.
fn parse_auth_status(stdout: &str) -> ClaudeCliStatus {
    let Some(status) = json_object::<AuthStatus>(stdout) else {
        return ClaudeCliStatus::new(
            "unknown",
            "Claude is installed, but Notewright could not read whether it is signed in.",
            None,
        );
    };
    if !status.logged_in {
        return ClaudeCliStatus::new("signed_out", SIGNED_OUT, None);
    }
    if status.auth_method.as_deref() != Some("claude.ai") {
        return ClaudeCliStatus::new("not_subscription", NOT_SUBSCRIPTION, None);
    }
    let message = match status.subscription_type.as_deref() {
        Some(plan) if !plan.is_empty() => {
            format!("Claude is signed in with your {} plan.", capitalise(plan))
        }
        _ => "Claude is signed in with your Claude account.".to_string(),
    };
    ClaudeCliStatus::new("ready", message, status.subscription_type)
}

fn capitalise(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// The JSON object in the tool's output: all of it, or its last line that is one.
fn json_object<T: for<'de> Deserialize<'de>>(stdout: &str) -> Option<T> {
    let trimmed = stdout.trim();
    serde_json::from_str(trimmed).ok().or_else(|| {
        trimmed
            .lines()
            .rev()
            .find_map(|line| serde_json::from_str(line.trim()).ok())
    })
}

#[derive(Deserialize)]
struct RunOutput {
    #[serde(default)]
    is_error: bool,
    #[serde(default)]
    result: Option<String>,
}

/// The answer from `claude -p --output-format json`, or the tool's own error
/// (for example a usage limit) as a plain sentence.
fn parse_run_output(stdout: &str, exit_ok: bool) -> Result<String, String> {
    let Some(output) = json_object::<RunOutput>(stdout) else {
        return Err(if exit_ok {
            "Failed to parse response: Claude's answer could not be read.".to_string()
        } else {
            "Claude stopped with an error before answering.".to_string()
        });
    };
    let text = output.result.unwrap_or_default();
    if output.is_error || !exit_ok {
        let reason: String = text.trim().chars().take(300).collect();
        return Err(if reason.is_empty() {
            "Claude stopped with an error before answering.".to_string()
        } else {
            format!("Claude could not answer: {}", reason)
        });
    }
    if text.trim().is_empty() {
        return Err("No text content in LLM response".to_string());
    }
    Ok(text)
}

async fn status_of(binary: &Path) -> ClaudeCliStatus {
    let mut command = base_command(binary);
    command.args(["auth", "status"]).stdin(Stdio::null());
    match tokio::time::timeout(STATUS_TIMEOUT, command.output()).await {
        Ok(Ok(output)) => parse_auth_status(&String::from_utf8_lossy(&output.stdout)),
        Ok(Err(error)) => {
            log::warn!("Claude sign-in check could not start: {}", error.kind());
            ClaudeCliStatus::new(
                "unknown",
                "Claude is installed, but it could not be started.",
                None,
            )
        }
        Err(_) => ClaudeCliStatus::new(
            "unknown",
            "Claude is installed, but it did not answer the sign-in check.",
            None,
        ),
    }
}

/// Whether the tool is installed and signed in with a Claude account.
pub async fn status() -> ClaudeCliStatus {
    match find_binary() {
        Some(binary) => status_of(&binary).await,
        None => ClaudeCliStatus::new("missing", NOT_INSTALLED, None),
    }
}

/// One prompt, one answer, through the tool at `binary`.
async fn generate_with(
    binary: &Path,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    cancel: Option<&CancellationToken>,
    timeout: Duration,
) -> Result<String, String> {
    // Never send meeting text to a tool that would bill an API key, or that
    // is signed out. An unreadable check is let through: the run reports it.
    let status = status_of(binary).await;
    if matches!(status.state, "signed_out" | "not_subscription") {
        return Err(status.message);
    }

    let mut command = base_command(binary);
    command
        .args(run_args(model, system_prompt))
        .stdin(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("Claude could not be started ({}).", error.kind()))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Claude could not be started (no input).".to_string())?;
    let prompt = user_prompt.as_bytes().to_vec();
    // Written alongside the read below so a large transcript cannot stall.
    let writer = tokio::spawn(async move {
        let _ = stdin.write_all(&prompt).await;
        let _ = stdin.shutdown().await;
    });

    let started = std::time::Instant::now();
    let run = child.wait_with_output();
    let cancelled = async {
        match cancel {
            Some(token) => token.cancelled().await,
            None => std::future::pending().await,
        }
    };
    // Dropping `run` on the other branches kills the tool (kill_on_drop).
    let output = tokio::select! {
        output = run => output,
        _ = cancelled => {
            writer.abort();
            return Err(CANCELLED.to_string());
        }
        _ = tokio::time::sleep(timeout) => {
            writer.abort();
            return Err(TIMED_OUT.to_string());
        }
    };
    let output =
        output.map_err(|error| format!("Claude stopped unexpectedly ({}).", error.kind()))?;
    let result = parse_run_output(
        &String::from_utf8_lossy(&output.stdout),
        output.status.success(),
    );
    log::info!(
        "Claude subscription call finished; model={}, ok={}, seconds={:.1}, prompt_bytes={}",
        safe_model(model),
        result.is_ok(),
        started.elapsed().as_secs_f64(),
        user_prompt.len()
    );
    result
}

/// One prompt, one answer, on the Claude subscription.
pub async fn generate(
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    cancel: Option<&CancellationToken>,
) -> Result<String, String> {
    let binary = find_binary().ok_or_else(|| NOT_INSTALLED.to_string())?;
    generate_with(
        &binary,
        model,
        system_prompt,
        user_prompt,
        cancel,
        RUN_TIMEOUT,
    )
    .await
}

/// For the settings screen.
#[tauri::command]
pub async fn fork_claude_cli_status() -> ClaudeCliStatus {
    status().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A stand-in `claude`: answers `auth status` with `auth`, and for a run
    /// saves what it was given (arguments, input, environment) and prints `run`.
    fn fake_claude(dir: &Path, auth: &str, run: &str) -> PathBuf {
        let path = dir.join("claude");
        let script = format!(
            "#!/bin/sh\nif [ \"$1\" = auth ]; then\n  printf '%s' '{auth}'\n  exit 0\nfi\n\
             printf '%s\\n' \"$@\" > \"{dir}/args\"\ncat > \"{dir}/stdin\"\nenv > \"{dir}/env\"\npwd > \"{dir}/cwd\"\n{run}\n",
            auth = auth,
            dir = dir.display(),
            run = run,
        );
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    const SIGNED_IN: &str =
        r#"{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"max"}"#;

    #[test]
    fn auth_status_is_read() {
        let ready = parse_auth_status(SIGNED_IN);
        assert_eq!(ready.state, "ready");
        assert_eq!(ready.plan.as_deref(), Some("max"));
        assert_eq!(ready.message, "Claude is signed in with your Max plan.");

        assert_eq!(
            parse_auth_status(r#"{"loggedIn":false}"#).state,
            "signed_out"
        );
        assert_eq!(
            parse_auth_status(r#"{"loggedIn":true,"authMethod":"api_key"}"#).state,
            "not_subscription"
        );
        assert_eq!(parse_auth_status("not json").state, "unknown");
    }

    #[test]
    fn run_output_is_read() {
        assert_eq!(
            parse_run_output(r##"{"is_error":false,"result":"# Summary"}"##, true),
            Ok("# Summary".to_string())
        );
        // A warning line before the JSON does not hide the answer.
        assert_eq!(
            parse_run_output("warning\n{\"is_error\":false,\"result\":\"ok\"}\n", true),
            Ok("ok".to_string())
        );
        assert_eq!(
            parse_run_output(r#"{"is_error":true,"result":"Usage limit reached"}"#, false),
            Err("Claude could not answer: Usage limit reached".to_string())
        );
        assert_eq!(
            parse_run_output(r#"{"is_error":false,"result":"  "}"#, true),
            Err("No text content in LLM response".to_string())
        );
        assert!(parse_run_output("", false).is_err());
        assert!(parse_run_output("garbage", true).is_err());
    }

    #[test]
    fn odd_model_names_fall_back_to_sonnet() {
        assert_eq!(safe_model("opus"), "opus");
        assert_eq!(safe_model("claude-sonnet-5-5"), "claude-sonnet-5-5");
        assert_eq!(safe_model(""), "sonnet");
        assert_eq!(safe_model("--dangerously-skip-permissions"), "sonnet");
        assert_eq!(safe_model("opus; rm -rf"), "sonnet");
    }

    #[test]
    fn the_first_installed_place_is_used() {
        let dir = tempfile::tempdir().unwrap();
        let present = dir.path().join("claude");
        std::fs::write(&present, "").unwrap();
        let places = vec![dir.path().join("missing"), present.clone()];
        assert_eq!(first_file(&places), Some(present));
        assert_eq!(first_file(&[dir.path().join("missing")]), None);
    }

    #[tokio::test]
    async fn a_run_sends_the_prompt_on_stdin_without_tools_or_billing_variables() {
        let dir = tempfile::tempdir().unwrap();
        let binary = fake_claude(
            dir.path(),
            SIGNED_IN,
            r##"printf '%s' '{"is_error":false,"result":"# Made-up summary"}'"##,
        );
        // Set on this test process so the child would inherit them if not removed.
        std::env::set_var("ANTHROPIC_API_KEY", "made-up-key");
        std::env::set_var("CLAUDE_CODE_USE_BEDROCK", "1");
        let prompt = "made-up transcript line\n".repeat(20_000); // about 480 KB
        let answer =
            generate_with(&binary, "opus", "--system text", &prompt, None, RUN_TIMEOUT).await;
        std::env::remove_var("ANTHROPIC_API_KEY");
        std::env::remove_var("CLAUDE_CODE_USE_BEDROCK");

        assert_eq!(answer, Ok("# Made-up summary".to_string()));
        assert_eq!(
            std::fs::read_to_string(dir.path().join("stdin")).unwrap(),
            prompt
        );
        let env = std::fs::read_to_string(dir.path().join("env")).unwrap();
        assert!(!env.contains("ANTHROPIC_API_KEY"));
        assert!(!env.contains("CLAUDE_CODE_USE_BEDROCK"));
        let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
        let args: Vec<&str> = args.lines().collect();
        assert_eq!(
            args,
            vec![
                "-p",
                "--system-prompt=--system text",
                "--tools",
                "",
                "--strict-mcp-config",
                "--disable-slash-commands",
                "--no-session-persistence",
                "--setting-sources",
                "",
                "--model",
                "opus",
                "--output-format",
                "json",
            ]
        );
        let cwd = std::fs::read_to_string(dir.path().join("cwd")).unwrap();
        assert!(cwd.trim().ends_with("notewright-claude"));
    }

    #[tokio::test]
    async fn nothing_is_sent_when_signed_out_or_on_an_api_key() {
        for (auth, expected) in [
            (r#"{"loggedIn":false}"#, SIGNED_OUT),
            (
                r#"{"loggedIn":true,"authMethod":"api_key"}"#,
                NOT_SUBSCRIPTION,
            ),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let binary = fake_claude(dir.path(), auth, "echo should-not-run");
            let answer = generate_with(&binary, "sonnet", "sys", "user", None, RUN_TIMEOUT).await;
            assert_eq!(answer, Err(expected.to_string()));
            assert!(!dir.path().join("stdin").exists(), "the prompt was sent");
        }
    }

    #[tokio::test]
    async fn the_tools_own_error_is_passed_on() {
        let dir = tempfile::tempdir().unwrap();
        let binary = fake_claude(
            dir.path(),
            SIGNED_IN,
            "printf '%s' '{\"is_error\":true,\"result\":\"Usage limit reached\"}'\nexit 1",
        );
        let answer = generate_with(&binary, "sonnet", "sys", "user", None, RUN_TIMEOUT).await;
        assert_eq!(
            answer,
            Err("Claude could not answer: Usage limit reached".to_string())
        );
    }

    #[tokio::test]
    async fn cancelling_and_timing_out_stop_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let binary = fake_claude(dir.path(), SIGNED_IN, "sleep 30");

        let token = CancellationToken::new();
        let canceller = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            canceller.cancel();
        });
        let started = std::time::Instant::now();
        let answer =
            generate_with(&binary, "sonnet", "sys", "user", Some(&token), RUN_TIMEOUT).await;
        assert_eq!(answer, Err(CANCELLED.to_string()));
        assert!(started.elapsed() < Duration::from_secs(10));

        let answer = generate_with(
            &binary,
            "sonnet",
            "sys",
            "user",
            None,
            Duration::from_millis(300),
        )
        .await;
        assert_eq!(answer, Err(TIMED_OUT.to_string()));
    }
}
