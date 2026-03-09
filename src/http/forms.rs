// src/http/forms.rs
use serde::Deserialize;

#[derive(Deserialize)]
pub struct PlcForm {
    pub name: String,
    pub ip: String,
    #[serde(default = "default_port")]  pub port: i64,
    #[serde(default)]                   pub rack: i64,
    #[serde(default = "default_slot")]  pub slot: i64,
    #[serde(default = "default_poll")]  pub poll_interval_ms: i64,
    pub enabled: Option<String>,
}
impl PlcForm {
    pub fn is_enabled(&self) -> bool { self.enabled.as_deref() == Some("on") }
}
fn default_port() -> i64 { 102 }
fn default_slot() -> i64 { 1 }
fn default_poll() -> i64 { 500 }

#[derive(Deserialize)]
pub struct TagForm {
    pub name: String,
    pub s7_db: i64,
    pub s7_offset: f64,
    pub s7_type: String,
    #[serde(default)] pub deadband: f64,
    pub enabled: Option<String>,
}
impl TagForm {
    pub fn is_enabled(&self) -> bool { self.enabled.as_deref() == Some("on") }
}