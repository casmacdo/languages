mod db;
mod ingest;
mod mcp;
mod oauth;
mod player;

use serde_json::json;
use worker::{event, Context, Env, Headers, Method, Request, Response, Result, Router};

fn apply_cors(resp: Response) -> Result<Response> {
    let status = resp.status_code();
    let headers = Headers::new();
    for (k, v) in resp.headers().entries() {
        let _ = headers.append(&k, &v);
    }
    headers.set("Access-Control-Allow-Origin", "*")?;
    headers.set(
        "Access-Control-Allow-Methods",
        "GET, POST, PUT, DELETE, HEAD, OPTIONS",
    )?;
    headers.set(
        "Access-Control-Allow-Headers",
        "Authorization, Content-Type, Accept, Mcp-Session-Id, MCP-Protocol-Version",
    )?;
    headers.set("Access-Control-Expose-Headers", "WWW-Authenticate")?;
    let (_, body) = resp.into_parts();
    Ok(Response::from_body(body)?
        .with_status(status)
        .with_headers(headers))
}

#[event(fetch)]
pub async fn main(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    if req.method() == Method::Options {
        let headers = Headers::new();
        let resp = Response::empty()?.with_status(204).with_headers(headers);
        return apply_cors(resp);
    }

    let router = Router::new()
        // OAuth 2.1 + PKCE + DCR + Discovery
        .get_async(
            "/.well-known/oauth-protected-resource",
            oauth::handle_protected_resource,
        )
        .get_async(
            "/.well-known/oauth-protected-resource/mcp",
            oauth::handle_protected_resource,
        )
        .get_async(
            "/.well-known/oauth-authorization-server",
            oauth::handle_auth_server_metadata,
        )
        .post_async("/oauth/register", oauth::handle_register)
        .get_async("/oauth/authorize", oauth::handle_authorize_get)
        .post_async("/oauth/authorize", oauth::handle_authorize_post)
        .post_async("/oauth/token", oauth::handle_token)
        // Streamable HTTP Remote MCP
        .post_async("/mcp", mcp::handle_mcp_post)
        .get("/mcp", mcp::handle_mcp_get)
        .delete("/mcp", mcp::handle_mcp_delete)
        // Ingest & Sync API (Bearer INGEST_API_KEY)
        .get_async("/api/ingest/state", ingest::handle_get_state)
        .put_async("/api/ingest/clips/:clip_id", ingest::handle_put_clip)
        .post_async("/api/ingest/episodes", ingest::handle_post_episodes)
        .put_async("/api/ingest/daily-plan", ingest::handle_put_daily_plan)
        .put_async("/api/ingest/fsrs-weights", ingest::handle_put_fsrs_weights)
        .post_async("/api/ingest/seed", ingest::handle_post_seed)
        .post_async("/api/ingest/prune", ingest::handle_post_prune)
        // Shadowing Player + Player API
        .get_async("/", player::handle_player_page)
        .get_async("/player", player::handle_player_page)
        .get_async("/player/", player::handle_player_page)
        .post_async("/api/player/login", oauth::handle_player_login)
        .post_async("/api/player/logout", oauth::handle_player_logout)
        .get_async("/api/player/daily", player::handle_player_daily)
        .get_async("/api/player/audio/:clip_id", player::handle_player_audio)
        .head_async(
            "/api/player/audio/:clip_id",
            player::handle_player_audio_head,
        )
        .post_async("/api/player/outcome", player::handle_player_outcome)
        .get_async("/health", |_, _| async {
            Response::from_json(&json!({ "status": "ok" }))
        });

    match router.run(req, env).await {
        Ok(resp) => apply_cors(resp),
        Err(err) => {
            worker::console_error!("Worker error: {err}");
            let resp = Response::from_json(&json!({
                "error": "internal_server_error",
                "message": err.to_string()
            }))?
            .with_status(500);
            apply_cors(resp)
        }
    }
}
