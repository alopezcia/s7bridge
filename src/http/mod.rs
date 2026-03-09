// src/http/mod.rs
pub mod auth;
pub mod forms;
pub mod handlers;
pub mod templates;

use axum::{middleware, Router};
use sqlx::SqlitePool;
use tokio::sync::mpsc;

use crate::config::AppConfig;
use auth::{basic_auth_middleware, AuthConfig};

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub reload_tx: mpsc::Sender<ReloadMsg>,
}

#[derive(Debug)]
pub enum ReloadMsg {
    ReloadPlc(i64),
    ReloadAll,
}

pub fn build_router(state: AppState, config: &AppConfig) -> Router {
    let auth_cfg = AuthConfig {
        username: config.http.username.clone(),
        password_hash: config.http.password_hash.clone(),
    };
    handlers::routes()
        .layer(middleware::from_fn_with_state(auth_cfg, basic_auth_middleware))
        .with_state(state)
}