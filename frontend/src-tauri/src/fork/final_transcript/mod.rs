//! FORK: two-pass transcription (decisions TR-1 to TR-9).
//!
//! While a meeting is recorded the transcript comes from a fast model. When
//! the recording ends it is written again from the saved audio with the model
//! chosen in Settings, and only then is the meeting summarised. The quick
//! transcript is kept beside the audio with a record of what changed.

pub mod commands;
pub mod compare;
pub mod discard;
pub mod live_model;
pub mod service;
pub mod settings;
pub mod store;
