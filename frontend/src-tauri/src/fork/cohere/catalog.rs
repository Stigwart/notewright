//! The Cohere model files Notewright can download (decision CT-8). Each is
//! pinned to one revision of its Hugging Face repository, with its exact size
//! and SHA-256.

pub struct Spec {
    pub name: &'static str,
    pub filename: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

pub const NANO: &str = "cohere-transcribe-2.0-nano";
pub const FULL: &str = "cohere-transcribe-2.0";
pub const COMPACT: &str = "cohere-transcribe-2.0-compact";

pub const SPECS: &[Spec] = &[
    Spec {
        name: NANO,
        filename: "cohere-transcribe-2.0-nano-Q8_0.gguf",
        url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q8_0.gguf",
        bytes: 527_797_280,
        sha256: "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89",
    },
    Spec {
        name: FULL,
        filename: "cohere-transcribe-2.0-Q8_0.gguf",
        url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q8_0.gguf",
        bytes: 2_352_361_856,
        sha256: "5541edf296d1c2eac72aa299d653ad750dc1161c8986e1a3df560c3f1507d9ca",
    },
    Spec {
        name: COMPACT,
        filename: "cohere-transcribe-2.0-Q5_K_M.gguf",
        url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q5_K_M.gguf",
        bytes: 1_660_023_168,
        sha256: "dc4636fdfaee6f073eedc9f596277571b0d8ae978d5cb350aea1b68f9b1d6c72",
    },
];

pub fn find(name: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|spec| spec.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_is_pinned_to_a_revision_with_a_full_checksum() {
        for spec in SPECS {
            assert!(spec
                .url
                .starts_with("https://huggingface.co/handy-computer/"));
            assert!(spec.url.ends_with(spec.filename), "{}", spec.name);
            let revision = spec.url.split("/resolve/").nth(1).unwrap();
            let revision = revision.split('/').next().unwrap();
            assert_eq!(revision.len(), 40, "{} is not pinned", spec.name);
            assert_eq!(spec.sha256.len(), 64);
            assert!(spec.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(spec.bytes > 100_000_000);
        }
        assert!(find(NANO).is_some() && find(FULL).is_some() && find(COMPACT).is_some());
        assert!(find("large-v3-turbo").is_none());
    }
}
