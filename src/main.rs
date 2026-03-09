mod config;
mod db;
mod models;
mod http;
mod tag_bus;
mod plc_actor;
mod opcua_server;
mod supervisor;

use sqlx::sqlite::SqlitePoolOptions;

#[tokio::main]
async fn main() -> Result<(), sqlx::Error> {
    // Conexión al archivo definido en tu .env o directamente:
    let pool = SqlitePoolOptions::new()
        .connect("sqlite://dev.db")
        .await?;

    // Crear una tabla simple si no existe
    sqlx::query("CREATE TABLE IF NOT EXISTS usuarios (id INTEGER PRIMARY KEY, nombre TEXT)")
        .execute(&pool)
        .await?;

    println!("¡Conexión a SQLite exitosa!");
    Ok(())
}