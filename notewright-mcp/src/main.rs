//! FORK: F13 - `notewright-mcp`, a read-only MCP server over Notewright's
//! meetings folder, spoken over stdio.
//!
//! ```text
//! notewright-mcp --data-dir <app data folder> [--root <meetings folder>]
//! ```
//!
//! stdout carries only MCP protocol messages; diagnostics go to stderr and
//! never contain meeting content. Nothing is written, nothing goes over the
//! network, and the app's database is never opened.

mod paths;
mod search;
mod store;
mod tools;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use rmcp::{transport::stdio, ServiceExt};

const USAGE: &str = "Usage: notewright-mcp --data-dir <app data folder> [--root <meetings folder>]";

#[derive(Debug, PartialEq, Eq)]
struct Args {
    data_dir: PathBuf,
    root: Option<PathBuf>,
}

/// `Ok(None)` means `--help` was asked for.
fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Option<Args>, String> {
    let mut data_dir = None;
    let mut root = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let slot = match arg.to_str() {
            Some("--data-dir") => &mut data_dir,
            Some("--root") => &mut root,
            Some("--help") | Some("-h") => return Ok(None),
            _ => return Err(format!("Unknown argument {:?}.", arg)),
        };
        match args.next() {
            Some(value) if !value.is_empty() => *slot = Some(PathBuf::from(value)),
            _ => return Err(format!("{} needs a folder.", arg.to_string_lossy())),
        }
    }
    let data_dir = data_dir.ok_or_else(|| "--data-dir is required.".to_string())?;
    Ok(Some(Args { data_dir, root }))
}

/// The one line printed for a panic: where it happened, never its message,
/// which could quote meeting text.
fn panic_line(location: Option<&std::panic::Location<'_>>) -> String {
    match location {
        Some(at) => format!(
            "notewright-mcp: internal error at {}:{}",
            at.file(),
            at.line()
        ),
        None => "notewright-mcp: internal error".to_string(),
    }
}

fn main() -> ExitCode {
    std::panic::set_hook(Box::new(|info| {
        eprintln!("{}", panic_line(info.location()))
    }));
    let args = match parse_args(std::env::args_os().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => {
            eprintln!("{}", USAGE);
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("notewright-mcp: {}\n{}", message, USAGE);
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("notewright-mcp: could not start: {}", e);
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(serve(args))
}

/// Serves until the client closes stdin. The meetings folder is first read
/// on the first tool call, so start-up is immediate.
async fn serve(args: Args) -> ExitCode {
    let resolver = paths::RootResolver::new(args.data_dir, args.root);
    let server = tools::Notewright::new(store::Store::new(resolver));
    let running = match server.serve(stdio()).await {
        Ok(running) => running,
        Err(e) => {
            eprintln!("notewright-mcp: the client did not start a session: {}", e);
            return ExitCode::FAILURE;
        }
    };
    match running.waiting().await {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("notewright-mcp: the session ended with an error: {}", e);
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<Args>, String> {
        parse_args(args.iter().map(OsString::from))
    }

    #[test]
    fn arguments_are_read() {
        assert_eq!(
            parse(&["--data-dir", "/data dir", "--root", "/Meetings copy"]),
            Ok(Some(Args {
                data_dir: PathBuf::from("/data dir"),
                root: Some(PathBuf::from("/Meetings copy")),
            }))
        );
        assert_eq!(
            parse(&["--data-dir", "/d"]),
            Ok(Some(Args {
                data_dir: PathBuf::from("/d"),
                root: None,
            }))
        );
        assert_eq!(parse(&["--help"]), Ok(None));
    }

    #[test]
    fn a_panic_is_reported_by_place_only() {
        let at = std::panic::Location::caller();
        assert_eq!(
            panic_line(Some(at)),
            format!(
                "notewright-mcp: internal error at {}:{}",
                at.file(),
                at.line()
            )
        );
        assert_eq!(panic_line(None), "notewright-mcp: internal error");
    }

    #[test]
    fn bad_arguments_are_explained() {
        assert_eq!(parse(&[]), Err("--data-dir is required.".to_string()));
        assert_eq!(
            parse(&["--root", "/m"]),
            Err("--data-dir is required.".to_string())
        );
        assert_eq!(
            parse(&["--data-dir"]),
            Err("--data-dir needs a folder.".to_string())
        );
        assert_eq!(
            parse(&["--data-dir", ""]),
            Err("--data-dir needs a folder.".to_string())
        );
        assert_eq!(
            parse(&["--verbose"]),
            Err("Unknown argument \"--verbose\".".to_string())
        );
    }
}
