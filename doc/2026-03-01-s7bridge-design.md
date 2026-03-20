# S7Bridge Design Document
**Date:** 2026-03-01
**Status:** Approved

## Overview

`s7bridge` is a Linux/Unix systemd daemon written in Rust that acts as a gateway between Siemens S7 PLCs (via S7comm) and SCADA systems (via OPC UA). It stores tag and PLC configuration in SQLite and exposes a server-rendered HTML web UI for configuration management.

---

## Constraints & Decisions

| Concern | Decision |
|---|---|
| Platform | Linux/Unix only, deployed as a systemd service |
| Scale | Large — many PLCs, tens of thousands of tags |
| OPC UA role | Server (SCADA clients subscribe to it) |
| Data acquisition | Batched cyclic reads with on-change/deadband filtering |
| Web UI auth | HTTP Basic Auth (bcrypt password hash in config.toml) |
| S7comm library | `s7` crate (pure Rust) |
| OPC UA library | `opcua` crate (pure Rust, server mode) |
| Architecture | Actor model — tokio tasks + message passing |

---

## Architecture

Single binary, one tokio runtime, five concurrent components:

```
┌─────────────────────────────────────────────────────────────────┐
│                         tokio runtime                           │
│                                                                 │
│  ┌──────────┐  ┌──────────┐       ┌───────────────────────┐    │
│  │PLC Actor │  │PLC Actor │  ...  │    Supervisor          │    │
│  │ (s7 poll)│  │ (s7 poll)│       │ (spawn/kill PLC actors)│    │
│  └────┬─────┘  └────┬─────┘       └──────────┬────────────┘    │
│       │             │                         │                 │
│       └──────┬──────┘                         │ reload signals  │
│              ▼  TagUpdate msgs                 │                 │
│        ┌─────────────┐                         │                 │
│        │   TagBus    │◄────────────────────────┘                │
│        │(value cache,│                                          │
│        │ on-change   │                                          │
│        │ filter)     │                                          │
│        └──────┬──────┘                                          │
│               │ filtered updates                                │
│               ▼                                                 │
│        ┌──────────────┐    ┌──────────────────────────┐        │
│        │  OPC UA      │    │  HTTP Config Server       │        │
│        │  Server      │    │  (Axum + Basic Auth)      │        │
│        │  (opcua crate│    │  reads/writes SQLite      │        │
│        │  SCADA subs) │    │  sends reload to Supervisor│       │
│        └──────────────┘    └──────────────────────────┘        │
└─────────────────────────────────────────────────────────────────┘
         ▲                             ▲
    SCADA clients               Admin browser
    (OPC UA subscriptions)      (HTML config UI)
```

### Component Responsibilities

| Component | Responsibility |
|---|---|
| **PLC Actor** | Owns one S7 TCP connection, groups tags by DB number, reads batches via `spawn_blocking` (s7 is sync), sends `TagUpdate` to TagBus. Reconnects with exponential backoff on TCP error. |
| **Supervisor** | Tracks live PLC actors. On config reload, diffs old vs new config — stops/starts only affected actors. |
| **TagBus** | Central aggregator. Maintains `HashMap<TagId, Value>` cache, applies deadband/equality filtering, forwards changes to OPC UA server channel. |
| **OPC UA Server** | Hosts `opcua` server, builds node tree from tag config at startup and on reload, receives updates from TagBus. |
| **HTTP Server** | Axum + Basic Auth middleware, server-rendered HTML (askama templates), reads/writes SQLite via sqlx, notifies Supervisor on config save. |

---

## Data Model

### Static config file — `/etc/s7bridge/config.toml`

```toml
[http]
bind = "0.0.0.0:8080"
username = "admin"
password_hash = "<bcrypt hash>"   # set via `s7bridge --set-password`

[opcua]
endpoint = "opc.tcp://0.0.0.0:4840/s7bridge"
security_mode = "None"

[database]
path = "/var/lib/s7bridge/config.db"

[log]
level = "info"
```

### SQLite schema — `/var/lib/s7bridge/config.db`

```sql
CREATE TABLE plcs (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    name             TEXT NOT NULL,
    ip               TEXT NOT NULL,
    port             INTEGER NOT NULL DEFAULT 102,
    rack             INTEGER NOT NULL DEFAULT 0,
    slot             INTEGER NOT NULL DEFAULT 1,
    poll_interval_ms INTEGER NOT NULL DEFAULT 500,
    enabled          BOOLEAN NOT NULL DEFAULT 1
);

CREATE TABLE tags (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    plc_id   INTEGER NOT NULL REFERENCES plcs(id) ON DELETE CASCADE,
    name     TEXT NOT NULL,           -- OPC UA display name / node id suffix
    s7_db    INTEGER NOT NULL,        -- DB number (0 for M/I/Q areas)
    s7_offset REAL NOT NULL,          -- byte offset (e.g. 0.0, 0.1 for bits)
    s7_type  TEXT NOT NULL,           -- BOOL | INT | DINT | REAL | WORD | DWORD
    deadband REAL NOT NULL DEFAULT 0, -- 0 = any change; >0 = numeric threshold
    enabled  BOOLEAN NOT NULL DEFAULT 1
);
```

### OPC UA Node Hierarchy

```
Objects/
  S7Bridge/
    PLC_<name>/       ← one folder per PLC
      <tag.name>      ← one variable node per tag
```

---

## Data Flow

### Startup Sequence
1. Load `config.toml`, open SQLite, run migrations
2. Start OPC UA server, build node tree from all enabled tags
3. Start HTTP Axum server
4. Supervisor reads all enabled PLCs from SQLite, spawns one PLC Actor per PLC
5. Each PLC Actor connects to its S7 PLC, begins poll loop

### Poll Loop (per PLC Actor)
```
every poll_interval_ms:
  1. Group assigned tags by DB number
  2. spawn_blocking: for each DB group → s7::read_area(db, offset, size)
  3. For each tag value read:
       send TagUpdate { tag_id, raw_value, timestamp } → TagBus channel
  4. On TCP error: log, wait backoff, reconnect (exponential backoff, max 30s)
```

### TagBus Change Detection
```
on TagUpdate received:
  prev = cache.get(tag_id)
  if prev is None
     OR (BOOL/INT/WORD/DWORD: prev != new_value)
     OR (REAL: |prev - new_value| > deadband):
       cache.insert(tag_id, new_value)
       send OpcUaUpdate { node_id, value, timestamp } → OPC UA channel
  else: discard
```

### Config Reload Flow
```
HTTP Server saves to SQLite
  → sends ReloadPlc(plc_id) to Supervisor
Supervisor:
  - PLC new       → spawn new PLC Actor
  - PLC changed   → stop old actor, spawn new one
  - PLC deleted   → stop actor
  - tags only     → send RefreshTags(plc_id) to running actor in-place
OPC UA Server:
  - add/remove/rename nodes to match new tag list
```

### Backpressure
All inter-actor channels are bounded. If a downstream channel is full, the PLC Actor drops the **oldest** pending update (keeping the most recent value) rather than blocking the poll loop.

---

## HTTP Config UI

### Authentication
Axum middleware checks `Authorization: Basic <base64>` on every request. Password stored as bcrypt hash in `config.toml`. Set via `s7bridge --set-password`.

### Routes

| Method | Path | Description |
|---|---|---|
| GET | `/` | Dashboard: PLC list with connection status and tag count |
| GET | `/plcs` | List all PLCs, inline add form |
| POST | `/plcs` | Create PLC |
| GET | `/plcs/{id}/edit` | Edit PLC form |
| POST | `/plcs/{id}` | Update PLC |
| POST | `/plcs/{id}/delete` | Delete PLC + cascade tags |
| GET | `/plcs/{id}/tags` | List tags for PLC, inline add form |
| POST | `/plcs/{id}/tags` | Create tag |
| GET | `/tags/{id}/edit` | Edit tag form |
| POST | `/tags/{id}` | Update tag |
| POST | `/tags/{id}/delete` | Delete tag |
| GET | `/status` | JSON healthcheck (localhost only, no auth) |

### UI Approach
Server-rendered HTML only — no JavaScript framework. Templates use `askama` crate. Single embedded stylesheet. Forms POST to server, redirect on success.

### Template Structure
```
templates/
  base.html
  dashboard.html
  plcs.html
  tags.html
  edit_plc.html
  edit_tag.html
```

---

## Crates

```toml
[dependencies]
tokio             = { version = "1", features = ["full"] }
s7                = "0.1"
opcua             = { version = "0.12", features = ["server"] }
axum              = "0.7"
askama            = "0.12"
sqlx              = { version = "0.7", features = ["sqlite", "runtime-tokio", "migrate"] }
bcrypt            = "0.15"
serde             = { version = "1", features = ["derive"] }
toml              = "0.8"
tracing           = "1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
clap              = { version = "4", features = ["derive"] }
chrono            = { version = "0.4", features = ["serde"] }
```

---

## Project Structure

```
s7bridge/
├── Cargo.toml
├── config.example.toml
├── migrations/
│   └── 001_initial.sql
├── templates/
│   ├── base.html
│   ├── dashboard.html
│   ├── plcs.html
│   ├── tags.html
│   ├── edit_plc.html
│   └── edit_tag.html
├── src/
│   ├── main.rs          ← CLI parsing, startup orchestration
│   ├── config.rs        ← config.toml structs + loader
│   ├── db.rs            ← sqlx pool, migration runner, query fns
│   ├── models.rs        ← Plc, Tag, TagValue structs
│   ├── supervisor.rs    ← Supervisor actor
│   ├── plc_actor.rs     ← PLC poll loop actor
│   ├── tag_bus.rs       ← TagBus change-detection actor
│   ├── opcua_server.rs  ← OPC UA server setup + node management
│   └── http/
│       ├── mod.rs       ← Axum router + auth middleware
│       ├── handlers.rs  ← route handler fns
│       └── forms.rs     ← form input structs
└── systemd/
    └── s7bridge.service
```

---

## Deployment

### Systemd Unit (`systemd/s7bridge.service`)
```ini
[Unit]
Description=S7Bridge PLC-to-OPC-UA gateway
After=network.target

[Service]
Type=simple
User=s7bridge
ExecStart=/usr/local/bin/s7bridge --config /etc/s7bridge/config.toml
Restart=on-failure
RestartSec=5s

[Install]
WantedBy=multi-user.target
```

### Install Steps
```bash
cargo build --release
install -m 755 target/release/s7bridge /usr/local/bin/
useradd -r -s /sbin/nologin s7bridge
mkdir -p /etc/s7bridge /var/lib/s7bridge
chown s7bridge /var/lib/s7bridge
cp config.example.toml /etc/s7bridge/config.toml
s7bridge --set-password
systemctl enable --now s7bridge
```
