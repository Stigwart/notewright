//! The five models offered in Settings (decision CT-8), in the order shown.

use serde::Serialize;

use crate::fork::cohere;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    /// Light enough to run all through a meeting.
    Small,
    /// Most accurate; meant for the pass after the meeting.
    Large,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Entry {
    /// `transcript_settings.provider`.
    pub provider: &'static str,
    /// `transcript_settings.model`.
    pub model: &'static str,
    pub label: &'static str,
    pub group: Group,
    pub download_mb: u32,
    /// Memory the model uses while it runs, in GB.
    pub uses_gb: f32,
    /// The smallest Mac memory it is recommended on, in GB.
    pub min_ram_gb: u32,
    pub blurb: &'static str,
}

pub const WHISPER: &str = "localWhisper";
pub const PARAKEET: &str = "parakeet";

pub const ENTRIES: &[Entry] = &[
    Entry {
        provider: cohere::PROVIDER,
        model: cohere::catalog::NANO,
        label: "Cohere Transcribe 2.0 Nano",
        group: Group::Small,
        download_mb: 503,
        uses_gb: 1.0,
        min_ram_gb: 8,
        blurb: "Fastest, and more accurate than Parakeet. 14 languages. Uses the graphics chip.",
    },
    Entry {
        provider: PARAKEET,
        model: crate::config::DEFAULT_PARAKEET_MODEL,
        label: "Parakeet v3",
        group: Group::Small,
        download_mb: 640,
        uses_gb: 1.5,
        min_ram_gb: 8,
        blurb: "Runs on the processor only, leaving the graphics chip free. 25 European languages.",
    },
    Entry {
        provider: cohere::PROVIDER,
        model: cohere::catalog::FULL,
        label: "Cohere Transcribe 2.0",
        group: Group::Large,
        download_mb: 2243,
        uses_gb: 3.0,
        min_ram_gb: 16,
        blurb: "Most accurate. 14 languages. Is not given your vocabulary list while transcribing.",
    },
    Entry {
        provider: cohere::PROVIDER,
        model: cohere::catalog::COMPACT,
        label: "Cohere Transcribe 2.0 Compact",
        group: Group::Large,
        download_mb: 1583,
        uses_gb: 2.0,
        min_ram_gb: 8,
        blurb: "Cohere 2.0 in a smaller file, for Macs with 8 GB of memory.",
    },
    Entry {
        provider: WHISPER,
        model: crate::config::DEFAULT_WHISPER_MODEL,
        label: "Whisper Large v3 Turbo",
        group: Group::Large,
        download_mb: 1549,
        uses_gb: 2.0,
        min_ram_gb: 8,
        blurb: "99 languages, and uses your vocabulary list to spell names.",
    },
];

pub fn find(provider: &str, model: &str) -> Option<&'static Entry> {
    ENTRIES
        .iter()
        .find(|entry| entry.provider == provider && entry.model == model)
}

/// Decision CT-10: Nano during the meeting; after it Cohere 2.0 on a Mac with
/// 16 GB or more, the compact file below that.
pub fn recommended(ram_gb: f64) -> (&'static Entry, &'static Entry) {
    let live = find(cohere::PROVIDER, cohere::catalog::NANO).expect("in the catalog");
    let after = if ram_gb >= 15.5 {
        cohere::catalog::FULL
    } else {
        cohere::catalog::COMPACT
    };
    (live, find(cohere::PROVIDER, after).expect("in the catalog"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_models_two_small_three_large() {
        assert_eq!(ENTRIES.len(), 5);
        let small = ENTRIES.iter().filter(|e| e.group == Group::Small).count();
        assert_eq!(small, 2);
        for entry in ENTRIES {
            assert!(find(entry.provider, entry.model).is_some());
            if entry.provider == cohere::PROVIDER {
                let spec = cohere::catalog::find(entry.model).expect("a Cohere file");
                assert_eq!((spec.bytes / 1_048_576) as u32, entry.download_mb);
            }
        }
        assert!(find(WHISPER, "small").is_none());
        assert!(find(PARAKEET, "parakeet-tdt-0.6b-v2-int8").is_none());
    }

    #[test]
    fn the_recommendation_follows_the_macs_memory() {
        // A "16 GB" Mac reports 16.0; an "8 GB" one 8.0.
        let (live, after) = recommended(16.0);
        assert_eq!(live.model, cohere::catalog::NANO);
        assert_eq!(after.model, cohere::catalog::FULL);
        assert_eq!(recommended(64.0).1.model, cohere::catalog::FULL);
        let (live, after) = recommended(8.0);
        assert_eq!(live.model, cohere::catalog::NANO);
        assert_eq!(after.model, cohere::catalog::COMPACT);
        assert!(after.min_ram_gb <= 8);
    }
}
