use crate::{db, oauth};
use chrono::Utc;
use serde_json::json;
use tutor_core::models::{
    clip_r2_key, DailyPlanPutRequest, FsrsWeightsPutRequest, IngestEpisodeRequest,
    IngestEpisodeResponse, PruneRequest, PruneResponse, SeedPayload, SeedResponse,
};
use worker::{HttpMetadata, Request, Response, Result, RouteContext};

const MAX_CLIP_UPLOAD_BYTES: usize = 4 * 1024 * 1024; // 4 MB safety cap

fn unauthorized() -> Result<Response> {
    Ok(Response::from_json(&json!({ "error": "Unauthorized" }))?.with_status(401))
}

pub fn is_valid_clip_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

pub async fn handle_get_state(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    if !oauth::authenticate_ingest(&req, &ctx.env).await? {
        return unauthorized();
    }
    let db = ctx.env.d1("DB")?;
    let state = db::load_ingest_state(&db, Utc::now()).await?;
    Response::from_json(&state)
}

pub async fn handle_put_clip(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    if !oauth::authenticate_ingest(&req, &ctx.env).await? {
        return unauthorized();
    }
    let Some(clip_id) = ctx.param("clip_id").cloned() else {
        return Response::error("Missing clip_id", 400);
    };
    if !is_valid_clip_id(&clip_id) {
        return Response::error("Invalid clip_id", 400);
    }

    let bytes = req.bytes().await?;
    if bytes.is_empty() {
        return Response::error("Empty clip body", 400);
    }
    if bytes.len() > MAX_CLIP_UPLOAD_BYTES {
        return Response::error("Clip exceeds maximum allowed size", 413);
    }

    let r2_key = clip_r2_key(&clip_id);
    let byte_size = bytes.len() as u64;
    let bucket = ctx.env.bucket("CLIPS")?;
    bucket
        .put(&r2_key, bytes)
        .http_metadata(HttpMetadata {
            content_type: Some("audio/ogg".to_string()),
            cache_control: Some("public, max-age=31536000, immutable".to_string()),
            ..Default::default()
        })
        .execute()
        .await?;

    Response::from_json(&json!({
        "clip_id": clip_id,
        "r2_audio_key": r2_key,
        "byte_size": byte_size
    }))
}

pub async fn handle_post_episodes(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    if !oauth::authenticate_ingest(&req, &ctx.env).await? {
        return unauthorized();
    }
    let body = req.text().await?;
    let payload: IngestEpisodeRequest = match serde_json::from_str(&body) {
        Ok(p) => p,
        Err(e) => return Response::error(format!("Invalid episode payload: {e}"), 400),
    };

    let db = ctx.env.d1("DB")?;
    db::upsert_episode_batch(&db, &payload.source, &payload.clips, &payload.clip_items).await?;

    Response::from_json(&IngestEpisodeResponse {
        source_id: payload.source.id,
        clips_upserted: payload.clips.len(),
        links_upserted: payload.clip_items.len(),
    })
}

pub async fn handle_put_daily_plan(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    if !oauth::authenticate_ingest(&req, &ctx.env).await? {
        return unauthorized();
    }
    let body = req.text().await?;
    let payload: DailyPlanPutRequest = match serde_json::from_str(&body) {
        Ok(p) => p,
        Err(e) => return Response::error(format!("Invalid daily plan payload: {e}"), 400),
    };
    if payload.plan_date.len() != 10 {
        return Response::error("plan_date must be YYYY-MM-DD", 400);
    }
    let db = ctx.env.d1("DB")?;
    db::upsert_daily_plan(
        &db,
        &payload.plan_date,
        &payload.plan_json,
        payload.generated_at,
    )
    .await?;
    Response::from_json(&json!({
        "plan_date": payload.plan_date,
        "staged": true
    }))
}

pub async fn handle_put_fsrs_weights(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    if !oauth::authenticate_ingest(&req, &ctx.env).await? {
        return unauthorized();
    }
    let body = req.text().await?;
    let payload: FsrsWeightsPutRequest = match serde_json::from_str(&body) {
        Ok(p) => p,
        Err(e) => return Response::error(format!("Invalid weights payload: {e}"), 400),
    };
    if payload.weights.len() != 21 || !payload.weights.iter().all(|w| w.is_finite()) {
        return Response::error("weights must contain exactly 21 finite floats", 400);
    }
    let weights_json = serde_json::to_string(&payload.weights)
        .map_err(|e| worker::Error::RustError(e.to_string()))?;
    let db = ctx.env.d1("DB")?;
    db::update_fsrs_weights(&db, &weights_json, Utc::now()).await?;
    Response::from_json(&json!({
        "updated": true,
        "count": payload.weights.len()
    }))
}

pub async fn handle_post_seed(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    if !oauth::authenticate_ingest(&req, &ctx.env).await? {
        return unauthorized();
    }
    let body = req.text().await?;
    let payload: SeedPayload = match serde_json::from_str(&body) {
        Ok(p) => p,
        Err(e) => return Response::error(format!("Invalid seed payload: {e}"), 400),
    };
    let db = ctx.env.d1("DB")?;
    db::upsert_profile(&db, &payload.profile).await?;
    db::upsert_items(&db, &payload.items).await?;
    for feed in &payload.feeds {
        db::upsert_feed(&db, feed).await?;
    }

    Response::from_json(&SeedResponse {
        items_upserted: payload.items.len(),
        feeds_upserted: payload.feeds.len(),
    })
}

pub async fn handle_post_prune(mut req: Request, ctx: RouteContext<()>) -> Result<Response> {
    if !oauth::authenticate_ingest(&req, &ctx.env).await? {
        return unauthorized();
    }
    let body = req.text().await?;
    let payload: PruneRequest = match serde_json::from_str(&body) {
        Ok(p) => p,
        Err(e) => return Response::error(format!("Invalid prune payload: {e}"), 400),
    };
    for cid in &payload.clip_ids {
        if !is_valid_clip_id(cid) {
            return Response::error(format!("Invalid clip_id: {cid}"), 400);
        }
    }

    let bucket = ctx.env.bucket("CLIPS")?;
    for chunk in payload.clip_ids.chunks(500) {
        let keys: Vec<String> = chunk.iter().map(|cid| clip_r2_key(cid)).collect();
        if !keys.is_empty() {
            bucket.delete_multiple(keys).await?;
        }
    }

    let db = ctx.env.d1("DB")?;
    let freed_bytes = db::delete_clips(&db, &payload.clip_ids).await?;
    Response::from_json(&PruneResponse {
        deleted_count: payload.clip_ids.len(),
        freed_bytes,
    })
}
