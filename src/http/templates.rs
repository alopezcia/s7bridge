// src/http/templates.rs
use crate::models::{Plc, Tag};
use askama::Template;

pub struct PlcRow {
    pub plc: Plc,
    pub tag_count: i64,
    pub online: bool,
}

#[derive(Template)]
#[template(path = "dashboard.html")]
pub struct DashboardTemplate {
    pub rows: Vec<PlcRow>,
}

#[derive(Template)]
#[template(path = "plcs.html")]
pub struct PlcsTemplate {
    pub plcs: Vec<Plc>,
}

#[derive(Template)]
#[template(path = "edit_plc.html")]
pub struct EditPlcTemplate {
    pub plc: Plc,
}

#[derive(Template)]
#[template(path = "tags.html")]
pub struct TagsTemplate {
    pub plc: Plc,
    pub tags: Vec<Tag>,
}

#[derive(Template)]
#[template(path = "edit_tag.html")]
pub struct EditTagTemplate {
    pub tag: Tag,
    pub plc: Plc,
    pub s7_types: Vec<&'static str>,
}
