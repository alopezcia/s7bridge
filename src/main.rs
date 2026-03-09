// src/main.rs
mod config;
mod db;
mod http;
mod models;
mod opcua_server;
mod plc_actor;
mod supervisor;
mod tag_bus;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::{collections::HashMap, path::PathBuf};
use tokio::sync::mpsc;

#[derive(Parser)]
#[command(name="s7bridge", about="S7 PLC to OPC UA gateway")]
struct Cli {
    #[arg(long, default_value="/etc/s7bridge/config.toml")]
    config: PathBuf,
    #[command(subcommand)]
    command: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Prompt for password and print bcrypt hash for config.toml
    SetPassword,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    if let Some(Cmd::SetPassword) = cli.command {
        let pass = rpassword::prompt_password("New password: ")?;
        let confirm = rpassword::prompt_password("Confirm: ")?;
        anyhow::ensure!(pass == confirm, "Passwords do not match");
        println!("password_hash = \"{}\"", bcrypt::hash(pass, bcrypt::DEFAULT_COST)?);
        return Ok(());
    }

    let cfg = config::load_config(&cli.config)?;

    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new(&cfg.log.level))
        .init();

    tracing::info!("s7bridge starting");

    let pool = db::connect(&cfg.database.path).await?;

    // Load initial state for OPC UA node tree
    let plcs = db::get_plcs_enabled(&pool).await?;
    let mut plcs_tags = vec![];
    for plc in &plcs {
        let tags = db::get_tags_enabled_for_plc(&pool, plc.id).await?;
        plcs_tags.push((plc.clone(), tags));
    }

    let deadbands: HashMap<i64, f64> = plcs_tags.iter()
        .flat_map(|(_, tags)| tags.iter().map(|t| (t.id, t.deadband)))
        .collect();

    let (bus_tx, bus_rx) = mpsc::channel::<tag_bus::TagBusCmd>(2048);
    let (opc_tx, opc_rx) = mpsc::channel::<tag_bus::OpcUaUpdate>(2048);
    let (reload_tx, reload_rx) = mpsc::channel::<http::ReloadMsg>(64);

    tokio::spawn(tag_bus::run_tag_bus(bus_rx, opc_tx, deadbands));

    let endpoint = cfg.opcua.endpoint.clone();
    tokio::spawn(opcua_server::run_opcua_server(endpoint, plcs_tags, opc_rx));

    let mut supervisor = supervisor::Supervisor::new(pool.clone(), bus_tx);
    supervisor.start_all().await;
    tokio::spawn(async move { supervisor.run(reload_rx).await });

    let state = http::AppState { db: pool, reload_tx };
    let router = http::build_router(state, &cfg);
    let listener = tokio::net::TcpListener::bind(&cfg.http.bind).await?;
    tracing::info!(bind=%cfg.http.bind, "HTTP server listening");
    axum::serve(listener, router).await?;

    Ok(())
}