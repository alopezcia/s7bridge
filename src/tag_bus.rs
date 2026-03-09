// src/tag_bus.rs
use std::collections::HashMap;
use chrono::{DateTime, Utc};
use tokio::sync::mpsc;
use crate::models::{TagUpdate, TagValue};

#[derive(Debug, Clone)]
pub struct OpcUaUpdate {
    pub tag_id: i64,
    pub value: TagValue,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug)]
pub enum TagBusCmd {
    Update(TagUpdate),
    SetDeadband { tag_id: i64, deadband: f64 },
    RemoveTag(i64),
}

struct TagState {
    last_value: TagValue,
    deadband: f64,
}

fn changed(state: &TagState, new: &TagValue) -> bool {
    match (&state.last_value, new) {
        (TagValue::Real(old), TagValue::Real(n)) => (old - n).abs() > state.deadband as f32,
        (old, n) => old != n,
    }
}

pub async fn run_tag_bus(
    mut rx: mpsc::Receiver<TagBusCmd>,
    opc_tx: mpsc::Sender<OpcUaUpdate>,
    initial_deadbands: HashMap<i64, f64>,
) {
    let mut cache: HashMap<i64, TagState> = HashMap::new();
    for (id, db) in &initial_deadbands {
        cache.insert(*id, TagState { last_value: TagValue::Bool(false), deadband: *db });
    }

    while let Some(cmd) = rx.recv().await {
        match cmd {
            TagBusCmd::Update(u) => {
                let publish = match cache.get(&u.tag_id) {
                    None => true,
                    Some(s) => changed(s, &u.value),
                };
                if publish {
                    let _ = opc_tx.try_send(OpcUaUpdate {
                        tag_id: u.tag_id,
                        value: u.value.clone(),
                        timestamp: u.timestamp,
                    });
                }
                let db = cache.get(&u.tag_id).map(|s| s.deadband).unwrap_or(0.0);
                cache.insert(u.tag_id, TagState { last_value: u.value, deadband: db });
            }
            TagBusCmd::SetDeadband { tag_id, deadband } => {
                if let Some(s) = cache.get_mut(&tag_id) {
                    s.deadband = deadband;
                } else {
                    cache.insert(tag_id, TagState { last_value: TagValue::Bool(false), deadband });
                }
            }
            TagBusCmd::RemoveTag(id) => { cache.remove(&id); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn upd(tag_id: i64, v: TagValue) -> TagUpdate {
        TagUpdate { tag_id, value: v, timestamp: Utc::now() }
    }

    #[tokio::test]
    async fn first_value_published() {
        let (tx, rx) = mpsc::channel(8);
        let (opc_tx, mut opc_rx) = mpsc::channel(8);
        tokio::spawn(run_tag_bus(rx, opc_tx, HashMap::new()));
        tx.send(TagBusCmd::Update(upd(1, TagValue::Bool(false)))).await.unwrap();
        let u = opc_rx.recv().await.unwrap();
        assert_eq!(u.tag_id, 1);
    }

    #[tokio::test]
    async fn duplicate_bool_not_published() {
        let (tx, rx) = mpsc::channel(8);
        let (opc_tx, mut opc_rx) = mpsc::channel(8);
        tokio::spawn(run_tag_bus(rx, opc_tx, HashMap::new()));
        tx.send(TagBusCmd::Update(upd(1, TagValue::Bool(true)))).await.unwrap();
        tx.send(TagBusCmd::Update(upd(1, TagValue::Bool(true)))).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert!(opc_rx.recv().await.is_some());
        assert!(opc_rx.try_recv().is_err()); // second not published
    }

    #[tokio::test]
    async fn real_within_deadband_suppressed() {
        let (tx, rx) = mpsc::channel(8);
        let (opc_tx, mut opc_rx) = mpsc::channel(8);
        tokio::spawn(run_tag_bus(rx, opc_tx, HashMap::new()));
        tx.send(TagBusCmd::SetDeadband { tag_id: 1, deadband: 1.0 }).await.unwrap();
        tx.send(TagBusCmd::Update(upd(1, TagValue::Real(10.0)))).await.unwrap();
        tx.send(TagBusCmd::Update(upd(1, TagValue::Real(10.4)))).await.unwrap(); // delta 0.4 < 1.0
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert!(opc_rx.recv().await.is_some());    // first
        assert!(opc_rx.try_recv().is_err());        // second suppressed
    }

    #[tokio::test]
    async fn real_outside_deadband_published() {
        let (tx, rx) = mpsc::channel(8);
        let (opc_tx, mut opc_rx) = mpsc::channel(8);
        tokio::spawn(run_tag_bus(rx, opc_tx, HashMap::new()));
        tx.send(TagBusCmd::SetDeadband { tag_id: 1, deadband: 1.0 }).await.unwrap();
        tx.send(TagBusCmd::Update(upd(1, TagValue::Real(10.0)))).await.unwrap();
        tx.send(TagBusCmd::Update(upd(1, TagValue::Real(12.0)))).await.unwrap(); // delta 2.0 > 1.0
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        let _first = opc_rx.recv().await.unwrap();
        let second = opc_rx.recv().await.unwrap();
        assert!(matches!(second.value, TagValue::Real(v) if (v - 12.0).abs() < 0.01));
    }
}
