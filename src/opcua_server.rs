// src/opcua_server.rs
use std::collections::HashMap;
use tokio::sync::mpsc;
use crate::models::{Plc, Tag};
use crate::tag_bus::OpcUaUpdate;

pub async fn run_opcua_server(
    endpoint: String,
    plcs_tags: Vec<(Plc, Vec<Tag>)>,
    mut update_rx: mpsc::Receiver<OpcUaUpdate>,
) {
    // TODO: replace this stub after reading opcua crate docs:
    //
    // 1. Build server:
    //    let server = opcua::server::ServerBuilder::new()
    //        .application_name("S7Bridge")
    //        .application_uri("urn:s7bridge")
    //        .endpoint("", opcua::server::config::ServerEndpoint::new_none("/", &[...]))
    //        .server().unwrap();
    //
    // 2. Populate node tree in address_space:
    //    let node_map = build_nodes(&server.address_space(), &plcs_tags);
    //
    // 3. Spawn update task:
    //    tokio::spawn(async move {
    //        while let Some(upd) = update_rx.recv().await {
    //            if let Some(node_id) = node_map.get(&upd.tag_id) {
    //                // set node value via address_space
    //            }
    //        }
    //    });
    //
    // 4. Run server (blocking until shutdown):
    //    server.run();

    tracing::info!(%endpoint, "OPC UA server stub — implement after reading opcua crate docs");
    // Keep task alive
    loop { tokio::time::sleep(std::time::Duration::from_secs(3600)).await; }
}