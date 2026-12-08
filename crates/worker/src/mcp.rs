use crate::{db, oauth};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use tutor_core::fsrs::{map_flags_to_grade, review_card, FsrsWeights, MemoryState};
use tutor_core::models::{
    CefrBand, ErrorLogEntry, LogTurnItemUpdate, LogTurnRequest, LogTurnResponse, MistakeInput,
    PodcastFeed, Session, SessionStatus, TurnLog, UserProgress,
};
use tutor_core::planner::{build_daily_plan, DailyPlan};
use tutor_core::taxonomy::ErrorCategory;
use worker::{D1Database, Headers, Request, Response, Result, RouteContext};

#[derive(Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Serialize)]
struct JsonRpcError {
    code: i32,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
}

fn rpc_ok(id: Value, result: Value) -> Result<Response> {
    Response::from_json(&JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(result),
        error: None,
    })
}

fn rpc_err(
    id: Value,
    code: i32,
    message: impl Into<String>,
    data: Option<Value>,
) -> Result<Response> {
    Response::from_json(&JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(JsonRpcError {
            code,
            message: message.into(),
            data,
        }),
    })
}

fn tool_ok(payload: &Value) -> Value {
    let text = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": payload,
        "isError": false
    })
}

fn tool_err(message: impl Into<String>) -> Value {
    let msg = message.into();
    json!({
        "content": [{ "type": "text", "text": msg }],
        "isError": true
    })
}

pub async fn handle_mcp_post(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    match oauth::authenticate_mcp(&req, &ctx.env).await? {
        Ok(_claims) => {}
        Err(resp) => return Ok(resp),
    }

    let body = req.text().await?;
    let rpc: JsonRpcRequest = match serde_json::from_str(&body) {
        Ok(r) => r,
        Err(e) => return rpc_err(Value::Null, -32700, format!("Parse error: {e}"), None),
    };

    if rpc.jsonrpc != "2.0" {
        return rpc_err(
            rpc.id.unwrap_or(Value::Null),
            -32600,
            "Invalid Request: jsonrpc must be '2.0'",
            None,
        );
    }

    // Notifications (no `id`) return 202 Accepted with empty body per Streamable HTTP spec
    let Some(id) = rpc.id else {
        return Ok(Response::empty()?.with_status(202));
    };

    match rpc.method.as_str() {
        "initialize" => {
            let requested = rpc
                .params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            let version = match requested {
                "2025-03-26" | "2025-06-18" | "2025-11-25" => requested,
                _ => "2025-06-18",
            };
            rpc_ok(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {
                        "tools": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "adaptive-french-tutor",
                        "version": "0.1.0"
                    }
                }),
            )
        }
        "ping" => rpc_ok(id, json!({})),
        "tools/list" => rpc_ok(id, json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let name = rpc.params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = rpc
                .params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let db = ctx.env.d1("DB")?;
            let result = dispatch_tool(&db, name, args).await?;
            rpc_ok(id, result)
        }
        other => rpc_err(id, -32601, format!("Method not found: {other}"), None),
    }
}

pub fn handle_mcp_get(_req: Request, _ctx: RouteContext<()>) -> Result<Response> {
    let headers = Headers::new();
    headers.set("Allow", "POST, DELETE, OPTIONS")?;
    Ok(
        Response::error("Method Not Allowed: use POST for Streamable HTTP MCP", 405)?
            .with_headers(headers),
    )
}

pub fn handle_mcp_delete(_req: Request, _ctx: RouteContext<()>) -> Result<Response> {
    Ok(Response::empty()?.with_status(204))
}

fn tool_definitions() -> Value {
    let err_cat_schema = ErrorCategory::json_schema();
    json!([
        {
            "name": "get_daily_plan",
            "description": "Retrieve today's budgeted adaptive French study plan (60% due reviews, 20% weak spots, 20% frontier i+1, matched podcast clips) and tutor instructions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "minutes": { "type": "integer", "minimum": 5, "maximum": 120, "description": "Optional session time budget override in minutes" },
                    "focus": { "type": "string", "description": "Optional focus override (modality, topic, grammar cluster, or register)" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "start_session",
            "description": "Start a new tracked French tutoring session and return its session_id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "focus": { "type": "string", "description": "Optional focus theme for this session" },
                    "target_minutes": { "type": "integer", "minimum": 5, "maximum": 120, "description": "Planned session length in minutes" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "log_turn",
            "description": "Incrementally checkpoint learner outcomes every 2-3 exchanges using objective behavioral flags (FSRS-6 grade is computed deterministically server-side) plus optional mistakes.",
            "inputSchema": {
                "type": "object",
                "required": ["session_id", "outcomes"],
                "properties": {
                    "session_id": { "type": "string" },
                    "outcomes": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["item_id", "modality", "recalled"],
                            "properties": {
                                "item_id": { "type": "string" },
                                "modality": { "type": "string", "enum": ["reading", "listening", "production"] },
                                "recalled": { "type": "boolean" },
                                "needed_hint": { "type": "boolean", "default": false },
                                "primed_in_prompt": { "type": "boolean", "default": false },
                                "error_severity": { "type": "string", "enum": ["none", "minor", "major"], "default": "none" },
                                "fast_fluent": { "type": "boolean", "default": false },
                                "context_snippet": { "type": "string", "description": "Brief scenario snippet to avoid repeating prompts" }
                            },
                            "additionalProperties": false
                        }
                    },
                    "mistakes": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["category", "prompt", "user_answer", "correction"],
                            "properties": {
                                "category": err_cat_schema,
                                "prompt": { "type": "string" },
                                "user_answer": { "type": "string" },
                                "correction": { "type": "string" }
                            },
                            "additionalProperties": false
                        }
                    }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "end_session",
            "description": "Mark an active session completed and return recap statistics.",
            "inputSchema": {
                "type": "object",
                "required": ["session_id"],
                "properties": {
                    "session_id": { "type": "string" },
                    "summary": { "type": "string" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "log_mistake",
            "description": "Capture a single learner error during free conversation using the canonical ErrorCategory taxonomy.",
            "inputSchema": {
                "type": "object",
                "required": ["category", "prompt", "user_answer", "correction"],
                "properties": {
                    "category": ErrorCategory::json_schema(),
                    "prompt": { "type": "string" },
                    "user_answer": { "type": "string" },
                    "correction": { "type": "string" },
                    "session_id": { "type": "string" }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "update_profile",
            "description": "Update learner preferences (topics, daily_minutes, target_dialect, cefr_estimate).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "topics": { "type": "array", "items": { "type": "string" } },
                    "daily_minutes": { "type": "integer", "minimum": 5, "maximum": 120 },
                    "target_dialect": { "type": "string" },
                    "cefr_estimate": { "type": "string", "enum": ["A1", "A2", "B1", "B2", "C1"] }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "manage_feeds",
            "description": "List, add, enable, or disable podcast RSS feeds without code changes.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["list", "add", "enable", "disable"] },
                    "name": { "type": "string" },
                    "rss_url": { "type": "string" },
                    "dialect": { "type": "string" },
                    "feed_id": { "type": "string" }
                },
                "additionalProperties": false
            }
        }
    ])
}

async fn dispatch_tool(db: &D1Database, name: &str, args: Value) -> Result<Value> {
    match name {
        "get_daily_plan" => tool_get_daily_plan(db, args).await,
        "start_session" => tool_start_session(db, args).await,
        "log_turn" => tool_log_turn(db, args).await,
        "end_session" => tool_end_session(db, args).await,
        "log_mistake" => tool_log_mistake(db, args).await,
        "update_profile" => tool_update_profile(db, args).await,
        "manage_feeds" => tool_manage_feeds(db, args).await,
        other => Ok(tool_err(format!("Unknown tool: {other}"))),
    }
}

#[derive(Deserialize)]
struct GetDailyPlanArgs {
    minutes: Option<u32>,
    focus: Option<String>,
}

async fn tool_get_daily_plan(db: &D1Database, args: Value) -> Result<Value> {
    let parsed: GetDailyPlanArgs = match serde_json::from_value(args) {
        Ok(p) => p,
        Err(e) => return Ok(tool_err(format!("Invalid arguments: {e}"))),
    };
    let now = Utc::now();
    let today = now.format("%Y-%m-%d").to_string();

    if parsed.minutes.is_none() && parsed.focus.is_none() {
        if let Some(rec) = db::get_daily_plan_record(db, &today).await? {
            if let Ok(plan) = serde_json::from_str::<DailyPlan>(&rec.plan_json) {
                let val = serde_json::to_value(&plan).unwrap_or_else(|_| json!({}));
                return Ok(tool_ok(&val));
            }
        }
    }

    let input = db::load_planner_input(db, now, parsed.minutes, parsed.focus).await?;
    let plan = build_daily_plan(&input);
    let val = serde_json::to_value(&plan).unwrap_or_else(|_| json!({}));
    Ok(tool_ok(&val))
}

#[derive(Deserialize)]
struct StartSessionArgs {
    focus: Option<String>,
    target_minutes: Option<u32>,
}

async fn tool_start_session(db: &D1Database, args: Value) -> Result<Value> {
    let parsed: StartSessionArgs = match serde_json::from_value(args) {
        Ok(p) => p,
        Err(e) => return Ok(tool_err(format!("Invalid arguments: {e}"))),
    };
    let now = Utc::now();
    let profile_minutes = db::get_profile(db)
        .await?
        .map(|p| p.daily_minutes)
        .unwrap_or(20);
    let target_minutes = parsed
        .target_minutes
        .unwrap_or(profile_minutes)
        .clamp(5, 120);
    let session_id = format!("sess_{}", oauth::random_base64url(12)?);
    let session = Session {
        id: session_id.clone(),
        started_at: now,
        ended_at: None,
        focus: parsed.focus,
        target_minutes,
        summary: None,
        status: SessionStatus::Active,
    };
    db::insert_session(db, &session).await?;
    Ok(tool_ok(&json!({
        "session_id": session_id,
        "started_at": now.to_rfc3339(),
        "target_minutes": target_minutes,
        "status": "active"
    })))
}

async fn tool_log_turn(db: &D1Database, args: Value) -> Result<Value> {
    let req: LogTurnRequest = match serde_json::from_value(args) {
        Ok(p) => p,
        Err(e) => return Ok(tool_err(format!("Invalid log_turn arguments: {e}"))),
    };
    if db::get_session(db, &req.session_id).await?.is_none() {
        return Ok(tool_err(format!(
            "Session '{}' not found. Call start_session first.",
            req.session_id
        )));
    }

    let now = Utc::now();
    let profile = db::get_profile(db)
        .await?
        .unwrap_or_else(|| db::default_profile(now));
    let weights = FsrsWeights::from_json_opt(profile.fsrs_weights_json.as_deref());

    let mut stmts = Vec::with_capacity(req.outcomes.len() * 2 + req.mistakes.len());
    let mut updates = Vec::with_capacity(req.outcomes.len());

    for outcome in &req.outcomes {
        let flags = outcome.behavioral_flags();
        let grade = map_flags_to_grade(&flags);
        let existing = db::get_progress(db, &outcome.item_id, outcome.modality).await?;

        let elapsed_days = existing
            .as_ref()
            .and_then(|p| p.last_review_at)
            .map(|lr| (now - lr).num_seconds().max(0) as f64 / 86_400.0)
            .unwrap_or(0.0);

        let mem = existing.as_ref().map(|p| MemoryState {
            stability: p.stability,
            difficulty: p.difficulty,
            reps: p.reps,
            lapses: p.lapses,
            state: p.state,
        });

        let tr = review_card(
            mem.as_ref(),
            grade,
            elapsed_days,
            profile.desired_retention,
            &weights,
            now,
        );

        let updated_prog = UserProgress {
            item_id: outcome.item_id.clone(),
            modality: outcome.modality,
            stability: tr.stability,
            difficulty: tr.difficulty,
            reps: tr.reps,
            lapses: tr.lapses,
            state: tr.state,
            last_review_at: Some(tr.last_review_at),
            next_review_at: Some(tr.next_review_at),
        };
        stmts.push(db::prepare_upsert_progress(db, &updated_prog)?);

        let turn_log = TurnLog {
            id: format!("turn_{}", oauth::random_base64url(12)?),
            session_id: req.session_id.clone(),
            item_id: outcome.item_id.clone(),
            modality: outcome.modality,
            recalled: outcome.recalled,
            needed_hint: outcome.needed_hint,
            primed_in_prompt: outcome.primed_in_prompt,
            error_severity: outcome.error_severity,
            computed_grade: grade.as_u8(),
            elapsed_days,
            context_snippet: outcome.context_snippet.clone(),
            created_at: now,
        };
        stmts.push(db::prepare_insert_turn_log(db, &turn_log)?);

        updates.push(LogTurnItemUpdate {
            item_id: outcome.item_id.clone(),
            modality: outcome.modality,
            computed_grade: grade.as_u8(),
            state: tr.state,
            stability: tr.stability,
            difficulty: tr.difficulty,
            interval_days: tr.interval_days,
            next_review_at: tr.next_review_at,
        });
    }

    for m in &req.mistakes {
        let entry = ErrorLogEntry {
            id: format!("err_{}", oauth::random_base64url(12)?),
            session_id: Some(req.session_id.clone()),
            category: m.category,
            prompt: m.prompt.clone(),
            user_answer: m.user_answer.clone(),
            correction: m.correction.clone(),
            created_at: now,
        };
        stmts.push(db::prepare_insert_error_log(db, &entry)?);
    }

    db::run_batched(db, stmts).await?;

    let resp = LogTurnResponse {
        session_id: req.session_id,
        updates,
        mistakes_logged: req.mistakes.len(),
    };
    let val = serde_json::to_value(&resp).unwrap_or_else(|_| json!({}));
    Ok(tool_ok(&val))
}

#[derive(Deserialize)]
struct EndSessionArgs {
    session_id: String,
    summary: Option<String>,
}

async fn tool_end_session(db: &D1Database, args: Value) -> Result<Value> {
    let parsed: EndSessionArgs = match serde_json::from_value(args) {
        Ok(p) => p,
        Err(e) => return Ok(tool_err(format!("Invalid end_session arguments: {e}"))),
    };
    let Some(sess) = db::get_session(db, &parsed.session_id).await? else {
        return Ok(tool_err(format!(
            "Session '{}' not found",
            parsed.session_id
        )));
    };
    let now = Utc::now();
    db::complete_session(db, &parsed.session_id, parsed.summary.as_deref(), now).await?;
    let (grade_rows, mistakes_logged) = db::session_recap_counts(db, &parsed.session_id).await?;

    let mut breakdown: HashMap<&'static str, u32> =
        HashMap::from([("again", 0), ("hard", 0), ("good", 0), ("easy", 0)]);
    let mut total_turns = 0u32;
    for row in grade_rows {
        total_turns += row.cnt;
        let key = match row.computed_grade {
            1 => "again",
            2 => "hard",
            3 => "good",
            _ => "easy",
        };
        breakdown.insert(key, row.cnt);
    }
    let duration_minutes =
        ((now - sess.started_at).num_seconds().max(0) as f64 / 60.0 * 10.0).round() / 10.0;

    Ok(tool_ok(&json!({
        "session_id": parsed.session_id,
        "status": "completed",
        "ended_at": now.to_rfc3339(),
        "duration_minutes": duration_minutes,
        "turns_logged": total_turns,
        "grade_breakdown": breakdown,
        "mistakes_logged": mistakes_logged,
        "summary": parsed.summary
    })))
}

#[derive(Deserialize)]
struct LogMistakeArgs {
    #[serde(flatten)]
    mistake: MistakeInput,
    session_id: Option<String>,
}

async fn tool_log_mistake(db: &D1Database, args: Value) -> Result<Value> {
    let parsed: LogMistakeArgs = match serde_json::from_value(args) {
        Ok(p) => p,
        Err(e) => return Ok(tool_err(format!("Invalid log_mistake arguments: {e}"))),
    };
    let now = Utc::now();
    let id = format!("err_{}", oauth::random_base64url(12)?);
    let entry = ErrorLogEntry {
        id: id.clone(),
        session_id: parsed.session_id,
        category: parsed.mistake.category,
        prompt: parsed.mistake.prompt,
        user_answer: parsed.mistake.user_answer,
        correction: parsed.mistake.correction,
        created_at: now,
    };
    let stmt = db::prepare_insert_error_log(db, &entry)?;
    stmt.run().await?;
    Ok(tool_ok(&json!({
        "id": id,
        "category": entry.category,
        "created_at": now.to_rfc3339()
    })))
}

#[derive(Deserialize)]
struct UpdateProfileArgs {
    topics: Option<Vec<String>>,
    daily_minutes: Option<u32>,
    target_dialect: Option<String>,
    cefr_estimate: Option<CefrBand>,
}

async fn tool_update_profile(db: &D1Database, args: Value) -> Result<Value> {
    let parsed: UpdateProfileArgs = match serde_json::from_value(args) {
        Ok(p) => p,
        Err(e) => return Ok(tool_err(format!("Invalid update_profile arguments: {e}"))),
    };
    let now = Utc::now();
    let mut profile = db::get_profile(db)
        .await?
        .unwrap_or_else(|| db::default_profile(now));
    if let Some(topics) = parsed.topics {
        profile.topics = topics;
    }
    if let Some(mins) = parsed.daily_minutes {
        profile.daily_minutes = mins.clamp(5, 120);
    }
    if let Some(dialect) = parsed.target_dialect {
        profile.target_dialect = dialect;
    }
    if let Some(cefr) = parsed.cefr_estimate {
        profile.cefr_estimate = cefr;
    }
    profile.updated_at = now;
    db::upsert_profile(db, &profile).await?;
    let val = serde_json::to_value(&profile).unwrap_or_else(|_| json!({}));
    Ok(tool_ok(&val))
}

#[derive(Deserialize)]
struct ManageFeedsArgs {
    action: String,
    name: Option<String>,
    rss_url: Option<String>,
    dialect: Option<String>,
    feed_id: Option<String>,
}

async fn tool_manage_feeds(db: &D1Database, args: Value) -> Result<Value> {
    let parsed: ManageFeedsArgs = match serde_json::from_value(args) {
        Ok(p) => p,
        Err(e) => return Ok(tool_err(format!("Invalid manage_feeds arguments: {e}"))),
    };
    match parsed.action.as_str() {
        "list" => {
            let feeds = db::list_feeds(db).await?;
            Ok(tool_ok(&json!({ "feeds": feeds })))
        }
        "add" => {
            let Some(name) = parsed.name.filter(|s| !s.trim().is_empty()) else {
                return Ok(tool_err("'name' is required for action 'add'"));
            };
            let Some(rss_url) = parsed.rss_url.filter(|s| !s.trim().is_empty()) else {
                return Ok(tool_err("'rss_url' is required for action 'add'"));
            };
            let dialect = parsed.dialect.unwrap_or_else(|| "fr-QC".to_string());
            let id = parsed
                .feed_id
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    format!("feed_{}", oauth::random_base64url(8).unwrap_or_default())
                });
            let feed = PodcastFeed {
                id: id.clone(),
                name,
                rss_url,
                dialect,
                enabled: true,
                last_polled_at: None,
            };
            db::upsert_feed(db, &feed).await?;
            Ok(tool_ok(&json!({ "added": feed })))
        }
        "enable" | "disable" => {
            let Some(feed_id) = parsed.feed_id.filter(|s| !s.trim().is_empty()) else {
                return Ok(tool_err("'feed_id' is required for enable/disable"));
            };
            let enabled = parsed.action == "enable";
            let updated = db::set_feed_enabled(db, &feed_id, enabled).await?;
            if !updated {
                return Ok(tool_err(format!("Feed '{feed_id}' not found")));
            }
            Ok(tool_ok(&json!({ "feed_id": feed_id, "enabled": enabled })))
        }
        other => Ok(tool_err(format!("Unsupported action: {other}"))),
    }
}
