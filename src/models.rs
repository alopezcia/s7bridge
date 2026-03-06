// src/models.rs
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Plc {
    pub id: i64,
    pub name: String,
    pub ip: String,
    pub port: i64,
    pub rack: i64,
    pub slot: i64,
    pub poll_interval_ms: i64,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Tag {
    pub id: i64,
    pub plc_id: i64,
    pub name: String,
    pub s7_db: i64,
    pub s7_offset: f64,
    pub s7_type: String,
    pub deadband: f64,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TagValue {
    Bool(bool),
    Int(i16),
    DInt(i32),
    Real(f32),
    Word(u16),
    DWord(u32),
}

#[derive(Debug, Clone)]
pub struct TagUpdate {
    pub tag_id: i64,
    pub value: TagValue,
    pub timestamp: DateTime<Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn tag_value_equality() {
        assert_eq!(TagValue::Bool(true), TagValue::Bool(true));
        assert_ne!(TagValue::Bool(true), TagValue::Bool(false));
        assert_eq!(TagValue::Int(42), TagValue::Int(42));
        assert_eq!(TagValue::Real(1.5), TagValue::Real(1.5));
    }

    #[test]
    fn tag_update_fields() {
        let u = TagUpdate { tag_id: 7, value: TagValue::DInt(100), timestamp:
        Utc::now() };    
        assert_eq!(u.tag_id, 7);
    }
}        
