// src/db.rs
use anyhow::Result;
use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};
use crate::models::{Plc, Tag};

pub async fn connect(path: &str) -> Result<SqlitePool> {
    let url = if path == ":memory:" {
        "sqlite::memory:".to_string()
    } else {
        format!("sqlite://{}?mode=rwc", path)
    };
    
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&url)
        .await?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

pub async fn get_plcs(pool: &SqlitePool) -> Result<Vec<Plc>> {
    Ok(sqlx::query_as!(Plc, "SELECT * FROM plcs ORDER BY name")
        .fetch_all(pool).await?)
}

pub async fn get_plcs_enabled(pool: &SqlitePool) -> Result<Vec<Plc>> {
    Ok(sqlx::query_as!(Plc, "SELECT * FROM plcs WHERE enabled = 1 ORDER BY name")
        .fetch_all(pool).await?)
}

pub async fn get_plc(pool: &SqlitePool, id: i64) -> Result<Plc> {
    Ok(sqlx::query_as!(Plc, "SELECT * FROM plcs WHERE id = ?", id)
        .fetch_one(pool).await?)
}

pub async fn insert_plc(pool: &SqlitePool, name: &str, ip: &str, port: i64, rack:i64, slot: i64, poll_ms: i64) -> Result<i64> {
    Ok(sqlx::query!("INSERT INTO plcs (name, ip, port, rack, slot, poll_interval_ms) VALUES(?,?,?,?,?,?)",
                        name, ip, port, rack, slot, poll_ms).execute(pool).await?.last_insert_rowid())
}

pub async fn update_plc(pool: &SqlitePool, id: i64, name: &str, ip: &str, port:i64, rack: i64, slot: i64, poll_ms: i64, enabled: bool) -> Result<()> {
    sqlx::query!("UPDATE plcs SET name=?,ip=?,port=?,rack=?,slot=?,poll_interval_ms=?,enabled=? WHERE id=?",
                name, ip, port, rack, slot, poll_ms, enabled, id
    ).execute(pool).await?;
    Ok(())
}

pub async fn delete_plc(pool: &SqlitePool, id: i64) -> Result<()> {
    sqlx::query!("DELETE FROM plcs WHERE id=?", id).execute(pool).await?;
    Ok(())
}

pub async fn get_tags_for_plc(pool: &SqlitePool, plc_id: i64) -> Result<Vec<Tag>>
{
    Ok(sqlx::query_as!(Tag, "SELECT * FROM tags WHERE plc_id=? ORDER BY name", plc_id).fetch_all(pool).await?)
}

pub async fn get_tags_enabled_for_plc(pool: &SqlitePool, plc_id: i64) ->Result<Vec<Tag>> {
    Ok(sqlx::query_as!(Tag, "SELECT * FROM tags WHERE plc_id=? AND enabled=1",plc_id).fetch_all(pool).await?)
}

pub async fn get_tag(pool: &SqlitePool, id: i64) -> Result<Tag> {
    Ok(sqlx::query_as!(Tag, "SELECT * FROM tags WHERE id=?", id).fetch_one(pool).await?)
}

pub async fn insert_tag(pool: &SqlitePool, plc_id: i64, name: &str, s7_db: i64, s7_offset: f64, s7_type: &str, deadband: f64) -> Result<i64> {
    Ok(sqlx::query!("INSERT INTO tags (plc_id, name, s7_db, s7_offset, s7_type, deadband) VALUES (?,?,?,?,?,?)",
                    plc_id, name, s7_db, s7_offset, s7_type, deadband
    ).execute(pool).await?.last_insert_rowid())
}

pub async fn update_tag(pool: &SqlitePool, id: i64, name: &str, s7_db: i64, s7_offset: f64, s7_type: &str, deadband: f64, enabled: bool) -> Result<()> {
    sqlx::query!("UPDATE tags SET name=?,s7_db=?,s7_offset=?,s7_type=?,deadband=?,enabled=? WHERE id=?",
                    name, s7_db, s7_offset, s7_type, deadband, enabled, id
    ).execute(pool).await?;
    Ok(())
}

pub async fn delete_tag(pool: &SqlitePool, id: i64) -> Result<()> {
    sqlx::query!("DELETE FROM tags WHERE id=?", id).execute(pool).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    
    async fn mem_pool() -> SqlitePool {
        connect(":memory:").await.unwrap()
    }

    #[tokio::test]
    async fn insert_and_retrieve_plc() {
        let pool = mem_pool().await;
        let id = insert_plc(&pool, "PLC1", "10.0.0.1", 102, 0, 1,500).await.unwrap();
        let plc = get_plc(&pool, id).await.unwrap();
        assert_eq!(plc.name, "PLC1");
        assert_eq!(plc.ip, "10.0.0.1");
        assert_eq!(plc.port, 102);
    }

    #[tokio::test]
    async fn delete_plc_cascades_tags() {
        let pool = mem_pool().await;
        let plc_id = insert_plc(&pool, "P", "10.0.0.1", 102, 0, 1, 500).await.unwrap();
        insert_tag(&pool, plc_id, "T1", 1, 0.0, "BOOL", 0.0).await.unwrap();
        delete_plc(&pool, plc_id).await.unwrap();
        let tags = get_tags_for_plc(&pool, plc_id).await.unwrap();
        assert!(tags.is_empty());
    }

    #[tokio::test]
    async fn update_plc_changes_fields() {
        let pool = mem_pool().await;
        let id = insert_plc(&pool, "Old", "10.0.0.1", 102, 0, 1, 500).await.unwrap();
        update_plc(&pool, id, "New", "10.0.0.2", 102, 0, 2, 1000, true).await.unwrap();
        let plc = get_plc(&pool, id).await.unwrap();
        assert_eq!(plc.name, "New");
        assert_eq!(plc.slot, 2);
        assert_eq!(plc.poll_interval_ms, 1000);
    }

    #[tokio::test]
    async fn insert_and_retrieve_tag() {
        let pool = mem_pool().await;
        let plc_id = insert_plc(&pool, "P", "10.0.0.1", 102, 0, 1, 500).await.unwrap();
        let tag_id = insert_tag(&pool, plc_id, "Temp", 1, 0.0, "REAL", 0.5).await.unwrap();
        let tag = get_tag(&pool, tag_id).await.unwrap();
        assert_eq!(tag.name, "Temp");
        assert_eq!(tag.s7_type, "REAL");
        assert!((tag.deadband - 0.5).abs() < 0.001);
    }
}