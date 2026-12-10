//! FORK: CT-3 - Cohere Transcribe models. They run in the helper program
//! `notewright-transcribe` (transcribe.cpp), one process per loaded model, so
//! the live model and the after-meeting model can be loaded at the same time
//! and a fault in the engine cannot take a recording down with it.

pub mod batch;
pub mod catalog;
pub mod commands;
pub mod download;
pub mod engine;
pub mod helper;
pub mod provider;

/// `transcript_settings.provider` for these models.
pub const PROVIDER: &str = "cohere";
