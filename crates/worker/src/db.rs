use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use tutor_core::fsrs::{CardState, ErrorSeverity};
use tutor_core::models::{
    CefrBand, ClipItemLink, DailyPlanRecord, ErrorLogEntry, IngestClipInput, IngestStateResponse,
    Item, ItemType, LearnerProfile, MediaClip, MediaSource, Modality, PodcastFeed, Register,
    Session, SessionStatus, TurnLog, UserProgress,
};
use tutor_core::planner::PlannerInput;
use tutor_core::taxonomy::ErrorCategory;
use wasm_bindgen::JsValue;
use worker::{D1Database, D1PreparedStatement, Error, Result};

const BATCH_CHUNK_SIZE: usize = 45;

pub fn js_str(s: &str) -> JsValue {
    JsValue::from_str(s)
}

pub fn js_opt_str(s: Option<&str>) -> JsValue {
    match s {
        Some(v) => JsValue::from_str(v),
        None => JsValue::NULL,
    }
}

pub fn js_i64(n: i64) -> JsValue {
    JsValue::from_f64(n as f64)
}

pub fn js_u64(n: u64) -> JsValue {
    JsValue::from_f64(n as f64)
}

pub fn js_opt_i64(n: Option<i64>) -> JsValue {
    match n {
        Some(v) => JsValue::from_f64(v as f64),
        None => JsValue::NULL,
    }
}

pub fn js_f64(n: f64) -> JsValue {
    JsValue::from_f64(n)
}

pub fn js_bool(b: bool) -> JsValue {
    JsValue::from_f64(if b { 1.0 } else { 0.0 })
}

pub async fn run_batched(db: &D1Database, stmts: Vec<D1PreparedStatement>) -> Result<()> {
    for chunk in stmts.chunks(BATCH_CHUNK_SIZE) {
        if !chunk.is_empty() {
            db.batch(chunk.to_vec()).await?;
        }
    }
    Ok(())
}

pub fn parse_rfc3339(s: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| Error::RustError(format!("invalid timestamp '{s}': {e}")))
}

pub fn parse_opt_rfc3339(s: Option<String>) -> Result<Option<DateTime<Utc>>> {
    s.as_deref().map(parse_rfc3339).transpose()
}

// --- Row structs for D1 deserialization ---

#[derive(Deserialize)]
struct ItemRow {
    id: String,
    #[serde(rename = "type")]
    item_type: String,
    french: String,
    lemma_key: String,
    spoken_form: Option<String>,
    english: String,
    register: String,
    cefr_band: String,
    grammar_cluster: Option<String>,
    frequency_rank: Option<i64>,
}

impl TryFrom<ItemRow> for Item {
    type Error = Error;
    fn try_from(r: ItemRow) -> Result<Self> {
        Ok(Self {
            id: r.id,
            item_type: r.item_type.parse::<ItemType>().map_err(Error::RustError)?,
            french: r.french,
            lemma_key: r.lemma_key,
            spoken_form: r.spoken_form,
            english: r.english,
            register: r.register.parse::<Register>().map_err(Error::RustError)?,
            cefr_band: r.cefr_band.parse::<CefrBand>().map_err(Error::RustError)?,
            grammar_cluster: r.grammar_cluster,
            frequency_rank: r.frequency_rank,
        })
    }
}

#[derive(Deserialize)]
struct ProgressRow {
    item_id: String,
    modality: String,
    stability: f64,
    difficulty: f64,
    reps: u32,
    lapses: u32,
    state: String,
    last_review_at: Option<String>,
    next_review_at: Option<String>,
}

impl TryFrom<ProgressRow> for UserProgress {
    type Error = Error;
    fn try_from(r: ProgressRow) -> Result<Self> {
        Ok(Self {
            item_id: r.item_id,
            modality: r.modality.parse::<Modality>().map_err(Error::RustError)?,
            stability: r.stability,
            difficulty: r.difficulty,
            reps: r.reps,
            lapses: r.lapses,
            state: r.state.parse::<CardState>().map_err(Error::RustError)?,
            last_review_at: parse_opt_rfc3339(r.last_review_at)?,
            next_review_at: parse_opt_rfc3339(r.next_review_at)?,
        })
    }
}

#[derive(Deserialize)]
struct ProfileRow {
    target_dialect: String,
    cefr_estimate: String,
    topics_json: String,
    daily_minutes: u32,
    fsrs_weights_json: Option<String>,
    desired_retention: f64,
    updated_at: String,
}

impl TryFrom<ProfileRow> for LearnerProfile {
    type Error = Error;
    fn try_from(r: ProfileRow) -> Result<Self> {
        let topics: Vec<String> = serde_json::from_str(&r.topics_json).unwrap_or_default();
        Ok(Self {
            target_dialect: r.target_dialect,
            cefr_estimate: r
                .cefr_estimate
                .parse::<CefrBand>()
                .map_err(Error::RustError)?,
            topics,
            daily_minutes: r.daily_minutes,
            fsrs_weights_json: r.fsrs_weights_json,
            desired_retention: r.desired_retention,
            updated_at: parse_rfc3339(&r.updated_at)?,
        })
    }
}

#[derive(Deserialize)]
struct FeedRow {
    id: String,
    name: String,
    rss_url: String,
    dialect: String,
    enabled: i64,
    last_polled_at: Option<String>,
}

impl TryFrom<FeedRow> for PodcastFeed {
    type Error = Error;
    fn try_from(r: FeedRow) -> Result<Self> {
        Ok(Self {
            id: r.id,
            name: r.name,
            rss_url: r.rss_url,
            dialect: r.dialect,
            enabled: r.enabled != 0,
            last_polled_at: parse_opt_rfc3339(r.last_polled_at)?,
        })
    }
}

#[derive(Deserialize)]
struct SourceRow {
    id: String,
    feed_id: Option<String>,
    guid: String,
    title: String,
    published_at: Option<String>,
    dialect: String,
    source_url: Option<String>,
    ingested_at: String,
}

impl TryFrom<SourceRow> for MediaSource {
    type Error = Error;
    fn try_from(r: SourceRow) -> Result<Self> {
        Ok(Self {
            id: r.id,
            feed_id: r.feed_id,
            guid: r.guid,
            title: r.title,
            published_at: parse_opt_rfc3339(r.published_at)?,
            dialect: r.dialect,
            source_url: r.source_url,
            ingested_at: parse_rfc3339(&r.ingested_at)?,
        })
    }
}

#[derive(Deserialize)]
struct ClipRow {
    id: String,
    source_id: String,
    start_ms: u64,
    end_ms: u64,
    r2_audio_key: String,
    byte_size: u64,
    transcript: String,
    word_timestamps_json: String,
    wpm: f64,
    play_count: u32,
    last_played_at: Option<String>,
    created_at: String,
}

impl TryFrom<ClipRow> for MediaClip {
    type Error = Error;
    fn try_from(r: ClipRow) -> Result<Self> {
        Ok(Self {
            id: r.id,
            source_id: r.source_id,
            start_ms: r.start_ms,
            end_ms: r.end_ms,
            r2_audio_key: r.r2_audio_key,
            byte_size: r.byte_size,
            transcript: r.transcript,
            word_timestamps_json: r.word_timestamps_json,
            wpm: r.wpm,
            play_count: r.play_count,
            last_played_at: parse_opt_rfc3339(r.last_played_at)?,
            created_at: parse_rfc3339(&r.created_at)?,
        })
    }
}

#[derive(Deserialize)]
struct TurnLogRow {
    id: String,
    session_id: String,
    item_id: String,
    modality: String,
    recalled: i64,
    needed_hint: i64,
    primed_in_prompt: i64,
    error_severity: String,
    computed_grade: u8,
    elapsed_days: f64,
    context_snippet: Option<String>,
    created_at: String,
}

impl TryFrom<TurnLogRow> for TurnLog {
    type Error = Error;
    fn try_from(r: TurnLogRow) -> Result<Self> {
        Ok(Self {
            id: r.id,
            session_id: r.session_id,
            item_id: r.item_id,
            modality: r.modality.parse::<Modality>().map_err(Error::RustError)?,
            recalled: r.recalled != 0,
            needed_hint: r.needed_hint != 0,
            primed_in_prompt: r.primed_in_prompt != 0,
            error_severity: r
                .error_severity
                .parse::<ErrorSeverity>()
                .map_err(Error::RustError)?,
            computed_grade: r.computed_grade,
            elapsed_days: r.elapsed_days,
            context_snippet: r.context_snippet,
            created_at: parse_rfc3339(&r.created_at)?,
        })
    }
}

#[derive(Deserialize)]
struct ErrorLogRow {
    id: String,
    session_id: Option<String>,
    category: String,
    prompt: String,
    user_answer: String,
    correction: String,
    created_at: String,
}

impl TryFrom<ErrorLogRow> for ErrorLogEntry {
    type Error = Error;
    fn try_from(r: ErrorLogRow) -> Result<Self> {
        Ok(Self {
            id: r.id,
            session_id: r.session_id,
            category: r
                .category
                .parse::<ErrorCategory>()
                .map_err(Error::RustError)?,
            prompt: r.prompt,
            user_answer: r.user_answer,
            correction: r.correction,
            created_at: parse_rfc3339(&r.created_at)?,
        })
    }
}

#[derive(Deserialize)]
struct DailyPlanRow {
    plan_date: String,
    plan_json: String,
    generated_at: String,
}

#[derive(Deserialize)]
struct SessionRow {
    id: String,
    started_at: String,
    ended_at: Option<String>,
    focus: Option<String>,
    target_minutes: u32,
    summary: Option<String>,
    status: String,
}

#[derive(Deserialize)]
pub struct OAuthClientRow {
    pub redirect_uris_json: String,
    pub client_name: Option<String>,
}

#[derive(Deserialize)]
pub struct OAuthCodeRow {
    pub client_id: String,
    pub code_challenge: String,
    pub redirect_uri: String,
    pub scope: Option<String>,
    pub expires_at: String,
}

// --- Profile ---

pub fn default_profile(now: DateTime<Utc>) -> LearnerProfile {
    LearnerProfile {
        target_dialect: "fr-QC".to_string(),
        cefr_estimate: CefrBand::B1,
        topics: vec![
            "markets".to_string(),
            "finance".to_string(),
            "everyday conversation".to_string(),
        ],
        daily_minutes: 20,
        fsrs_weights_json: None,
        desired_retention: 0.90,
        updated_at: now,
    }
}

pub async fn get_profile(db: &D1Database) -> Result<Option<LearnerProfile>> {
    let row: Option<ProfileRow> = db
        .prepare(
            "SELECT target_dialect, cefr_estimate, topics_json, daily_minutes, \
             fsrs_weights_json, desired_retention, updated_at \
             FROM learner_profile WHERE id = 1",
        )
        .first(None)
        .await?;
    row.map(LearnerProfile::try_from).transpose()
}

pub async fn upsert_profile(db: &D1Database, profile: &LearnerProfile) -> Result<()> {
    let topics_json = serde_json::to_string(&profile.topics)
        .map_err(|e| Error::RustError(format!("serialize topics: {e}")))?;
    db.prepare(
        "INSERT INTO learner_profile \
         (id, target_dialect, cefr_estimate, topics_json, daily_minutes, fsrs_weights_json, desired_retention, updated_at) \
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT(id) DO UPDATE SET \
         target_dialect = excluded.target_dialect, \
         cefr_estimate = excluded.cefr_estimate, \
         topics_json = excluded.topics_json, \
         daily_minutes = excluded.daily_minutes, \
         fsrs_weights_json = COALESCE(excluded.fsrs_weights_json, learner_profile.fsrs_weights_json), \
         desired_retention = excluded.desired_retention, \
         updated_at = excluded.updated_at",
    )
    .bind(&[
        js_str(&profile.target_dialect),
        js_str(profile.cefr_estimate.as_str()),
        js_str(&topics_json),
        js_i64(profile.daily_minutes as i64),
        js_opt_str(profile.fsrs_weights_json.as_deref()),
        js_f64(profile.desired_retention),
        js_str(&profile.updated_at.to_rfc3339()),
    ])?
    .run()
    .await?;
    Ok(())
}

pub async fn update_fsrs_weights(
    db: &D1Database,
    weights_json: &str,
    now: DateTime<Utc>,
) -> Result<()> {
    if get_profile(db).await?.is_none() {
        let mut p = default_profile(now);
        p.fsrs_weights_json = Some(weights_json.to_string());
        return upsert_profile(db, &p).await;
    }
    db.prepare("UPDATE learner_profile SET fsrs_weights_json = ?1, updated_at = ?2 WHERE id = 1")
        .bind(&[js_str(weights_json), js_str(&now.to_rfc3339())])?
        .run()
        .await?;
    Ok(())
}

// --- Daily plans ---

pub async fn get_daily_plan_record(
    db: &D1Database,
    plan_date: &str,
) -> Result<Option<DailyPlanRecord>> {
    let row: Option<DailyPlanRow> = db
        .prepare("SELECT plan_date, plan_json, generated_at FROM daily_plans WHERE plan_date = ?1")
        .bind(&[js_str(plan_date)])?
        .first(None)
        .await?;
    row.map(|r| {
        Ok(DailyPlanRecord {
            plan_date: r.plan_date,
            plan_json: r.plan_json,
            generated_at: parse_rfc3339(&r.generated_at)?,
        })
    })
    .transpose()
}

pub async fn upsert_daily_plan(
    db: &D1Database,
    plan_date: &str,
    plan_json: &str,
    generated_at: DateTime<Utc>,
) -> Result<()> {
    db.prepare(
        "INSERT INTO daily_plans (plan_date, plan_json, generated_at) \
         VALUES (?1, ?2, ?3) \
         ON CONFLICT(plan_date) DO UPDATE SET \
         plan_json = excluded.plan_json, \
         generated_at = excluded.generated_at",
    )
    .bind(&[
        js_str(plan_date),
        js_str(plan_json),
        js_str(&generated_at.to_rfc3339()),
    ])?
    .run()
    .await?;
    Ok(())
}

// --- Progress & Sessions ---

pub async fn get_progress(
    db: &D1Database,
    item_id: &str,
    modality: Modality,
) -> Result<Option<UserProgress>> {
    let row: Option<ProgressRow> = db
        .prepare(
            "SELECT item_id, modality, stability, difficulty, reps, lapses, state, \
             last_review_at, next_review_at \
             FROM user_progress WHERE item_id = ?1 AND modality = ?2",
        )
        .bind(&[js_str(item_id), js_str(modality.as_str())])?
        .first(None)
        .await?;
    row.map(UserProgress::try_from).transpose()
}

pub fn prepare_upsert_progress(db: &D1Database, p: &UserProgress) -> Result<D1PreparedStatement> {
    db.prepare(
        "INSERT INTO user_progress \
         (item_id, modality, stability, difficulty, reps, lapses, state, last_review_at, next_review_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
         ON CONFLICT(item_id, modality) DO UPDATE SET \
         stability = excluded.stability, \
         difficulty = excluded.difficulty, \
         reps = excluded.reps, \
         lapses = excluded.lapses, \
         state = excluded.state, \
         last_review_at = excluded.last_review_at, \
         next_review_at = excluded.next_review_at",
    )
    .bind(&[
        js_str(&p.item_id),
        js_str(p.modality.as_str()),
        js_f64(p.stability),
        js_f64(p.difficulty),
        js_i64(p.reps as i64),
        js_i64(p.lapses as i64),
        js_str(p.state.as_str()),
        js_opt_str(p.last_review_at.map(|d| d.to_rfc3339()).as_deref()),
        js_opt_str(p.next_review_at.map(|d| d.to_rfc3339()).as_deref()),
    ])
}

pub fn prepare_insert_turn_log(db: &D1Database, t: &TurnLog) -> Result<D1PreparedStatement> {
    db.prepare(
        "INSERT INTO turn_logs \
         (id, session_id, item_id, modality, recalled, needed_hint, primed_in_prompt, \
          error_severity, computed_grade, elapsed_days, context_snippet, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
    )
    .bind(&[
        js_str(&t.id),
        js_str(&t.session_id),
        js_str(&t.item_id),
        js_str(t.modality.as_str()),
        js_bool(t.recalled),
        js_bool(t.needed_hint),
        js_bool(t.primed_in_prompt),
        js_str(t.error_severity.as_str()),
        js_i64(t.computed_grade as i64),
        js_f64(t.elapsed_days),
        js_opt_str(t.context_snippet.as_deref()),
        js_str(&t.created_at.to_rfc3339()),
    ])
}

pub fn prepare_insert_error_log(db: &D1Database, e: &ErrorLogEntry) -> Result<D1PreparedStatement> {
    db.prepare(
        "INSERT INTO error_log \
         (id, session_id, category, prompt, user_answer, correction, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&[
        js_str(&e.id),
        js_opt_str(e.session_id.as_deref()),
        js_str(e.category.as_str()),
        js_str(&e.prompt),
        js_str(&e.user_answer),
        js_str(&e.correction),
        js_str(&e.created_at.to_rfc3339()),
    ])
}

pub async fn insert_session(db: &D1Database, s: &Session) -> Result<()> {
    db.prepare(
        "INSERT INTO sessions (id, started_at, ended_at, focus, target_minutes, summary, status) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&[
        js_str(&s.id),
        js_str(&s.started_at.to_rfc3339()),
        js_opt_str(s.ended_at.map(|d| d.to_rfc3339()).as_deref()),
        js_opt_str(s.focus.as_deref()),
        js_i64(s.target_minutes as i64),
        js_opt_str(s.summary.as_deref()),
        js_str(s.status.as_str()),
    ])?
    .run()
    .await?;
    Ok(())
}

pub async fn ensure_player_session(db: &D1Database, now: DateTime<Utc>) -> Result<String> {
    let session_id = format!("player_{}", now.format("%Y-%m-%d"));
    db.prepare(
        "INSERT OR IGNORE INTO sessions \
         (id, started_at, focus, target_minutes, status) \
         VALUES (?1, ?2, 'shadowing_player', 10, 'completed')",
    )
    .bind(&[js_str(&session_id), js_str(&now.to_rfc3339())])?
    .run()
    .await?;
    Ok(session_id)
}

pub async fn get_session(db: &D1Database, session_id: &str) -> Result<Option<Session>> {
    let row: Option<SessionRow> = db
        .prepare(
            "SELECT id, started_at, ended_at, focus, target_minutes, summary, status \
             FROM sessions WHERE id = ?1",
        )
        .bind(&[js_str(session_id)])?
        .first(None)
        .await?;
    row.map(|r| {
        let status = match r.status.as_str() {
            "active" => SessionStatus::Active,
            "completed" => SessionStatus::Completed,
            "abandoned" => SessionStatus::Abandoned,
            other => return Err(Error::RustError(format!("invalid session status: {other}"))),
        };
        Ok(Session {
            id: r.id,
            started_at: parse_rfc3339(&r.started_at)?,
            ended_at: parse_opt_rfc3339(r.ended_at)?,
            focus: r.focus,
            target_minutes: r.target_minutes,
            summary: r.summary,
            status,
        })
    })
    .transpose()
}

pub async fn complete_session(
    db: &D1Database,
    session_id: &str,
    summary: Option<&str>,
    now: DateTime<Utc>,
) -> Result<()> {
    db.prepare(
        "UPDATE sessions SET status = 'completed', ended_at = ?1, \
         summary = COALESCE(?2, summary) WHERE id = ?3",
    )
    .bind(&[
        js_str(&now.to_rfc3339()),
        js_opt_str(summary),
        js_str(session_id),
    ])?
    .run()
    .await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct GradeCountRow {
    pub computed_grade: u8,
    pub cnt: u32,
}

pub async fn session_recap_counts(
    db: &D1Database,
    session_id: &str,
) -> Result<(Vec<GradeCountRow>, u32)> {
    let grades: Vec<GradeCountRow> = db
        .prepare(
            "SELECT computed_grade, COUNT(*) AS cnt FROM turn_logs \
             WHERE session_id = ?1 GROUP BY computed_grade",
        )
        .bind(&[js_str(session_id)])?
        .all()
        .await?
        .results()?;
    let mistakes: Option<u32> = db
        .prepare("SELECT COUNT(*) AS cnt FROM error_log WHERE session_id = ?1")
        .bind(&[js_str(session_id)])?
        .first(Some("cnt"))
        .await?;
    Ok((grades, mistakes.unwrap_or(0)))
}

// --- Feeds ---

pub async fn list_feeds(db: &D1Database) -> Result<Vec<PodcastFeed>> {
    let rows: Vec<FeedRow> = db
        .prepare(
            "SELECT id, name, rss_url, dialect, enabled, last_polled_at \
             FROM podcast_feeds ORDER BY name ASC",
        )
        .all()
        .await?
        .results()?;
    rows.into_iter().map(PodcastFeed::try_from).collect()
}

pub async fn upsert_feed(db: &D1Database, feed: &PodcastFeed) -> Result<()> {
    db.prepare(
        "INSERT INTO podcast_feeds (id, name, rss_url, dialect, enabled, last_polled_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
         ON CONFLICT(id) DO UPDATE SET \
         name = excluded.name, \
         rss_url = excluded.rss_url, \
         dialect = excluded.dialect",
    )
    .bind(&[
        js_str(&feed.id),
        js_str(&feed.name),
        js_str(&feed.rss_url),
        js_str(&feed.dialect),
        js_bool(feed.enabled),
        js_opt_str(feed.last_polled_at.map(|d| d.to_rfc3339()).as_deref()),
    ])?
    .run()
    .await?;
    Ok(())
}

pub async fn set_feed_enabled(db: &D1Database, feed_id: &str, enabled: bool) -> Result<bool> {
    let res = db
        .prepare("UPDATE podcast_feeds SET enabled = ?1 WHERE id = ?2")
        .bind(&[js_bool(enabled), js_str(feed_id)])?
        .run()
        .await?;
    let changed = res.meta()?.and_then(|m| m.changes).unwrap_or(0);
    Ok(changed > 0)
}

// --- Items & Clips ---

pub async fn upsert_items(db: &D1Database, items: &[Item]) -> Result<()> {
    let mut stmts = Vec::with_capacity(items.len());
    for item in items {
        let stmt = db
            .prepare(
                "INSERT INTO items \
                 (id, type, french, lemma_key, spoken_form, english, register, cefr_band, grammar_cluster, frequency_rank) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) \
                 ON CONFLICT(id) DO UPDATE SET \
                 type = excluded.type, \
                 french = excluded.french, \
                 lemma_key = excluded.lemma_key, \
                 spoken_form = excluded.spoken_form, \
                 english = excluded.english, \
                 register = excluded.register, \
                 cefr_band = excluded.cefr_band, \
                 grammar_cluster = excluded.grammar_cluster, \
                 frequency_rank = excluded.frequency_rank",
            )
            .bind(&[
                js_str(&item.id),
                js_str(item.item_type.as_str()),
                js_str(&item.french),
                js_str(&item.lemma_key),
                js_opt_str(item.spoken_form.as_deref()),
                js_str(&item.english),
                js_str(item.register.as_str()),
                js_str(item.cefr_band.as_str()),
                js_opt_str(item.grammar_cluster.as_deref()),
                js_opt_i64(item.frequency_rank),
            ])?;
        stmts.push(stmt);
    }
    run_batched(db, stmts).await
}

pub async fn upsert_episode_batch(
    db: &D1Database,
    source: &MediaSource,
    clips: &[IngestClipInput],
    clip_items: &[ClipItemLink],
) -> Result<()> {
    let mut stmts = Vec::with_capacity(1 + clips.len() + clip_items.len() + 1);
    stmts.push(
        db.prepare(
            "INSERT INTO media_sources \
             (id, feed_id, guid, title, published_at, dialect, source_url, ingested_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
             ON CONFLICT(id) DO UPDATE SET \
             feed_id = excluded.feed_id, \
             title = excluded.title, \
             published_at = excluded.published_at, \
             dialect = excluded.dialect, \
             source_url = excluded.source_url, \
             ingested_at = excluded.ingested_at",
        )
        .bind(&[
            js_str(&source.id),
            js_opt_str(source.feed_id.as_deref()),
            js_str(&source.guid),
            js_str(&source.title),
            js_opt_str(source.published_at.map(|d| d.to_rfc3339()).as_deref()),
            js_str(&source.dialect),
            js_opt_str(source.source_url.as_deref()),
            js_str(&source.ingested_at.to_rfc3339()),
        ])?,
    );

    for clip in clips {
        stmts.push(
            db.prepare(
                "INSERT INTO media_clips \
                 (id, source_id, start_ms, end_ms, r2_audio_key, byte_size, transcript, \
                  word_timestamps_json, wpm, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) \
                 ON CONFLICT(id) DO UPDATE SET \
                 source_id = excluded.source_id, \
                 start_ms = excluded.start_ms, \
                 end_ms = excluded.end_ms, \
                 r2_audio_key = excluded.r2_audio_key, \
                 byte_size = excluded.byte_size, \
                 transcript = excluded.transcript, \
                 word_timestamps_json = excluded.word_timestamps_json, \
                 wpm = excluded.wpm",
            )
            .bind(&[
                js_str(&clip.id),
                js_str(&source.id),
                js_u64(clip.start_ms),
                js_u64(clip.end_ms),
                js_str(&clip.r2_audio_key),
                js_u64(clip.byte_size),
                js_str(&clip.transcript),
                js_str(&clip.word_timestamps_json),
                js_f64(clip.wpm),
                js_str(&clip.created_at.to_rfc3339()),
            ])?,
        );
    }

    for link in clip_items {
        stmts.push(
            db.prepare("INSERT OR IGNORE INTO clip_items (clip_id, item_id) VALUES (?1, ?2)")
                .bind(&[js_str(&link.clip_id), js_str(&link.item_id)])?,
        );
    }

    if let Some(feed_id) = source.feed_id.as_deref() {
        stmts.push(
            db.prepare("UPDATE podcast_feeds SET last_polled_at = ?1 WHERE id = ?2")
                .bind(&[js_str(&source.ingested_at.to_rfc3339()), js_str(feed_id)])?,
        );
    }

    run_batched(db, stmts).await
}

pub async fn get_clip_by_id(db: &D1Database, clip_id: &str) -> Result<Option<MediaClip>> {
    let row: Option<ClipRow> = db
        .prepare(
            "SELECT id, source_id, start_ms, end_ms, r2_audio_key, byte_size, transcript, \
             word_timestamps_json, wpm, play_count, last_played_at, created_at \
             FROM media_clips WHERE id = ?1",
        )
        .bind(&[js_str(clip_id)])?
        .first(None)
        .await?;
    row.map(MediaClip::try_from).transpose()
}

pub async fn get_clip_item_ids(db: &D1Database, clip_id: &str) -> Result<Vec<String>> {
    #[derive(Deserialize)]
    struct IdRow {
        item_id: String,
    }
    let rows: Vec<IdRow> = db
        .prepare("SELECT item_id FROM clip_items WHERE clip_id = ?1")
        .bind(&[js_str(clip_id)])?
        .all()
        .await?
        .results()?;
    Ok(rows.into_iter().map(|r| r.item_id).collect())
}

pub async fn get_items_for_clip(db: &D1Database, clip_id: &str) -> Result<Vec<Item>> {
    let rows: Vec<ItemRow> = db
        .prepare(
            "SELECT i.id, i.type, i.french, i.lemma_key, i.spoken_form, i.english, \
             i.register, i.cefr_band, i.grammar_cluster, i.frequency_rank \
             FROM items i INNER JOIN clip_items ci ON ci.item_id = i.id \
             WHERE ci.clip_id = ?1 ORDER BY i.frequency_rank ASC",
        )
        .bind(&[js_str(clip_id)])?
        .all()
        .await?
        .results()?;
    rows.into_iter().map(Item::try_from).collect()
}

pub async fn get_source_by_id(db: &D1Database, source_id: &str) -> Result<Option<MediaSource>> {
    let row: Option<SourceRow> = db
        .prepare(
            "SELECT id, feed_id, guid, title, published_at, dialect, source_url, ingested_at \
             FROM media_sources WHERE id = ?1",
        )
        .bind(&[js_str(source_id)])?
        .first(None)
        .await?;
    row.map(MediaSource::try_from).transpose()
}

pub async fn get_diverse_recent_clips(
    db: &D1Database,
    per_source: i64,
    limit: i64,
) -> Result<Vec<MediaClip>> {
    let rows: Vec<ClipRow> = db
        .prepare(
            "SELECT id, source_id, start_ms, end_ms, r2_audio_key, byte_size, transcript, \
             word_timestamps_json, wpm, play_count, last_played_at, created_at \
             FROM ( \
               SELECT *, ROW_NUMBER() OVER ( \
                 PARTITION BY source_id \
                 ORDER BY play_count ASC, ABS(wpm - 130.0) ASC, created_at DESC \
               ) AS rn \
               FROM media_clips \
             ) \
             WHERE rn <= ?1 \
             ORDER BY rn ASC, created_at DESC \
             LIMIT ?2",
        )
        .bind(&[js_i64(per_source), js_i64(limit)])?
        .all()
        .await?
        .results()?;
    rows.into_iter().map(MediaClip::try_from).collect()
}

pub async fn delete_clips(db: &D1Database, clip_ids: &[String]) -> Result<u64> {
    if clip_ids.is_empty() {
        return Ok(0);
    }
    let mut freed_bytes: u64 = 0;
    let mut stmts = Vec::with_capacity(clip_ids.len());
    for cid in clip_ids {
        if let Some(c) = get_clip_by_id(db, cid).await? {
            freed_bytes = freed_bytes.saturating_add(c.byte_size);
        }
        stmts.push(
            db.prepare("DELETE FROM media_clips WHERE id = ?1")
                .bind(&[js_str(cid)])?,
        );
    }
    run_batched(db, stmts).await?;
    Ok(freed_bytes)
}

// --- Full Ingest State & Bounded On-Demand Planner Input ---

pub async fn load_ingest_state(db: &D1Database, now: DateTime<Utc>) -> Result<IngestStateResponse> {
    let profile = get_profile(db).await?;
    let podcast_feeds = list_feeds(db).await?;

    let source_rows: Vec<SourceRow> = db
        .prepare(
            "SELECT id, feed_id, guid, title, published_at, dialect, source_url, ingested_at \
             FROM media_sources ORDER BY ingested_at DESC",
        )
        .all()
        .await?
        .results()?;
    let media_sources: Vec<MediaSource> = source_rows
        .into_iter()
        .map(MediaSource::try_from)
        .collect::<Result<_>>()?;
    let known_guids: Vec<String> = media_sources.iter().map(|s| s.guid.clone()).collect();

    let item_rows: Vec<ItemRow> = db
        .prepare(
            "SELECT id, type, french, lemma_key, spoken_form, english, register, \
             cefr_band, grammar_cluster, frequency_rank FROM items ORDER BY id ASC",
        )
        .all()
        .await?
        .results()?;
    let items: Vec<Item> = item_rows
        .into_iter()
        .map(Item::try_from)
        .collect::<Result<_>>()?;

    let progress_rows: Vec<ProgressRow> = db
        .prepare(
            "SELECT item_id, modality, stability, difficulty, reps, lapses, state, \
             last_review_at, next_review_at FROM user_progress",
        )
        .all()
        .await?
        .results()?;
    let user_progress: Vec<UserProgress> = progress_rows
        .into_iter()
        .map(UserProgress::try_from)
        .collect::<Result<_>>()?;

    let cutoff_30d = (now - Duration::days(30)).to_rfc3339();
    let error_rows: Vec<ErrorLogRow> = db
        .prepare(
            "SELECT id, session_id, category, prompt, user_answer, correction, created_at \
             FROM error_log WHERE created_at >= ?1 ORDER BY created_at DESC",
        )
        .bind(&[js_str(&cutoff_30d)])?
        .all()
        .await?
        .results()?;
    let recent_error_log: Vec<ErrorLogEntry> = error_rows
        .into_iter()
        .map(ErrorLogEntry::try_from)
        .collect::<Result<_>>()?;

    let turn_rows: Vec<TurnLogRow> = db
        .prepare(
            "SELECT id, session_id, item_id, modality, recalled, needed_hint, primed_in_prompt, \
             error_severity, computed_grade, elapsed_days, context_snippet, created_at \
             FROM turn_logs ORDER BY item_id ASC, modality ASC, created_at ASC",
        )
        .all()
        .await?
        .results()?;
    let turn_logs: Vec<TurnLog> = turn_rows
        .into_iter()
        .map(TurnLog::try_from)
        .collect::<Result<_>>()?;

    let clip_rows: Vec<ClipRow> = db
        .prepare(
            "SELECT id, source_id, start_ms, end_ms, r2_audio_key, byte_size, transcript, \
             word_timestamps_json, wpm, play_count, last_played_at, created_at \
             FROM media_clips ORDER BY created_at ASC",
        )
        .all()
        .await?
        .results()?;
    let media_clips: Vec<MediaClip> = clip_rows
        .into_iter()
        .map(MediaClip::try_from)
        .collect::<Result<_>>()?;

    let total_r2_bytes: u64 = media_clips.iter().map(|c| c.byte_size).sum();

    let clip_items: Vec<ClipItemLink> = db
        .prepare("SELECT clip_id, item_id FROM clip_items")
        .all()
        .await?
        .results()?;

    Ok(IngestStateResponse {
        profile,
        podcast_feeds,
        known_guids,
        items,
        user_progress,
        recent_error_log,
        turn_logs,
        media_sources,
        media_clips,
        clip_items,
        total_r2_bytes,
    })
}

/// Lightweight indexed loader for on-demand fallback / override planning in Worker.
pub async fn load_planner_input(
    db: &D1Database,
    now: DateTime<Utc>,
    minutes_override: Option<u32>,
    focus_override: Option<String>,
) -> Result<PlannerInput> {
    let profile = get_profile(db)
        .await?
        .unwrap_or_else(|| default_profile(now));

    let item_rows: Vec<ItemRow> = db
        .prepare(
            "SELECT id, type, french, lemma_key, spoken_form, english, register, \
             cefr_band, grammar_cluster, frequency_rank FROM items LIMIT 500",
        )
        .all()
        .await?
        .results()?;
    let items: Vec<Item> = item_rows
        .into_iter()
        .map(Item::try_from)
        .collect::<Result<_>>()?;

    let progress_rows: Vec<ProgressRow> = db
        .prepare(
            "SELECT item_id, modality, stability, difficulty, reps, lapses, state, \
             last_review_at, next_review_at FROM user_progress \
             ORDER BY next_review_at ASC LIMIT 300",
        )
        .all()
        .await?
        .results()?;
    let progress: Vec<UserProgress> = progress_rows
        .into_iter()
        .map(UserProgress::try_from)
        .collect::<Result<_>>()?;

    let cutoff_30d = (now - Duration::days(30)).to_rfc3339();
    let error_rows: Vec<ErrorLogRow> = db
        .prepare(
            "SELECT id, session_id, category, prompt, user_answer, correction, created_at \
             FROM error_log WHERE created_at >= ?1 ORDER BY created_at DESC LIMIT 100",
        )
        .bind(&[js_str(&cutoff_30d)])?
        .all()
        .await?
        .results()?;
    let recent_error_logs: Vec<ErrorLogEntry> = error_rows
        .into_iter()
        .map(ErrorLogEntry::try_from)
        .collect::<Result<_>>()?;

    let turn_rows: Vec<TurnLogRow> = db
        .prepare(
            "SELECT id, session_id, item_id, modality, recalled, needed_hint, primed_in_prompt, \
             error_severity, computed_grade, elapsed_days, context_snippet, created_at \
             FROM turn_logs ORDER BY created_at DESC LIMIT 150",
        )
        .all()
        .await?
        .results()?;
    let recent_turn_logs: Vec<TurnLog> = turn_rows
        .into_iter()
        .map(TurnLog::try_from)
        .collect::<Result<_>>()?;

    let clip_rows: Vec<ClipRow> = db
        .prepare(
            "SELECT id, source_id, start_ms, end_ms, r2_audio_key, byte_size, transcript, \
             word_timestamps_json, wpm, play_count, last_played_at, created_at \
             FROM media_clips ORDER BY created_at DESC LIMIT 60",
        )
        .all()
        .await?
        .results()?;
    let clips: Vec<MediaClip> = clip_rows
        .into_iter()
        .map(MediaClip::try_from)
        .collect::<Result<_>>()?;

    let clip_items: Vec<ClipItemLink> = db
        .prepare(
            "SELECT ci.clip_id, ci.item_id FROM clip_items ci \
             INNER JOIN (SELECT id FROM media_clips ORDER BY created_at DESC LIMIT 60) mc \
             ON ci.clip_id = mc.id",
        )
        .all()
        .await?
        .results()?;

    let source_rows: Vec<SourceRow> = db
        .prepare(
            "SELECT id, feed_id, guid, title, published_at, dialect, source_url, ingested_at \
             FROM media_sources ORDER BY ingested_at DESC LIMIT 40",
        )
        .all()
        .await?
        .results()?;
    let sources: Vec<MediaSource> = source_rows
        .into_iter()
        .map(MediaSource::try_from)
        .collect::<Result<_>>()?;

    Ok(PlannerInput {
        profile,
        items,
        progress,
        recent_turn_logs,
        recent_error_logs,
        clips,
        clip_items,
        sources,
        now,
        minutes_override,
        focus_override,
    })
}

// --- OAuth tables ---

pub async fn insert_oauth_client(
    db: &D1Database,
    client_id: &str,
    redirect_uris_json: &str,
    client_name: Option<&str>,
    created_at: DateTime<Utc>,
) -> Result<()> {
    db.prepare(
        "INSERT INTO oauth_clients (client_id, redirect_uris_json, client_name, created_at) \
         VALUES (?1, ?2, ?3, ?4)",
    )
    .bind(&[
        js_str(client_id),
        js_str(redirect_uris_json),
        js_opt_str(client_name),
        js_str(&created_at.to_rfc3339()),
    ])?
    .run()
    .await?;
    Ok(())
}

pub async fn get_oauth_client(db: &D1Database, client_id: &str) -> Result<Option<OAuthClientRow>> {
    db.prepare(
        "SELECT client_id, redirect_uris_json, client_name, created_at \
         FROM oauth_clients WHERE client_id = ?1",
    )
    .bind(&[js_str(client_id)])?
    .first(None)
    .await
}

#[allow(clippy::too_many_arguments)]
pub async fn insert_oauth_code(
    db: &D1Database,
    code: &str,
    client_id: &str,
    code_challenge: &str,
    code_challenge_method: &str,
    redirect_uri: &str,
    scope: Option<&str>,
    resource: Option<&str>,
    expires_at: DateTime<Utc>,
) -> Result<()> {
    db.prepare(
        "INSERT INTO oauth_codes \
         (code, client_id, code_challenge, code_challenge_method, redirect_uri, scope, resource, expires_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(&[
        js_str(code),
        js_str(client_id),
        js_str(code_challenge),
        js_str(code_challenge_method),
        js_str(redirect_uri),
        js_opt_str(scope),
        js_opt_str(resource),
        js_str(&expires_at.to_rfc3339()),
    ])?
    .run()
    .await?;
    Ok(())
}

pub async fn consume_oauth_code(db: &D1Database, code: &str) -> Result<Option<OAuthCodeRow>> {
    let row: Option<OAuthCodeRow> = db
        .prepare(
            "SELECT code, client_id, code_challenge, code_challenge_method, redirect_uri, \
             scope, resource, expires_at FROM oauth_codes WHERE code = ?1",
        )
        .bind(&[js_str(code)])?
        .first(None)
        .await?;
    if row.is_some() {
        db.prepare("DELETE FROM oauth_codes WHERE code = ?1")
            .bind(&[js_str(code)])?
            .run()
            .await?;
    }
    Ok(row)
}

pub async fn record_oauth_token(
    db: &D1Database,
    token_hash: &str,
    client_id: &str,
    scope: Option<&str>,
    expires_at: DateTime<Utc>,
) -> Result<()> {
    db.prepare(
        "INSERT OR REPLACE INTO oauth_tokens (token_hash, client_id, scope, expires_at, revoked_at) \
         VALUES (?1, ?2, ?3, ?4, NULL)",
    )
    .bind(&[
        js_str(token_hash),
        js_str(client_id),
        js_opt_str(scope),
        js_str(&expires_at.to_rfc3339()),
    ])?
    .run()
    .await?;
    Ok(())
}
