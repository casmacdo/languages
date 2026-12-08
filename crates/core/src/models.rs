use crate::fsrs::{BehavioralFlags, CardState, ErrorSeverity, FsrsGrade};
use crate::taxonomy::ErrorCategory;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Deterministic immutable clip ID: blake3 hex of `{episode_guid}|{start_ms}|{end_ms}`.
pub fn clip_id(episode_guid: &str, start_ms: u64, end_ms: u64) -> String {
    let input = format!("{episode_guid}|{start_ms}|{end_ms}");
    blake3::hash(input.as_bytes()).to_hex().to_string()
}

pub fn clip_r2_key(clip_id: &str) -> String {
    format!("clips/{clip_id}.opus")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemType {
    Word,
    Chunk,
    Grammar,
}

impl ItemType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Word => "word",
            Self::Chunk => "chunk",
            Self::Grammar => "grammar",
        }
    }
}

impl fmt::Display for ItemType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ItemType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "word" => Ok(Self::Word),
            "chunk" => Ok(Self::Chunk),
            "grammar" => Ok(Self::Grammar),
            _ => Err(format!("invalid item type: {s}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Register {
    Formal,
    Neutral,
    Spoken,
    Quebec,
}

impl Register {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Formal => "formal",
            Self::Neutral => "neutral",
            Self::Spoken => "spoken",
            Self::Quebec => "quebec",
        }
    }
}

impl fmt::Display for Register {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Register {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "formal" => Ok(Self::Formal),
            "neutral" => Ok(Self::Neutral),
            "spoken" => Ok(Self::Spoken),
            "quebec" => Ok(Self::Quebec),
            _ => Err(format!("invalid register: {s}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CefrBand {
    A1,
    A2,
    B1,
    B2,
    C1,
}

impl CefrBand {
    pub const ALL: &'static [CefrBand] = &[Self::A1, Self::A2, Self::B1, Self::B2, Self::C1];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::A1 => "A1",
            Self::A2 => "A2",
            Self::B1 => "B1",
            Self::B2 => "B2",
            Self::C1 => "C1",
        }
    }

    pub const fn prev(self) -> Option<Self> {
        match self {
            Self::A1 => None,
            Self::A2 => Some(Self::A1),
            Self::B1 => Some(Self::A2),
            Self::B2 => Some(Self::B1),
            Self::C1 => Some(Self::B2),
        }
    }
}

impl fmt::Display for CefrBand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CefrBand {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "A1" => Ok(Self::A1),
            "A2" => Ok(Self::A2),
            "B1" => Ok(Self::B1),
            "B2" => Ok(Self::B2),
            "C1" => Ok(Self::C1),
            _ => Err(format!("invalid cefr_band: {s}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Modality {
    Reading,
    Listening,
    Production,
}

impl Modality {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reading => "reading",
            Self::Listening => "listening",
            Self::Production => "production",
        }
    }
}

impl fmt::Display for Modality {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Modality {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "reading" => Ok(Self::Reading),
            "listening" => Ok(Self::Listening),
            "production" => Ok(Self::Production),
            _ => Err(format!("invalid modality: {s}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Active,
    Completed,
    Abandoned,
}

impl SessionStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Abandoned => "abandoned",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    #[serde(rename = "type")]
    pub item_type: ItemType,
    pub french: String,
    pub lemma_key: String,
    pub spoken_form: Option<String>,
    pub english: String,
    pub register: Register,
    pub cefr_band: CefrBand,
    pub grammar_cluster: Option<String>,
    pub frequency_rank: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserProgress {
    pub item_id: String,
    pub modality: Modality,
    pub stability: f64,
    pub difficulty: f64,
    pub reps: u32,
    pub lapses: u32,
    pub state: CardState,
    pub last_review_at: Option<DateTime<Utc>>,
    pub next_review_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    pub focus: Option<String>,
    pub target_minutes: u32,
    pub summary: Option<String>,
    pub status: SessionStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TurnLog {
    pub id: String,
    pub session_id: String,
    pub item_id: String,
    pub modality: Modality,
    pub recalled: bool,
    pub needed_hint: bool,
    pub primed_in_prompt: bool,
    pub error_severity: ErrorSeverity,
    pub computed_grade: u8,
    pub elapsed_days: f64,
    pub context_snippet: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorLogEntry {
    pub id: String,
    pub session_id: Option<String>,
    pub category: ErrorCategory,
    pub prompt: String,
    pub user_answer: String,
    pub correction: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LearnerProfile {
    pub target_dialect: String,
    pub cefr_estimate: CefrBand,
    pub topics: Vec<String>,
    pub daily_minutes: u32,
    pub fsrs_weights_json: Option<String>,
    pub desired_retention: f64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodcastFeed {
    pub id: String,
    pub name: String,
    pub rss_url: String,
    pub dialect: String,
    pub enabled: bool,
    pub last_polled_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaSource {
    pub id: String,
    pub feed_id: Option<String>,
    pub guid: String,
    pub title: String,
    pub published_at: Option<DateTime<Utc>>,
    pub dialect: String,
    pub source_url: Option<String>,
    pub ingested_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaClip {
    pub id: String,
    pub source_id: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub r2_audio_key: String,
    pub byte_size: u64,
    pub transcript: String,
    pub word_timestamps_json: String,
    pub wpm: f64,
    pub play_count: u32,
    pub last_played_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipItemLink {
    pub clip_id: String,
    pub item_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyPlanRecord {
    pub plan_date: String,
    pub plan_json: String,
    pub generated_at: DateTime<Utc>,
}

// --- ML Sidecar JSON Contract ---

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisResult {
    pub language: String,
    pub duration_ms: u64,
    pub segments: Vec<AnalyzedSegment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalyzedSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub wpm: f64,
    pub words: Vec<WordTimestamp>,
    pub tokens: Vec<AnalyzedToken>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordTimestamp {
    pub word: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalyzedToken {
    pub text: String,
    pub lemma: String,
    pub pos: String,
}

// --- MCP & API DTOs ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnOutcomeInput {
    pub item_id: String,
    pub modality: Modality,
    pub recalled: bool,
    #[serde(default)]
    pub needed_hint: bool,
    #[serde(default)]
    pub primed_in_prompt: bool,
    #[serde(default = "default_error_severity")]
    pub error_severity: ErrorSeverity,
    #[serde(default)]
    pub fast_fluent: bool,
    pub context_snippet: Option<String>,
}

fn default_error_severity() -> ErrorSeverity {
    ErrorSeverity::None
}

impl TurnOutcomeInput {
    pub fn behavioral_flags(&self) -> BehavioralFlags {
        BehavioralFlags {
            recalled: self.recalled,
            needed_hint: self.needed_hint,
            primed_in_prompt: self.primed_in_prompt,
            error_severity: self.error_severity,
            fast_fluent: self.fast_fluent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MistakeInput {
    pub category: ErrorCategory,
    pub prompt: String,
    pub user_answer: String,
    pub correction: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogTurnRequest {
    pub session_id: String,
    pub outcomes: Vec<TurnOutcomeInput>,
    #[serde(default)]
    pub mistakes: Vec<MistakeInput>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogTurnItemUpdate {
    pub item_id: String,
    pub modality: Modality,
    pub computed_grade: u8,
    pub state: CardState,
    pub stability: f64,
    pub difficulty: f64,
    pub interval_days: f64,
    pub next_review_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LogTurnResponse {
    pub session_id: String,
    pub updates: Vec<LogTurnItemUpdate>,
    pub mistakes_logged: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerOutcomeResult {
    Clean,
    HintOrReplay,
    Missed,
}

impl PlayerOutcomeResult {
    pub fn to_behavioral_flags(self) -> BehavioralFlags {
        match self {
            Self::Clean => BehavioralFlags {
                recalled: true,
                needed_hint: false,
                primed_in_prompt: false,
                error_severity: ErrorSeverity::None,
                fast_fluent: false,
            },
            Self::HintOrReplay => BehavioralFlags {
                recalled: true,
                needed_hint: true,
                primed_in_prompt: false,
                error_severity: ErrorSeverity::None,
                fast_fluent: false,
            },
            Self::Missed => BehavioralFlags {
                recalled: false,
                needed_hint: false,
                primed_in_prompt: false,
                error_severity: ErrorSeverity::Major,
                fast_fluent: false,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerOutcomeRequest {
    pub clip_id: String,
    pub result: PlayerOutcomeResult,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerOutcomeResponse {
    pub clip_id: String,
    pub play_count: u32,
    pub computed_grade: FsrsGrade,
    pub updated_items: Vec<LogTurnItemUpdate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerTargetItem {
    pub id: String,
    pub french: String,
    pub spoken_form: Option<String>,
    pub english: String,
    pub cefr_band: CefrBand,
    pub register: Register,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerDailyClip {
    pub clip_id: String,
    pub source_title: String,
    pub dialect: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub transcript: String,
    pub word_timestamps: Vec<WordTimestamp>,
    pub wpm: f64,
    pub play_count: u32,
    pub audio_url: String,
    pub target_items: Vec<PlayerTargetItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerDailyResponse {
    pub plan_date: String,
    pub target_dialect: String,
    pub clips: Vec<PlayerDailyClip>,
}

// --- Ingest API DTOs ---

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IngestStateResponse {
    pub profile: Option<LearnerProfile>,
    pub podcast_feeds: Vec<PodcastFeed>,
    pub known_guids: Vec<String>,
    pub items: Vec<Item>,
    pub user_progress: Vec<UserProgress>,
    pub recent_error_log: Vec<ErrorLogEntry>,
    pub turn_logs: Vec<TurnLog>,
    pub media_sources: Vec<MediaSource>,
    pub media_clips: Vec<MediaClip>,
    pub clip_items: Vec<ClipItemLink>,
    pub total_r2_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IngestClipInput {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub r2_audio_key: String,
    pub byte_size: u64,
    pub transcript: String,
    pub word_timestamps_json: String,
    pub wpm: f64,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IngestEpisodeRequest {
    pub source: MediaSource,
    pub clips: Vec<IngestClipInput>,
    pub clip_items: Vec<ClipItemLink>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IngestEpisodeResponse {
    pub source_id: String,
    pub clips_upserted: usize,
    pub links_upserted: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeedPayload {
    pub profile: LearnerProfile,
    pub items: Vec<Item>,
    pub feeds: Vec<PodcastFeed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeedResponse {
    pub items_upserted: usize,
    pub feeds_upserted: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyPlanPutRequest {
    pub plan_date: String,
    pub plan_json: String,
    pub generated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FsrsWeightsPutRequest {
    pub weights: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PruneRequest {
    pub clip_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PruneResponse {
    pub deleted_count: usize,
    pub freed_bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_id_is_deterministic_blake3_hex() {
        let a = clip_id("ep-123", 4200, 11400);
        let b = clip_id("ep-123", 4200, 11400);
        let c = clip_id("ep-123", 4200, 11401);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|ch| ch.is_ascii_hexdigit()));
        assert_eq!(clip_r2_key(&a), format!("clips/{a}.opus"));
    }

    #[test]
    fn analysis_result_json_contract_roundtrips() {
        let raw = r#"{
            "language": "fr",
            "duration_ms": 12000,
            "segments": [
                {
                    "start_ms": 1000,
                    "end_ms": 6200,
                    "text": "Ça fait que le marché monte.",
                    "wpm": 135.4,
                    "words": [
                        {"word": "Ça", "start_ms": 1000, "end_ms": 1200}
                    ],
                    "tokens": [
                        {"text": "marché", "lemma": "marché", "pos": "NOUN"}
                    ]
                }
            ]
        }"#;
        let parsed: AnalysisResult = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.language, "fr");
        assert_eq!(parsed.segments.len(), 1);
        assert_eq!(parsed.segments[0].tokens[0].lemma, "marché");
    }
}
