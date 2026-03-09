// src/http/handlers.rs
use axum::{
    extract::{Form, Path, State},
    response::{Html, IntoResponse, Redirect},
    routing::{get, post},
    Router,
};
use askama::Template;

use crate::db;
use super::{
    forms::{PlcForm, TagForm},
    templates::*,
    AppState,
};

const S7_TYPES: &[&str] = &["BOOL", "INT", "DINT", "REAL", "WORD", "DWORD"];

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(dashboard))
        .route("/plcs", get(list_plcs).post(create_plc))
        .route("/plcs/:id/edit", get(edit_plc_form))
        .route("/plcs/:id", post(update_plc))
        .route("/plcs/:id/delete", post(delete_plc))
        .route("/plcs/:id/tags", get(list_tags).post(create_tag))
        .route("/tags/:id/edit", get(edit_tag_form))
        .route("/tags/:id", post(update_tag))
        .route("/tags/:id/delete", post(delete_tag))
        .route("/status", get(status))
}

async fn dashboard(State(s): State<AppState>) -> impl IntoResponse {
    let plcs = db::get_plcs(&s.db).await.unwrap_or_default();
    let mut rows = vec![];
    for plc in plcs {
        let tags = db::get_tags_for_plc(&s.db, plc.id).await.unwrap_or_default();
        rows.push(PlcRow { plc, tag_count: tags.len() as i64, online: false });
    }
    Html(DashboardTemplate { rows }.render().unwrap())
}

async fn list_plcs(State(s): State<AppState>) -> impl IntoResponse {
    let plcs = db::get_plcs(&s.db).await.unwrap_or_default();
    Html(PlcsTemplate { plcs }.render().unwrap())
}

async fn create_plc(State(s): State<AppState>, Form(f): Form<PlcForm>) -> impl IntoResponse {
    let id = db::insert_plc(&s.db, &f.name, &f.ip, f.port, f.rack, f.slot, f.poll_interval_ms)
        .await.unwrap();
    let _ = s.reload_tx.try_send(super::ReloadMsg::ReloadPlc(id));
    Redirect::to("/plcs")
}

async fn edit_plc_form(State(s): State<AppState>, Path(id): Path<i64>) -> impl IntoResponse {
    let plc = db::get_plc(&s.db, id).await.unwrap();
    Html(EditPlcTemplate { plc }.render().unwrap())
}

async fn update_plc(State(s): State<AppState>, Path(id): Path<i64>, Form(f): Form<PlcForm>) -> impl IntoResponse {
    db::update_plc(&s.db, id, &f.name, &f.ip, f.port, f.rack, f.slot, f.poll_interval_ms, f.is_enabled())
        .await.unwrap();
    let _ = s.reload_tx.try_send(super::ReloadMsg::ReloadPlc(id));
    Redirect::to("/plcs")
}

async fn delete_plc(State(s): State<AppState>, Path(id): Path<i64>) -> impl IntoResponse {
    db::delete_plc(&s.db, id).await.unwrap();
    let _ = s.reload_tx.try_send(super::ReloadMsg::ReloadPlc(id));
    Redirect::to("/plcs")
}

async fn list_tags(State(s): State<AppState>, Path(plc_id): Path<i64>) -> impl IntoResponse {
    let plc = db::get_plc(&s.db, plc_id).await.unwrap();
    let tags = db::get_tags_for_plc(&s.db, plc_id).await.unwrap_or_default();
    Html(TagsTemplate { plc, tags }.render().unwrap())
}

async fn create_tag(State(s): State<AppState>, Path(plc_id): Path<i64>, Form(f): Form<TagForm>) -> impl IntoResponse {
    db::insert_tag(&s.db, plc_id, &f.name, f.s7_db, f.s7_offset, &f.s7_type, f.deadband)
        .await.unwrap();
    let _ = s.reload_tx.try_send(super::ReloadMsg::ReloadPlc(plc_id));
    Redirect::to(&format!("/plcs/{}/tags", plc_id))
}

async fn edit_tag_form(State(s): State<AppState>, Path(tag_id): Path<i64>) -> impl IntoResponse {
    let tag = db::get_tag(&s.db, tag_id).await.unwrap();
    let plc = db::get_plc(&s.db, tag.plc_id).await.unwrap();
    Html(EditTagTemplate { tag, plc, s7_types: S7_TYPES.to_vec() }.render().unwrap())
}

async fn update_tag(State(s): State<AppState>, Path(tag_id): Path<i64>, Form(f): Form<TagForm>) -> impl IntoResponse {
    let tag = db::get_tag(&s.db, tag_id).await.unwrap();
    db::update_tag(&s.db, tag_id, &f.name, f.s7_db, f.s7_offset, &f.s7_type, f.deadband, f.is_enabled())
        .await.unwrap();
    let _ = s.reload_tx.try_send(super::ReloadMsg::ReloadPlc(tag.plc_id));
    Redirect::to(&format!("/plcs/{}/tags", tag.plc_id))
}

async fn delete_tag(State(s): State<AppState>, Path(tag_id): Path<i64>) -> impl IntoResponse {
    let tag = db::get_tag(&s.db, tag_id).await.unwrap();
    db::delete_tag(&s.db, tag_id).await.unwrap();
    let _ = s.reload_tx.try_send(super::ReloadMsg::ReloadPlc(tag.plc_id));
    Redirect::to(&format!("/plcs/{}/tags", tag.plc_id))
}

async fn status() -> impl IntoResponse {
    axum::Json(serde_json::json!({ "status": "ok" }))
}
