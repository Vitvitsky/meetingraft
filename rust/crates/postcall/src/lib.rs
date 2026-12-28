//! Локальная сборка post-call транскриптов и артефактов.

mod assemble;
pub mod cloud;
mod corrections;
mod dedup;
mod diff;
mod echo_merge;
mod edit_service;
mod edits;
mod jobs;
mod llm;
mod llm_http;
mod merge;
mod polish;
mod prompts;
mod speakers;
mod templates;
mod term_from_edit;

pub use assemble::assemble_final;
pub use corrections::{
    EMPTY_ANSWER, ParsedFixes, RawFix, RejectReport, fix_prompts, parse_fixes, resolve_fixes,
};
pub use dedup::{
    CONTROL_GAP_MS, CollapseError, CollapseReport, Collapsed, TwinPair, TwinScan, collapse_doubles,
    collapse_note, collapse_skipped_note, overlap_ms, scan_twins, word_count, word_overlap,
    word_similarity,
};
pub use diff::{DiffOp, DiffSpan, diff_words};
pub use echo_merge::remove_mic_echo;
pub use edit_service::{EditOutcome, occurrences_to_edit, plan_edit};
pub use edits::reattach_edits;
pub use jobs::{
    InlineSpawner, JobHandle, NeverSpawner, RebuildJobs, RebuildProgress, RebuildState, Spawner,
    ThreadSpawner,
};
pub use llm::{LlmClient, LlmError, NullLlmClient};
pub use llm_http::{OllamaNativeClient, OpenAiCompatLlmClient};
pub use local_http::validate as validate_local_model_url;
pub use merge::{merge_channels, render_segments};
pub use polish::{
    DEFAULT_BATCH_SIZE, PolishReport, format_batch, parse_polished, polish_prompts, polish_segments,
};
pub use prompts::{brief_prompts, follow_up_prompts};
pub use speakers::{SpeakerStat, speaker_stats};
pub use templates::{make_artifact, render_brief, render_follow_up};
pub use term_from_edit::{promotable_term, term_from_edit};
