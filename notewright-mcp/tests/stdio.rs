//! FORK: F13 - end-to-end: the built `notewright-mcp` binary on a fixture
//! meetings folder, spoken to over stdio like an MCP client would.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const SERVER: &str = env!("CARGO_BIN_EXE_notewright-mcp");

/// Words that appear only inside meeting content: they must never reach stderr.
const PRIVATE_WORDS: [&str; 4] = ["Zanzibar", "quokka", "Ed Example", "ed@example.com"];

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "notewright-mcp-it-{}-{}-{}",
            label,
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(std::fs::canonicalize(dir).unwrap())
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.0.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Every file under `dir` with its bytes and modification time.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                stack.push(path);
            } else {
                out.insert(
                    path.clone(),
                    (std::fs::read(&path).unwrap(), meta.modified().unwrap()),
                );
            }
        }
    }
    out
}

/// A meetings folder like the app writes: one meeting with metadata, one
/// without (Markdown only), one deleted, and an unreadable index line.
fn fixture_folder() -> TempDir {
    let root = TempDir::new("root");
    let pricing = json!({
        "export_version": 1, "type": "meeting", "meeting_id": "m-pricing", "title": "Pricing review",
        "start": "2026-12-01T10:00:00+00:00", "end": "2026-12-01T10:30:00+00:00", "duration_minutes": 30,
        "duration_seconds": 1800.0, "source": "manual", "auto_recorded": false,
        "calendar": {"event_id": "e1", "title": "Pricing review", "organiser": "Stuart <stuart@example.com>",
            "attendees": [{"name": "Ed Example", "email": "ed@example.com"}], "conference_url": null, "description": null},
        "template": null, "summary_model": null, "summary_status": "generated",
        "summary_file": "../summary.md", "transcript_file": "../transcript.md", "notes_file": null, "audio_file": null,
        "language": "en", "app_version": "1.0.3", "updated": "2026-12-01T10:31:00+00:00",
        "summary_markdown": "We kept the Zanzibar plan.", "notes_markdown": "- quokka pricing page",
        "notes_line_times": [12.0],
        "segments": [{"start_s": 1.0, "end_s": 3.0, "speaker": "Me", "text": "Shall we talk about Zanzibar pricing?"}],
        "actions": [{"id": "act-1", "task": "Send the Zanzibar deck", "owner": "Ed Example", "owner_is_me": false,
            "due": "2026-12-11", "due_text": "next Friday", "at": 754, "done": false}],
        "decisions": [{"id": "dec-1", "decision": "Keep the Zanzibar plan", "at": 1312}]
    });
    root.write(
        "011226 1000 Pricing review/raw/meeting.json",
        &serde_json::to_string_pretty(&pricing).unwrap(),
    );
    root.write(
        "011226 1000 Pricing review/summary.md",
        "---\ntype: meeting-summary\n---\n\n# Pricing review\n\nWe kept the Zanzibar plan.\n",
    );
    root.write(
        "021226 0900 Hiring/transcript.md",
        "---\ntype: meeting-transcript\nmeeting_id: \"m-hiring\"\ntitle: \"Hiring\"\nstart: 2026-12-02T09:00:00+00:00\nend: null\nduration_minutes: 20\nsource: manual\ncalendar: null\nsummary_status: missing\n---\n\n# Hiring\n\n[00:00:05] **Me:** We need a quokka wrangler.\n",
    );
    root.write("011126 0900 Old/raw/meeting.json", r#"{"title":"Old","start":"2026-11-01T09:00:00+00:00","summary_markdown":"deleted meeting"}"#);
    let lines = [
        json!({"id": "m-pricing", "title": "Pricing review", "start": "2026-12-01T10:00:00+00:00", "end": "2026-12-01T10:30:00+00:00",
               "source": "manual", "summary_status": "generated", "open_actions": 1,
               "paths": {"dir": "011226 1000 Pricing review", "raw": "011226 1000 Pricing review/raw",
                         "summary": "011226 1000 Pricing review/summary.md", "transcript": null,
                         "metadata": "011226 1000 Pricing review/raw/meeting.json", "notes": null, "audio": null},
               "updated": "2026-12-01T10:31:00+00:00"})
        .to_string(),
        "{not json".to_string(),
        json!({"id": "m-hiring", "title": "Hiring", "start": "2026-12-02T09:00:00+00:00", "source": "manual",
               "summary_status": "missing",
               "paths": {"dir": "021226 0900 Hiring", "summary": null, "transcript": "021226 0900 Hiring/transcript.md",
                         "metadata": null, "notes": null}})
        .to_string(),
        json!({"id": "m-old", "title": "Old", "paths": {"metadata": "011126 0900 Old/raw/meeting.json"}}).to_string(),
        json!({"id": "m-old", "title": "Old", "deleted": true, "paths": {"metadata": "011126 0900 Old/raw/meeting.json"}}).to_string(),
    ];
    root.write("meetings.jsonl", &format!("{}\n", lines.join("\n")));
    root
}

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    /// Every line the server wrote to stdout.
    lines: Vec<String>,
}

impl Client {
    fn start(args: &[&str]) -> Self {
        let mut child = Command::new(SERVER)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            stdin,
            stdout,
            next_id: 1,
            lines: Vec::new(),
        }
    }

    fn send(&mut self, message: Value) {
        writeln!(self.stdin, "{}", message).unwrap();
        self.stdin.flush().unwrap();
    }

    /// Sends a request and returns the response with the same id.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            let read = self.stdout.read_line(&mut line).unwrap();
            assert!(
                read > 0,
                "the server closed stdout while waiting for {}",
                method
            );
            self.lines.push(line.clone());
            let message: Value = serde_json::from_str(&line).unwrap();
            if message["id"] == json!(id) {
                return message;
            }
        }
    }

    fn initialize(&mut self) -> Value {
        let response = self.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {},
                   "clientInfo": {"name": "test-client", "version": "1.0"}}),
        );
        self.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        response
    }

    /// Calls a tool; returns (is_error, the text of its one content block).
    fn call(&mut self, name: &str, arguments: Value) -> (bool, String) {
        let response = self.request("tools/call", json!({"name": name, "arguments": arguments}));
        let result = &response["result"];
        let content = result["content"].as_array().unwrap();
        assert_eq!(content.len(), 1, "{}", response);
        assert_eq!(content[0]["type"], "text");
        (
            result["isError"] == json!(true),
            content[0]["text"].as_str().unwrap().to_string(),
        )
    }

    fn call_json(&mut self, name: &str, arguments: Value) -> Value {
        let (is_error, text) = self.call(name, arguments);
        assert!(!is_error, "{} failed: {}", name, text);
        serde_json::from_str(&text).unwrap()
    }

    /// Closes stdin, waits for exit and returns stderr.
    fn finish(mut self) -> String {
        drop(self.stdin);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if self.child.try_wait().unwrap().is_some() {
                break;
            }
            assert!(Instant::now() < deadline, "the server did not exit");
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut rest = String::new();
        self.stdout.read_to_string(&mut rest).unwrap();
        self.lines.extend(rest.lines().map(str::to_string));
        for line in &self.lines {
            let message: Value = serde_json::from_str(line)
                .unwrap_or_else(|_| panic!("stdout carried a non-protocol line: {:?}", line));
            assert_eq!(message["jsonrpc"], "2.0", "{}", line);
        }
        let mut stderr = String::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut stderr)
            .unwrap();
        stderr
    }
}

#[test]
fn the_server_speaks_mcp_over_stdio_and_leaves_the_folder_untouched() {
    let root = fixture_folder();
    let data = TempDir::new("data");
    data.write(
        "export_settings.json",
        &json!({"settings": {"root": root.0, "enabled": true}}).to_string(),
    );
    let before = snapshot(&root.0);
    let mut client = Client::start(&["--data-dir", data.0.to_str().unwrap()]);

    let init = client.initialize();
    let result = &init["result"];
    assert_eq!(result["serverInfo"]["name"], "notewright");
    assert_eq!(result["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert!(result["capabilities"]["tools"].is_object());
    assert!(
        result["instructions"]
            .as_str()
            .unwrap()
            .contains("read-only")
            || result["instructions"]
                .as_str()
                .unwrap()
                .contains("only reads")
    );

    // Exactly the five tools, each described, with a schema, read-only.
    let tools = client.request("tools/list", json!({}));
    let tools = tools["result"]["tools"].as_array().unwrap().clone();
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "get_meeting",
            "list_actions",
            "list_meetings",
            "list_people",
            "search_meetings"
        ]
    );
    for tool in &tools {
        assert!(tool["description"].as_str().unwrap().len() > 80, "{}", tool);
        assert_eq!(tool["inputSchema"]["type"], "object", "{}", tool);
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{}", tool);
    }
    let search_schema = &tools
        .iter()
        .find(|t| t["name"] == "search_meetings")
        .unwrap()["inputSchema"];
    assert_eq!(search_schema["required"], json!(["query"]));
    assert!(search_schema["properties"]["limit"].is_object());
    let get_schema = &tools.iter().find(|t| t["name"] == "get_meeting").unwrap()["inputSchema"];
    assert_eq!(get_schema["required"], json!(["id"]));

    // One call per tool.
    let found = client.call_json("search_meetings", json!({"query": "zanzibar"}));
    assert_eq!(found["total"], 1);
    assert_eq!(found["results"][0]["id"], "m-pricing");
    assert_eq!(found["results"][0]["found_in"], "summary");

    let listed = client.call_json("list_meetings", json!({}));
    assert_eq!(listed["total"], 2, "the deleted meeting never appears");
    assert_eq!(listed["meetings"][0]["id"], "m-hiring");
    assert_eq!(listed["meetings"][0]["duration_minutes"], 20);
    assert_eq!(listed["meetings"][1]["open_actions"], 1);

    let meeting = client.call_json(
        "get_meeting",
        json!({"id": "m-pricing", "include": ["notes", "actions", "transcript"]}),
    );
    assert_eq!(meeting["summary"], "We kept the Zanzibar plan.");
    assert_eq!(meeting["notes"], "- quokka pricing page");
    assert_eq!(meeting["decisions"][0]["id"], "dec-1");
    assert_eq!(meeting["transcript"]["segments"][0]["at"], "00:00:01");
    let markdown_only = client.call_json(
        "get_meeting",
        json!({"id": "m-hiring", "include": ["transcript"]}),
    );
    assert_eq!(
        markdown_only["transcript"]["segments"][0]["text"],
        "We need a quokka wrangler."
    );

    let actions = client.call_json("list_actions", json!({}));
    assert_eq!(actions["total"], 1);
    assert_eq!(actions["actions"][0]["meeting"]["id"], "m-pricing");

    let people = client.call_json("list_people", json!({}));
    assert_eq!(people["people"].as_array().unwrap().len(), 2);

    // Bad arguments and unknown ids are tool errors, not crashes.
    let (is_error, text) = client.call("get_meeting", json!({"id": "m-old"}));
    assert!(is_error);
    assert_eq!(text, "No meeting with that id.");
    let (is_error, text) = client.call("search_meetings", json!({"query": "x", "limit": 99}));
    assert!(is_error);
    assert_eq!(text, "limit must be between 1 and 50.");
    let (is_error, _) = client.call("search_meetings", json!({}));
    assert!(is_error);

    // An unknown tool gets the SDK's standard protocol error.
    let unknown = client.request(
        "tools/call",
        json!({"name": "delete_meeting", "arguments": {}}),
    );
    assert!(unknown["error"]["code"].is_i64(), "{}", unknown);

    let stderr = client.finish();
    assert!(
        stderr.contains("skipped 1 unreadable line(s)"),
        "{}",
        stderr
    );
    for word in PRIVATE_WORDS {
        assert!(
            !stderr.contains(word),
            "stderr leaked meeting content: {}",
            stderr
        );
    }
    assert_eq!(before, snapshot(&root.0), "the meetings folder was changed");
    assert_eq!(
        snapshot(&data.0).len(),
        1,
        "nothing was written to the data folder"
    );
}

#[test]
fn a_missing_folder_is_reported_by_every_tool_and_the_server_keeps_running() {
    let parent = TempDir::new("parent");
    let root = parent.0.join("Unplugged drive");
    let mut client = Client::start(&[
        "--data-dir",
        "/nonexistent",
        "--root",
        root.to_str().unwrap(),
    ]);
    client.initialize();
    let expected = format!("The meetings folder {} is not available.", root.display());
    for (tool, arguments) in [
        ("search_meetings", json!({"query": "x"})),
        ("list_meetings", json!({})),
        ("get_meeting", json!({"id": "m"})),
        ("list_actions", json!({})),
        ("list_people", json!({})),
    ] {
        assert_eq!(client.call(tool, arguments), (true, expected.clone()));
    }
    // The folder comes back: the same server now answers.
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(client.call_json("list_meetings", json!({}))["total"], 0);
    let stderr = client.finish();
    assert!(!stderr.contains("panicked"), "{}", stderr);
    assert!(!root.join("meetings.jsonl").exists(), "nothing is created");
}

/// The settings file as the app's store writes it.
fn write_settings(data: &TempDir, root: &Path) {
    let settings = json!({"settings": {"enabled": true, "root": root, "structure": "flat"}});
    data.write(
        "export_settings.json",
        &serde_json::to_string_pretty(&settings).unwrap(),
    );
}

#[test]
fn changes_to_the_folder_and_the_settings_are_picked_up_without_restarting() {
    let root = fixture_folder();
    let data = TempDir::new("data");
    write_settings(&data, &root.0);
    let mut client = Client::start(&["--data-dir", data.0.to_str().unwrap()]);
    client.initialize();
    assert_eq!(client.call_json("list_meetings", json!({}))["total"], 2);

    // A meeting deleted in the app: the index gains a line.
    let index = root.0.join("meetings.jsonl");
    let mut text = std::fs::read_to_string(&index).unwrap();
    text.push_str(&format!(
        "{}\n",
        json!({"id": "m-hiring", "title": "Hiring", "deleted": true, "paths": {}})
    ));
    std::fs::write(&index, text).unwrap();
    let listed = client.call_json("list_meetings", json!({}));
    assert_eq!(listed["total"], 1);
    assert_eq!(listed["meetings"][0]["id"], "m-pricing");

    // A summary regenerated in the app: the meeting file is rewritten.
    let file = root.0.join("011226 1000 Pricing review/raw/meeting.json");
    let mut meeting: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    meeting["summary_markdown"] = json!("A new, longer summary about the platypus.");
    std::fs::write(&file, serde_json::to_string_pretty(&meeting).unwrap()).unwrap();
    let read = client.call_json("get_meeting", json!({"id": "m-pricing"}));
    assert_eq!(read["summary"], "A new, longer summary about the platypus.");

    // The meetings folder moved in Settings: the server follows it.
    let moved = TempDir::new("moved");
    moved.write(
        "m/raw/meeting.json",
        r#"{"title":"In the new folder","start":"2026-12-04T09:00:00+00:00"}"#,
    );
    moved.write(
        "meetings.jsonl",
        &format!(
            "{}\n",
            json!({"id": "m-new", "paths": {"metadata": "m/raw/meeting.json"}})
        ),
    );
    write_settings(&data, &moved.0);
    let listed = client.call_json("list_meetings", json!({}));
    assert_eq!(listed["total"], 1);
    assert_eq!(listed["meetings"][0]["title"], "In the new folder");

    let stderr = client.finish();
    assert!(!stderr.contains("platypus"), "{}", stderr);
}

/// Review finding B1: a notes line ending in `]` with a multi-byte character
/// near its end made four tools fail on every call.
#[test]
fn non_ascii_notes_never_break_the_tools_or_reach_stderr() {
    let root = TempDir::new("b1");
    let front = "---\ntype: meeting-notes\nmeeting_id: \"m-notes\"\ntitle: \"Réunion\"\nstart: 2026-12-03T09:00:00+00:00\nend: null\nduration_minutes: 20\nsource: manual\ncalendar: null\nsummary_status: missing\n---\n\n# Réunion\n\n";
    root.write(
        "m/notes.md",
        &format!(
            "{}Wombat agreed price é1234567]\nx 🙂123456]\n価格 [商定]\nWombat follow-up [00:01:02]\n",
            front
        ),
    );
    root.write(
        "meetings.jsonl",
        &format!(
            "{}\n",
            json!({"id": "m-notes", "title": "Réunion", "start": "2026-12-03T09:00:00+00:00",
                   "paths": {"notes": "m/notes.md", "metadata": null}})
        ),
    );
    let mut client = Client::start(&[
        "--data-dir",
        "/nonexistent",
        "--root",
        root.0.to_str().unwrap(),
    ]);
    client.initialize();
    assert_eq!(client.call_json("list_meetings", json!({}))["total"], 1);
    assert_eq!(client.call_json("list_meetings", json!({}))["total"], 1);
    assert_eq!(
        client.call_json("search_meetings", json!({"query": "wombat"}))["total"],
        1
    );
    assert_eq!(client.call_json("list_actions", json!({}))["total"], 0);
    assert!(client.call_json("list_people", json!({}))["people"].is_array());
    let read = client.call_json(
        "get_meeting",
        json!({"id": "m-notes", "include": ["notes"]}),
    );
    assert_eq!(
        read["notes"],
        "Wombat agreed price é1234567]\nx 🙂123456]\n価格 [商定]\nWombat follow-up"
    );
    let stderr = client.finish();
    assert!(!stderr.contains("panicked"), "{}", stderr);
    assert!(
        !stderr.contains("Wombat") && !stderr.contains('é'),
        "{}",
        stderr
    );
}

#[test]
fn bad_command_lines_exit_with_a_usage_message_on_stderr_only() {
    let output = Command::new(SERVER).arg("--root").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("--root needs a folder.") && stderr.contains("Usage:"));
}
