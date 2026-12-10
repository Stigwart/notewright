//! FORK: CT-3 - speech-to-text helper. One process holds one model.
//!
//!     notewright-transcribe --model <file.gguf>
//!     notewright-transcribe --speakers <segmentation.onnx> <embedding.onnx>
//!
//! It answers on standard output, one JSON object per line. First
//! `{"ready":true,...}` (or `{"ready":false,"error":...}` and exit code 1).
//! Then, for every request on standard input - a JSON line
//! `{"id":1,"samples":16000,"language":"en"}` followed by that many
//! little-endian 32-bit float samples (16 kHz, one channel) - one line
//! `{"id":1,"text":"..."}` or `{"id":1,"error":"..."}`. It exits when standard
//! input closes, which is also how the app stops it.
//!
//! With `--speakers` (CT-4) the same requests are answered with who spoke
//! when: `{"id":1,"segments":[{"start":0.5,"end":3.2,"speaker":0},...]}`,
//! times in seconds, speakers numbered from 0 in no particular order.

use std::io::{self, BufRead, Read, Write};

use serde::{Deserialize, Serialize};
use transcribe_cpp::{Model, RunOptions, Session};

mod protocol;
mod speakers;
use protocol::{parse_args, samples_from_bytes, Mode, Request, MAX_SAMPLES};

#[derive(Serialize)]
struct Ready<'a> {
    ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    arch: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    backend: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    languages: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'a str>,
}

#[derive(Serialize, Deserialize)]
struct Reply {
    id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

fn send<T: Serialize>(out: &mut impl Write, value: &T) -> io::Result<()> {
    serde_json::to_writer(&mut *out, value)?;
    out.write_all(b"\n")?;
    out.flush()
}

fn transcribe(
    session: &mut Session,
    languages: &[String],
    request: &Request,
    samples: &[f32],
) -> Result<String, String> {
    // A language the model does not know is left for it to detect.
    let language = request
        .language
        .as_ref()
        .filter(|code| languages.iter().any(|known| known == *code))
        .cloned();
    let options = RunOptions {
        language,
        ..Default::default()
    };
    session
        .run(samples, &options)
        .map(|result| result.text.trim().to_string())
        .map_err(|e| e.to_string())
}

fn main() {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    let fail = |out: &mut io::StdoutLock, message: &str| -> ! {
        let _ = send(
            out,
            &Ready {
                ready: false,
                arch: None,
                backend: None,
                languages: None,
                error: Some(message),
            },
        );
        std::process::exit(1);
    };

    let model_path = match parse_args(std::env::args().skip(1)) {
        Ok(Mode::Transcribe(path)) => path,
        Ok(Mode::Speakers {
            segmentation,
            embedding,
        }) => {
            drop(out);
            std::process::exit(speakers::run(&segmentation, &embedding));
        }
        Err(message) => fail(&mut out, &message),
    };
    let model = match Model::load(&model_path) {
        Ok(model) => model,
        Err(e) => fail(&mut out, &format!("Could not load the model: {}", e)),
    };
    let languages = model
        .capabilities()
        .map(|caps| caps.languages)
        .unwrap_or_default();
    let mut session = match model.session() {
        Ok(session) => session,
        Err(e) => fail(&mut out, &format!("Could not start the model: {}", e)),
    };
    let (arch, backend) = (model.arch(), model.backend());
    if send(
        &mut out,
        &Ready {
            ready: true,
            arch: Some(&arch),
            backend: Some(&backend),
            languages: Some(&languages),
            error: None,
        },
    )
    .is_err()
    {
        return;
    }

    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut line = String::new();
    let mut bytes = Vec::new();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return, // the app closed the pipe
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        // A header that cannot be read leaves the stream out of step: stop.
        let request: Request = match serde_json::from_str(&line) {
            Ok(request) => request,
            Err(_) => std::process::exit(2),
        };
        if request.samples > MAX_SAMPLES {
            std::process::exit(2);
        }
        bytes.resize(request.samples * 4, 0);
        if input.read_exact(&mut bytes).is_err() {
            return;
        }
        let samples = samples_from_bytes(&bytes);
        let reply = match transcribe(&mut session, &languages, &request, &samples) {
            Ok(text) => Reply {
                id: request.id,
                text: Some(text),
                error: None,
            },
            Err(error) => Reply {
                id: request.id,
                text: None,
                error: Some(error),
            },
        };
        if send(&mut out, &reply).is_err() {
            return;
        }
    }
}
