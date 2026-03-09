// src/plc_actor.rs
use std::{collections::HashMap, time::Duration};
use async_trait::async_trait;
use chrono::Utc;
use tokio::{sync::mpsc, time::sleep};
use crate::{models::{Tag, TagUpdate, TagValue}, tag_bus::TagBusCmd};

#[async_trait]
pub trait S7Client: Send + Sync {
    async fn read_db(&self, db: i32, offset: i32, size: i32) -> anyhow::Result<Vec<u8>>;
}

pub fn type_size(s7_type: &str) -> i32 {
    match s7_type { "BOOL" => 1, "INT"|"WORD" => 2, _ => 4 }
}

pub fn parse_value(data: &[u8], offset_in_block: i32, s7_type: &str, bit: u8) -> TagValue {
    let i = offset_in_block as usize;
    let get = |n: usize| data.get(n).copied().unwrap_or(0);
    match s7_type {
        "BOOL"  => TagValue::Bool((get(i) >> bit) & 1 == 1),
        "INT"   => TagValue::Int(i16::from_be_bytes([get(i), get(i+1)])),
        "DINT"  => TagValue::DInt(i32::from_be_bytes([get(i),get(i+1),get(i+2),get(i+3)])),
        "REAL"  => TagValue::Real(f32::from_be_bytes([get(i),get(i+1),get(i+2),get(i+3)])),
        "WORD"  => TagValue::Word(u16::from_be_bytes([get(i), get(i+1)])),
        "DWORD" => TagValue::DWord(u32::from_be_bytes([get(i),get(i+1),get(i+2),get(i+3)])),
        _       => TagValue::Bool(false),
    }
}

struct DbGroup { db: i32, base: i32, end: i32, tags: Vec<Tag> }

fn group_by_db(tags: &[Tag]) -> Vec<DbGroup> {
    let mut map: HashMap<i64, Vec<Tag>> = HashMap::new();
    for t in tags { map.entry(t.s7_db).or_default().push(t.clone()); }
    map.into_values().map(|tags| {
        let base = tags.iter().map(|t| t.s7_offset as i32).min().unwrap_or(0);
        let end  = tags.iter().map(|t| t.s7_offset as i32 + type_size(&t.s7_type)).max().unwrap_or(1);
        DbGroup { db: tags[0].s7_db as i32, base, end, tags }
    }).collect()
}

#[derive(Debug)]
pub enum PlcActorCmd { RefreshTags(Vec<Tag>), Stop }

pub async fn run_plc_actor<C: S7Client + 'static>(
    plc_id: i64,
    mut tags: Vec<Tag>,
    interval: Duration,
    client: C,
    bus_tx: mpsc::Sender<TagBusCmd>,
    mut cmd_rx: mpsc::Receiver<PlcActorCmd>,
) {
    loop {
        for g in group_by_db(&tags) {
            let size = g.end - g.base;
            match client.read_db(g.db, g.base, size).await {
                Ok(data) => {
                    for tag in &g.tags {
                        if !tag.enabled { continue; }
                        let rel = tag.s7_offset as i32 - g.base;
                        let bit = ((tag.s7_offset.fract() * 10.0).round() as u8).min(7);
                        let val = parse_value(&data, rel, &tag.s7_type, bit);
                        let _ = bus_tx.send(TagBusCmd::Update(TagUpdate {
                            tag_id: tag.id, value: val, timestamp: Utc::now(),
                        })).await;
                    }
                }
                Err(e) => tracing::warn!(plc_id, db=g.db, %e, "S7 read error"),
            }
        }
        tokio::select! {
            _ = sleep(interval) => {}
            cmd = cmd_rx.recv() => match cmd {
                Some(PlcActorCmd::RefreshTags(t)) => tags = t,
                Some(PlcActorCmd::Stop) | None => break,
            }
        }
    }
    tracing::info!(plc_id, "PLC actor stopped");
}

// ── Real S7 client (fill in after reading s7 crate docs) ─────────────────────
pub struct RealS7Client {
    // TODO: add s7 crate connection fields
    pub ip: String,
    pub rack: i32,
    pub slot: i32,
}

impl RealS7Client {
    pub fn connect(ip: &str, rack: i32, slot: i32) -> anyhow::Result<Self> {
        // TODO: use s7 crate to open TCP connection
        // Reference: https://docs.rs/s7
        Ok(Self { ip: ip.to_string(), rack, slot })
    }
}

#[async_trait]
impl S7Client for RealS7Client {
    async fn read_db(&self, db: i32, offset: i32, size: i32) -> anyhow::Result<Vec<u8>> {
        // TODO: use spawn_blocking + s7 crate synchronous read
        // Example structure:
        // let ip = self.ip.clone();
        // tokio::task::spawn_blocking(move || {
        //     let mut client = s7::Client::new(ip, rack, slot)?;
        //     client.db_read(db, offset, size)
        // }).await?
        todo!("implement with s7 crate — see https://docs.rs/s7")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    struct MockClient(Vec<u8>);

    #[async_trait]
    impl S7Client for MockClient {
        async fn read_db(&self, _db: i32, _off: i32, _sz: i32) -> anyhow::Result<Vec<u8>> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn parse_bool_bit0_set() {
        assert_eq!(parse_value(&[0x01], 0, "BOOL", 0), TagValue::Bool(true));
    }

    #[test]
    fn parse_bool_bit1_clear() {
        assert_eq!(parse_value(&[0x01], 0, "BOOL", 1), TagValue::Bool(false));
    }

    #[test]
    fn parse_int_big_endian() {
        assert_eq!(parse_value(&[0x00, 0x2A], 0, "INT", 0), TagValue::Int(42));
    }

    #[test]
    fn parse_real() {
        let b = 3.14f32.to_be_bytes();
        match parse_value(&b, 0, "REAL", 0) {
            TagValue::Real(v) => assert!((v - 3.14).abs() < 0.001),
            _ => panic!("expected Real"),
        }
    }

    #[test]
    fn group_by_db_separates_dbs() {
        let make_tag = |id, db| Tag { id, plc_id:1, name:"t".into(), s7_db:db, s7_offset:0.0, s7_type:"BOOL".into(), deadband:0.0, enabled:true };
        let tags = vec![make_tag(1,1), make_tag(2,1), make_tag(3,2)];
        assert_eq!(group_by_db(&tags).len(), 2);
    }

    #[tokio::test]
    async fn actor_sends_update_to_bus() {
        let client = MockClient(vec![0x01, 0x00]);
        let (bus_tx, mut bus_rx) = mpsc::channel(8);
        let (cmd_tx, cmd_rx) = mpsc::channel(4);
        let tag = Tag { id:1, plc_id:1, name:"t".into(), s7_db:1, s7_offset:0.0, s7_type:"BOOL".into(), deadband:0.0, enabled:true };
        tokio::spawn(run_plc_actor(1, vec![tag], Duration::from_millis(50), client, bus_tx, cmd_rx));
        let msg = bus_rx.recv().await.unwrap();
        assert!(matches!(msg, TagBusCmd::Update(u) if u.tag_id == 1 && u.value == TagValue::Bool(true)));
        let _ = cmd_tx.send(PlcActorCmd::Stop).await;
    }
}
