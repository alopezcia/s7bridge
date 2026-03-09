// src/supervisor.rs
use std::collections::HashMap;
use sqlx::SqlitePool;
use tokio::{sync::mpsc, task::JoinHandle};
use std::time::Duration;

use crate::{
    db,
    http::ReloadMsg,
    plc_actor::{PlcActorCmd, RealS7Client, run_plc_actor},
    tag_bus::TagBusCmd,
};

struct PlcEntry {
    cmd_tx: mpsc::Sender<PlcActorCmd>,
    _handle: JoinHandle<()>,
}

pub struct Supervisor {
    actors: HashMap<i64, PlcEntry>,
    db: SqlitePool,
    bus_tx: mpsc::Sender<TagBusCmd>,
}

impl Supervisor {
    pub fn new(db: SqlitePool, bus_tx: mpsc::Sender<TagBusCmd>) -> Self {
        Self { actors: HashMap::new(), db, bus_tx }
    }

    pub async fn start_all(&mut self) {
        let plcs = db::get_plcs_enabled(&self.db).await.unwrap_or_default();
        for plc in plcs { self.start_plc(plc.id).await; }
    }

    pub async fn start_plc(&mut self, plc_id: i64) {
        if self.actors.contains_key(&plc_id) { return; }
        let Ok(plc) = db::get_plc(&self.db, plc_id).await else { return; };
        if !plc.enabled { return; }
        let Ok(tags) = db::get_tags_enabled_for_plc(&self.db, plc_id).await else { return; };

        for tag in &tags {
            let _ = self.bus_tx.try_send(TagBusCmd::SetDeadband { tag_id: tag.id, deadband: tag.deadband });
        }

        let client = match RealS7Client::connect(&plc.ip, plc.rack as i32, plc.slot as i32) {
            Ok(c) => c,
            Err(e) => { tracing::error!(plc_id, %e, "connect failed"); return; }
        };

        let (cmd_tx, cmd_rx) = mpsc::channel(8);
        let bus_tx = self.bus_tx.clone();
        let poll = Duration::from_millis(plc.poll_interval_ms as u64);
        let handle = tokio::spawn(run_plc_actor(plc_id, tags, poll, client, bus_tx, cmd_rx));
        self.actors.insert(plc_id, PlcEntry { cmd_tx, _handle: handle });
        tracing::info!(plc_id, name=%plc.name, "PLC actor started");
    }

    pub async fn stop_plc(&mut self, plc_id: i64) {
        if let Some(e) = self.actors.remove(&plc_id) {
            let _ = e.cmd_tx.send(PlcActorCmd::Stop).await;
            tracing::info!(plc_id, "PLC actor stopped");
        }
    }

    pub async fn reload_plc(&mut self, plc_id: i64) {
        self.stop_plc(plc_id).await;
        if let Ok(plc) = db::get_plc(&self.db, plc_id).await {
            if plc.enabled { self.start_plc(plc_id).await; }
        }
    }

    pub async fn run(&mut self, mut reload_rx: mpsc::Receiver<ReloadMsg>) {
        while let Some(msg) = reload_rx.recv().await {
            match msg {
                ReloadMsg::ReloadPlc(id) => self.reload_plc(id).await,
                ReloadMsg::ReloadAll => {
                    let ids: Vec<i64> = self.actors.keys().copied().collect();
                    for id in ids { self.stop_plc(id).await; }
                    self.start_all().await;
                }
            }
        }
    }
}
