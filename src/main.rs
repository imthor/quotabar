mod adapters;
mod setup;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    io::IsTerminal as _,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;
use tiny_http::{Header, Method, Request, Response, Server};
/// Collector polling interval; history keeps at most one sample per interval.
const INTERVAL: i64 = 300;
/// Run totals are grouped into 15-minute slots so every UTC offset maps to whole local hours.
const RUN_SLOT: i64 = 900;
/// Requests served at once. A client that stops reading only holds its own slot.
const MAX_REQUESTS: usize = 32;
#[derive(Deserialize)]
struct Config {
    host: String,
    port: u16,
    clients: Vec<String>,
    accounts: BTreeMap<String, String>,
    #[serde(default)]
    origins: Vec<String>,
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}
fn db(path: impl AsRef<Path>) -> Connection {
    open_db(path, true, Duration::from_secs(5)).unwrap()
}
fn open_db(path: impl AsRef<Path>, create: bool, busy: Duration) -> rusqlite::Result<Connection> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let mut c = Connection::open_with_flags(path, flags)?;
    c.busy_timeout(busy)?;
    c.execute_batch("PRAGMA synchronous=NORMAL; PRAGMA cache_size=-512;")?;
    let version = |c: &Connection| c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
    if version(&c)? < 1 {
        c.execute_batch("PRAGMA journal_mode=WAL;")?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS samples(p TEXT,a TEXT,t INTEGER,data TEXT,PRIMARY KEY(p,a,t));
 CREATE TABLE IF NOT EXISTS events(p TEXT,a TEXT,t INTEGER,id TEXT,model TEXT NOT NULL DEFAULT '',PRIMARY KEY(p,a,id));
 CREATE INDEX IF NOT EXISTS chronological ON events(t);",
        )?;
        let has_model = tx
            .prepare("SELECT 1 FROM pragma_table_info('events') WHERE name='model'")?
            .exists([])?;
        if !has_model {
            tx.execute_batch("ALTER TABLE events ADD COLUMN model TEXT NOT NULL DEFAULT ''")?;
        }
        tx.execute_batch("PRAGMA user_version=1;")?;
        tx.commit()?;
    }
    Ok(c)
}
fn sanitize_model(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect()
}
fn extract_model(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return sanitize_model(s);
    }
    for key in ["display_name", "id", "name"] {
        if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
            let clean = sanitize_model(s);
            if !clean.is_empty() {
                return clean;
            }
        }
    }
    String::new()
}
fn normalize_hex_id(raw: &str) -> Option<String> {
    let id = raw.replace('-', "").to_ascii_lowercase();
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(id)
}
fn save(c: &Connection, p: &str, a: &str, t: i64, rows: &Value) -> rusqlite::Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO samples VALUES(?,?,?,?)",
        params![p, a, t, rows.to_string()],
    )?;
    Ok(())
}
/// Save from a source that fires far more often than the collector polls (the Claude Code status
/// line): skip unchanged readings under a minute old and keep one sample per interval.
fn save_frequent(c: &Connection, p: &str, a: &str, t: i64, rows: &Value) -> rusqlite::Result<()> {
    let last: Option<(i64, String)> = c
        .query_row(
            "SELECT t,data FROM samples WHERE p=? AND a=? ORDER BY t DESC LIMIT 1",
            [p, a],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    if let Some((at, data)) = last.filter(|(at, _)| *at <= t) {
        let rows = rows.to_string();
        if t - at < 60 && data == rows {
            return Ok(());
        }
        if at / INTERVAL == t / INTERVAL {
            c.execute(
                "UPDATE OR REPLACE samples SET t=?,data=? WHERE p=? AND a=? AND t=?",
                params![t, rows, p, a, at],
            )?;
            return Ok(());
        }
    }
    save(c, p, a, t, rows)
}
fn prune(c: &Connection, t: i64) -> rusqlite::Result<()> {
    c.execute("DELETE FROM samples WHERE t<?", [t - 30 * 86400])?;
    c.execute("DELETE FROM events WHERE t<?", [t - 366 * 86400])?;
    Ok(())
}
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        if let Some(v) = hex {
            out.push(v);
            i += 3;
        } else {
            out.push(if b[i] == b'+' { b' ' } else { b[i] });
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn quoted(s: &str) -> String {
    Value::from(s).to_string()
}
/// Answer an API route as JSON text. Rows are written straight into the output, so a large reply
/// never exists as a tree in memory.
fn query(c: &Connection, cfg: &Config, path: &str) -> String {
    let t = now();
    let (route, args) = path.split_once('?').unwrap_or((path, ""));
    let arg = |name: &str| {
        args.split('&')
            .filter_map(|x| x.split_once('='))
            .find(|x| x.0 == name)
            .map(|x| percent_decode(x.1))
    };
    let days = arg("days")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(7)
        .clamp(1, 30);
    let (provider, account) = (arg("provider"), arg("account"));
    let (pool, bucket) = (arg("pool"), arg("bucket"));
    let mut out = format!(
        "{{\"schema\":1,\"host\":{},\"time\":{t},\"demo\":\"\",\"data\":[",
        quoted(&cfg.host)
    );
    let start = out.len();
    for (p, a) in &cfg.accounts {
        if matches!(route, "history" | "series")
            && (provider.as_ref().is_some_and(|v| v != p)
                || account.as_ref().is_some_and(|v| v != a))
        {
            continue;
        }
        let head = format!("{{\"provider\":{},\"account\":{}", quoted(p), quoted(a));
        let res = match route {
            "activity" => write_activity(c, &mut out, &head, p, a, t),
            "runs" => write_runs(c, &mut out, &head, p, a, t),
            "history" => write_history(
                c,
                &mut out,
                &head,
                p,
                a,
                t - days * 86400,
                bucket.as_deref(),
            ),
            "series" => write_series(
                c,
                &mut out,
                (p, a),
                pool.as_deref().unwrap_or("default"),
                bucket.as_deref().unwrap_or(""),
                t - days * 86400,
                days * INTERVAL,
            ),
            "snapshot" => write_snapshot(c, &mut out, &head, p, a, t),
            _ => Ok(()),
        };
        res.unwrap();
    }
    if out.len() > start {
        out.pop(); // trailing comma
    }
    out.push_str("]}");
    out
}
fn write_activity(
    c: &Connection,
    out: &mut String,
    head: &str,
    p: &str,
    a: &str,
    t: i64,
) -> rusqlite::Result<()> {
    let mut q = c.prepare(
        "SELECT t,id,model FROM events WHERE p=? AND a=? AND t>=? ORDER BY t DESC LIMIT 50000",
    )?;
    let mut rows = q.query(params![p, a, t - 366 * 86400])?;
    while let Some(r) = rows.next()? {
        let _ = write!(
            out,
            "{head},\"time\":{},\"id\":{},\"model\":{}}},",
            r.get::<_, i64>(0)?,
            quoted(r.get_ref(1)?.as_str()?),
            quoted(r.get_ref(2)?.as_str()?)
        );
    }
    Ok(())
}
/// Run totals per model as a flat [slot, count, slot, count, ...] list.
fn write_runs(
    c: &Connection,
    out: &mut String,
    head: &str,
    p: &str,
    a: &str,
    t: i64,
) -> rusqlite::Result<()> {
    let mut q = c.prepare(
        "SELECT model,t/?,COUNT(*) FROM events WHERE p=? AND a=? AND t>=? GROUP BY 1,2 ORDER BY 1,2",
    )?;
    let mut rows = q.query(params![RUN_SLOT, p, a, t - 366 * 86400])?;
    let mut current: Option<String> = None;
    while let Some(r) = rows.next()? {
        let model = r.get_ref(0)?.as_str()?;
        if current.as_deref() == Some(model) {
            out.push(',');
        } else {
            if current.is_some() {
                out.push_str("]},");
            }
            let _ = write!(out, "{head},\"model\":{},\"runs\":[", quoted(model));
            current = Some(model.to_string());
        }
        let _ = write!(out, "{},{}", r.get::<_, i64>(1)?, r.get::<_, i64>(2)?);
    }
    if current.is_some() {
        out.push_str("]},");
    }
    Ok(())
}
fn write_history(
    c: &Connection,
    out: &mut String,
    head: &str,
    p: &str,
    a: &str,
    from: i64,
    bucket: Option<&str>,
) -> rusqlite::Result<()> {
    // Databases written before v0.1.6 can hold a Claude sample every few seconds, so reduce to
    // the newest per interval (SQLite returns the row that supplied MAX).
    let mut q = c.prepare(
        "SELECT MAX(t),data FROM samples WHERE p=? AND a=? AND t>=? AND data!='null' GROUP BY t/? ORDER BY 1 DESC",
    )?;
    let mut rows = q.query(params![p, a, from, INTERVAL])?;
    while let Some(r) = rows.next()? {
        let data = r.get_ref(1)?.as_str()?;
        let filtered = bucket.map(|id| {
            let mut windows: Value = serde_json::from_str(data).unwrap_or_else(|_| json!([]));
            if let Some(list) = windows.as_array_mut() {
                list.retain(|w| w["id"] == id);
            }
            windows.to_string()
        });
        let _ = write!(
            out,
            "{head},\"observed\":{},\"windows\":{},\"status\":\"ok\"}},",
            r.get::<_, i64>(0)?,
            filtered.as_deref().unwrap_or(data)
        );
    }
    Ok(())
}
/// One window as [time, left, reset] points: the last reading per step, always splitting at resets.
fn write_series(
    c: &Connection,
    out: &mut String,
    (p, a): (&str, &str),
    pool: &str,
    bucket: &str,
    from: i64,
    step: i64,
) -> rusqlite::Result<()> {
    #[derive(Deserialize)]
    struct Window {
        pool: String,
        id: String,
        left: f64,
        reset: Option<i64>,
    }
    let mut q = c.prepare(
        "SELECT t,data FROM samples WHERE p=? AND a=? AND t>=? AND data!='null' ORDER BY t",
    )?;
    let mut rows = q.query(params![p, a, from])?;
    let mut last: Option<(i64, f64, Option<i64>)> = None;
    let mut emit = |(t, left, reset): (i64, f64, Option<i64>)| {
        let _ = write!(out, "[{t},{left},{}],", Value::from(reset));
    };
    while let Some(r) = rows.next()? {
        let Some(w) = serde_json::from_str::<Vec<Window>>(r.get_ref(1)?.as_str()?)
            .ok()
            .and_then(|ws| ws.into_iter().find(|w| w.id == bucket && w.pool == pool))
        else {
            continue;
        };
        let point = (r.get::<_, i64>(0)?, w.left, w.reset);
        if let Some(prev) = last {
            // Providers may report the same reset a few seconds apart.
            let same_window = match (prev.2, point.2) {
                (Some(x), Some(y)) => (x - y).abs() < 120,
                (x, y) => x == y,
            };
            if prev.0 / step != point.0 / step || !same_window {
                emit(prev);
            }
        }
        last = Some(point);
    }
    if let Some(point) = last {
        emit(point);
    }
    Ok(())
}
fn write_snapshot(
    c: &Connection,
    out: &mut String,
    head: &str,
    p: &str,
    a: &str,
    t: i64,
) -> rusqlite::Result<()> {
    let latest = |sql: &str| -> rusqlite::Result<Option<(i64, String)>> {
        c.query_row(sql, [p, a], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
    };
    let newest = latest("SELECT t,data FROM samples WHERE p=? AND a=? ORDER BY t DESC LIMIT 1")?;
    let failed = newest.as_ref().is_some_and(|(_, data)| data == "null");
    let (at, windows, status) = match newest {
        Some((at, data)) if !failed => {
            let stale = t - at > 660;
            (at, data, if stale { "stale" } else { "ok" })
        }
        _ => {
            let (at, data) = latest(
                "SELECT t,data FROM samples WHERE p=? AND a=? AND data!='null' ORDER BY t DESC LIMIT 1",
            )?
            .unwrap_or((0, "[]".into()));
            let supported = matches!(p, "Antigravity" | "Codex" | "Claude" | "Grok Build");
            let status = if !supported {
                "unsupported"
            } else if failed {
                "error"
            } else {
                "unavailable"
            };
            (at, data, status)
        }
    };
    let _ = write!(
        out,
        "{head},\"observed\":{at},\"windows\":{windows},\"status\":\"{status}\"}},"
    );
    Ok(())
}
fn authorized(cfg: &Config, token: &str) -> bool {
    cfg.clients.iter().fold(false, |ok, k| {
        ok | bool::from(k.as_bytes().ct_eq(token.as_bytes()))
    })
}
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
fn pairing_uri(raw_url: &str, token: &str) -> Result<String, &'static str> {
    let base = raw_url.trim().trim_end_matches('/').to_ascii_lowercase();
    let base = base.strip_suffix(":443").unwrap_or(&base);
    let address = base.strip_prefix("https://").ok_or(
        "URL must be a private Tailscale HTTPS origin (https://<device>.<tailnet>.ts.net)",
    )?;
    let (host, port) = address.split_once(':').unwrap_or((address, "443"));
    if !port.bytes().all(|b| b.is_ascii_digit())
        || port.parse::<u16>().unwrap_or(0) == 0
        || !host
            .strip_suffix(".ts.net")
            .is_some_and(|h| h.contains('.'))
        || !host
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
        || host.starts_with('.')
        || host.starts_with('-')
        || host.contains("..")
    {
        return Err(
            "URL must be a private Tailscale HTTPS origin (https://<device>.<tailnet>.ts.net)",
        );
    }
    if token.trim().is_empty() {
        return Err("Token must not be empty");
    }
    Ok(format!(
        "privatequota://pair?url={}&token={}",
        percent_encode(base),
        percent_encode(token.trim())
    ))
}
fn render_qr(uri: &str) -> String {
    qrcode::QrCode::new(uri.as_bytes())
        .expect("Failed to encode pairing QR")
        .render::<qrcode::render::unicode::Dense1x2>()
        .quiet_zone(true)
        .build()
}
const HOOK_BUSY: Duration = Duration::from_millis(200);
/// Record a run once, filling in the model if an earlier hook call did not know it.
fn record_run(c: &Connection, p: &str, a: &str, t: i64, id: &str, model: &str) -> Option<()> {
    let known: Option<String> = c
        .query_row(
            "SELECT model FROM events WHERE p=? AND a=? AND id=?",
            [p, a, id],
            |r| r.get(0),
        )
        .optional()
        .ok()?;
    if known.is_some_and(|m| model.is_empty() || m == model) {
        return Some(());
    }
    c.execute(
        "INSERT INTO events(p,a,t,id,model) VALUES(?,?,?,?,?)
         ON CONFLICT(p,a,id) DO UPDATE SET model=excluded.model",
        params![p, a, t, id, model],
    )
    .ok()?;
    Some(())
}
// Deserialize only the hook name, opaque ID, and optional model. Discard every other field.
fn codex_stop(directory: &std::path::Path) -> Option<()> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Stop {
        hook_event_name: String,
        turn_id: String,
        #[serde(default)]
        model: Value,
    }
    let stop: Stop = serde_json::from_reader(std::io::stdin().lock().take(4 * 1024 * 1024)).ok()?;
    let id = normalize_hex_id(&stop.turn_id)?;
    if stop.hook_event_name != "Stop" {
        return None;
    }
    let model = extract_model(&stop.model);
    let cfg: Config =
        serde_json::from_slice(&std::fs::read(directory.join("config.json")).ok()?).ok()?;
    let alias = cfg.accounts.get("Codex")?;
    let conn = open_db(directory.join("quota.db"), false, HOOK_BUSY).ok()?;
    conn.execute(
        "INSERT OR IGNORE INTO events(p,a,t,id,model) VALUES('Codex',?,?,?,?)",
        params![alias, now(), id, model],
    )
    .ok()?;
    Some(())
}
const GROK_PENDING_TTL: i64 = 7 * 86400;
const GROK_PENDING_MAX: i64 = 512;
fn opt_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}
fn sanitize_grok_model(raw: &Value, camel: &Value, snake: &Value) -> String {
    for v in [raw, camel, snake] {
        let m = extract_model(v);
        if !m.is_empty() && !m.eq_ignore_ascii_case("auto") {
            return m;
        }
    }
    String::new()
}
fn ensure_grok_models(tx: &rusqlite::Transaction<'_>) -> rusqlite::Result<()> {
    let exists = tx
        .prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='grok_models'")?
        .exists([])?;
    if exists {
        let cols: i64 = tx.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('grok_models') WHERE name IN ('a','conflict')",
            [],
            |r| r.get(0),
        )?;
        if cols < 2 {
            tx.execute_batch("DROP TABLE grok_models;")?;
        }
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS grok_models(a TEXT NOT NULL,id TEXT NOT NULL,model TEXT NOT NULL,t INTEGER NOT NULL,conflict INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(a,id))",
    )
}
fn prune_grok_models(tx: &rusqlite::Transaction<'_>, cutoff: i64) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM grok_models WHERE t<?", [cutoff])?;
    tx.execute(
        "DELETE FROM grok_models WHERE rowid NOT IN (SELECT rowid FROM grok_models ORDER BY t DESC, rowid DESC LIMIT ?)",
        [GROK_PENDING_MAX],
    )?;
    Ok(())
}
fn grok_quota_summary(c: &Connection, alias: &str) -> Option<String> {
    let data: String = c
        .query_row(
            "SELECT data FROM samples WHERE p='Grok Build' AND a=? AND data!='null' ORDER BY t DESC LIMIT 1",
            [alias],
            |r| r.get(0),
        )
        .optional()
        .ok()??;
    let windows: Vec<Value> = serde_json::from_str(&data).ok()?;
    let parts: Vec<String> = windows
        .iter()
        .filter_map(|w| {
            let label = w["label"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| w["id"].as_str())?;
            let left = w["left"].as_f64()?.round() as i64;
            Some(format!("{label} {left}%"))
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}
// Deserialize only whitelisted metadata fields from Grok lifecycle Stop hooks or status-line
// snapshots. Never fall back to session_id, never count subagents/teardown/cancellation/failure,
// and never record a run from a status snapshot alone.
fn grok_hook(directory: &std::path::Path, status_only: bool) -> Option<String> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Hook {
        #[serde(default, deserialize_with = "opt_string")]
        hook_event_name: String,
        #[serde(default, rename = "hookEventName", deserialize_with = "opt_string")]
        hook_event_name_camel: String,
        #[serde(default, rename = "promptId", deserialize_with = "opt_string")]
        prompt_id_camel: String,
        #[serde(default, deserialize_with = "opt_string")]
        prompt_id: String,
        #[serde(default, deserialize_with = "opt_string")]
        turn_id: String,
        #[serde(default, deserialize_with = "opt_string")]
        reason: String,
        #[serde(default, rename = "subagentType", deserialize_with = "opt_string")]
        subagent_type_camel: String,
        #[serde(default, deserialize_with = "opt_string")]
        subagent_type: String,
        #[serde(default, deserialize_with = "opt_string")]
        agent_type: String,
        #[serde(default)]
        model: Value,
        #[serde(default, rename = "modelName")]
        model_name_camel: Value,
        #[serde(default)]
        model_name: Value,
    }
    let hook: Hook = serde_json::from_reader(std::io::stdin().lock().take(4 * 1024 * 1024)).ok()?;
    let event = if !hook.hook_event_name.is_empty() {
        hook.hook_event_name.as_str()
    } else {
        hook.hook_event_name_camel.as_str()
    };
    let model = sanitize_grok_model(&hook.model, &hook.model_name_camel, &hook.model_name);
    let raw_id = [&hook.prompt_id_camel, &hook.prompt_id, &hook.turn_id]
        .into_iter()
        .find(|s| !s.is_empty());
    let id = raw_id.and_then(|s| normalize_hex_id(s));

    if status_only {
        if !event.is_empty() {
            return None;
        }
        let cfg: Config =
            serde_json::from_slice(&std::fs::read(directory.join("config.json")).ok()?).ok()?;
        let alias = cfg.accounts.get("Grok Build")?;
        let mut quota_line = None;
        if let (Some(id), false) = (&id, model.is_empty()) {
            let mut conn = open_db(directory.join("quota.db"), true, HOOK_BUSY).ok()?;
            let tx = conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .ok()?;
            ensure_grok_models(&tx).ok()?;
            let t = now();
            let cutoff = t - GROK_PENDING_TTL;
            let existing: Option<String> = tx
                .query_row(
                    "SELECT model FROM events WHERE p='Grok Build' AND a=? AND id=?",
                    [alias.as_str(), id.as_str()],
                    |r| r.get(0),
                )
                .optional()
                .ok()?;
            if let Some(known) = existing {
                let conflicted = tx
                    .query_row(
                        "SELECT conflict FROM grok_models WHERE a=? AND id=? AND t>=?",
                        params![alias, id, cutoff],
                        |r| r.get::<_, i64>(0),
                    )
                    .optional()
                    .ok()?
                    .is_some_and(|c| c != 0);
                if known.is_empty() && !conflicted {
                    tx.execute(
                        "UPDATE events SET model=? WHERE p='Grok Build' AND a=? AND id=? AND model=''",
                        params![model, alias, id],
                    )
                    .ok()?;
                }
            } else {
                let pending: Option<(String, i64)> = tx
                    .query_row(
                        "SELECT model,conflict FROM grok_models WHERE a=? AND id=? AND t>=?",
                        params![alias, id, cutoff],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()
                    .ok()?;
                match pending {
                    Some((prev, conflict)) if conflict != 0 || prev != model => {
                        tx.execute(
                            "INSERT OR REPLACE INTO grok_models(a,id,model,t,conflict) VALUES(?,?,'',?,1)",
                            params![alias, id, t],
                        )
                        .ok()?;
                    }
                    _ => {
                        tx.execute(
                            "INSERT OR REPLACE INTO grok_models(a,id,model,t,conflict) VALUES(?,?,?,?,0)",
                            params![alias, id, model, t],
                        )
                        .ok()?;
                    }
                }
                prune_grok_models(&tx, cutoff).ok()?;
            }
            quota_line = grok_quota_summary(&tx, alias);
            tx.commit().ok()?;
        } else if let Ok(conn) = open_db(directory.join("quota.db"), false, HOOK_BUSY) {
            quota_line = grok_quota_summary(&conn, alias);
        }
        let mut parts = Vec::new();
        if !model.is_empty() {
            parts.push(model);
        }
        if let Some(q) = quota_line {
            parts.push(q);
        }
        return (!parts.is_empty()).then(|| parts.join(" · "));
    }

    if !matches!(event, "Stop" | "stop") {
        return None;
    }
    if !hook.reason.is_empty() && hook.reason != "end_turn" {
        return None;
    }
    if !hook.subagent_type_camel.is_empty()
        || !hook.subagent_type.is_empty()
        || !hook.agent_type.is_empty()
    {
        return None;
    }
    let id = id?;
    let cfg: Config =
        serde_json::from_slice(&std::fs::read(directory.join("config.json")).ok()?).ok()?;
    let alias = cfg.accounts.get("Grok Build")?;
    let mut conn = open_db(directory.join("quota.db"), true, HOOK_BUSY).ok()?;
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .ok()?;
    ensure_grok_models(&tx).ok()?;
    let t = now();
    let cutoff = t - GROK_PENDING_TTL;
    let pending: Option<(String, i64)> = tx
        .query_row(
            "SELECT model,conflict FROM grok_models WHERE a=? AND id=? AND t>=?",
            params![alias, id, cutoff],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()?;
    let (pending_model, conflicted) = pending.unwrap_or((String::new(), 0));
    if conflicted != 0 {
        tx.execute(
            "INSERT OR REPLACE INTO grok_models(a,id,model,t,conflict) VALUES(?,?,'',?,1)",
            params![alias, id, t],
        )
        .ok()?;
    } else {
        tx.execute(
            "DELETE FROM grok_models WHERE a=? AND id=?",
            params![alias, id],
        )
        .ok()?;
    }
    prune_grok_models(&tx, cutoff).ok()?;
    let effective = if !model.is_empty() {
        model
    } else if conflicted == 0 {
        pending_model
    } else {
        String::new()
    };
    record_run(&tx, "Grok Build", alias, t, &id, &effective)?;
    tx.commit().ok()?;
    Some(String::new())
}
// Deserialize only the event, opaque conversation IDs, step counters, end state and model from
// Antigravity hooks, never the prompt or paths they also carry.
//
// Antigravity has no turn ID, and one prompt can end in several Stop events: another hook may keep
// the agent going, or a background task may wake it later. So the start of each agent loop picks a
// random run ID, kept per conversation in `antigravity_turns`, and every Stop records that ID.
fn antigravity_hook(directory: &std::path::Path) -> Option<()> {
    use std::io::Read;
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Hook {
        hook_event_name: String,
        conversation_id: String,
        #[serde(default)]
        root_conversation_id: String,
        #[serde(default)]
        model_name: Value,
        #[serde(default)]
        invocation_num: i64,
        #[serde(default)]
        initial_num_steps: i64,
        #[serde(default)]
        fully_idle: bool,
        #[serde(default)]
        termination_reason: String,
    }
    let hook: Hook = serde_json::from_reader(std::io::stdin().lock().take(4 * 1024 * 1024)).ok()?;
    let start = match hook.hook_event_name.as_str() {
        "PreInvocation" => true,
        "Stop" => false,
        _ => return None,
    };
    let conversation = normalize_hex_id(&hook.conversation_id)?;
    // A subagent is part of its parent's run.
    if !hook.root_conversation_id.is_empty() && hook.root_conversation_id != hook.conversation_id {
        return None;
    }
    let cfg: Config =
        serde_json::from_slice(&std::fs::read(directory.join("config.json")).ok()?).ok()?;
    let alias = cfg.accounts.get("Antigravity")?;
    let mut conn = open_db(directory.join("quota.db"), true, HOOK_BUSY).ok()?;
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .ok()?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS antigravity_turns(conversation TEXT PRIMARY KEY,id TEXT,step INTEGER,state TEXT,t INTEGER)",
    )
    .ok()?;
    let t = now();
    let turn: Option<(String, i64, String)> = tx
        .query_row(
            "SELECT id,step,state FROM antigravity_turns WHERE conversation=?",
            [&conversation],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()?;
    let step = if start {
        hook.initial_num_steps
    } else {
        turn.as_ref().map_or(0, |(_, step, _)| *step)
    };
    let same_turn = |last: i64, state: &str| {
        !start
            || hook.invocation_num != 0
            // The same event again, as when the hook is installed twice.
            || (state == "running" && step == last)
            // Background work woke the agent. The last model call added one step, and a new
            // prompt would have added another.
            || (state == "waiting" && step == last + 1)
    };
    let id = match turn {
        Some((id, last, state)) if same_turn(last, &state) => id,
        _ => setup::random_token().ok()?[..32].to_string(),
    };
    let state = match (start, hook.fully_idle) {
        (true, _) => "running",
        (false, true) => "done",
        (false, false) => "waiting",
    };
    tx.execute(
        "INSERT OR REPLACE INTO antigravity_turns VALUES(?,?,?,?,?)",
        params![conversation, id, step, state, t],
    )
    .ok()?;
    if start {
        tx.execute("DELETE FROM antigravity_turns WHERE t<?", [t - 30 * 86400])
            .ok()?;
    } else if !matches!(hook.termination_reason.as_str(), "ERROR" | "USER_CANCELED") {
        let model = extract_model(&hook.model_name);
        // "auto" is a setting, not the model that ran.
        let model = if model == "auto" { "" } else { &model };
        record_run(&tx, "Antigravity", alias, t, &id, model)?;
    }
    tx.commit().ok()
}
// Deserialize only rate_limits, optional model, and the opaque prompt ID from Claude Code JSON.
// The status line redraws many times per prompt, so the prompt ID makes each prompt one run.
fn claude_status(directory: &std::path::Path) -> Option<String> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Payload {
        #[serde(default)]
        rate_limits: Value,
        #[serde(default)]
        model: Value,
        #[serde(default)]
        prompt_id: String,
    }
    let payload: Payload =
        serde_json::from_reader(std::io::stdin().lock().take(4 * 1024 * 1024)).ok()?;
    let rows = if payload.rate_limits.is_null() {
        None
    } else {
        adapters::parse("Claude", &json!({"rate_limits": payload.rate_limits}))
    };
    let model = extract_model(&payload.model);
    let event_id = normalize_hex_id(&payload.prompt_id);
    if rows.is_none() && (event_id.is_none() || model.is_empty()) {
        return None;
    }
    let cfg: Config =
        serde_json::from_slice(&std::fs::read(directory.join("config.json")).ok()?).ok()?;
    let alias = cfg.accounts.get("Claude")?;
    let conn = open_db(directory.join("quota.db"), true, HOOK_BUSY).ok()?;
    let t = now();
    if let Some(id) = event_id {
        let _ = record_run(&conn, "Claude", alias, t, &id, &model);
    }
    let rows = rows?;
    save_frequent(&conn, "Claude", alias, t, &json!(rows)).ok()?;
    let parts: Vec<String> = rows
        .iter()
        .filter_map(|w| {
            let short = match w["id"].as_str()? {
                "short" => "5h",
                "weekly" => "7d",
                other => other,
            };
            let left = w["left"].as_f64()?.round() as i64;
            Some(format!("{short} {left}%"))
        })
        .collect();
    Some(parts.join(" · "))
}
fn format_countdown(secs: i64) -> String {
    if secs <= 0 {
        return "now".into();
    }
    let days = secs / 86400;
    let hours = (secs % 86400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        if hours > 0 {
            format!("{days}d {hours}h")
        } else {
            format!("{days}d")
        }
    } else if hours > 0 {
        if mins > 0 {
            format!("{hours}h {mins}m")
        } else {
            format!("{hours}h")
        }
    } else if mins > 0 {
        format!("{mins}m")
    } else {
        format!("{secs}s")
    }
}
fn query_top_models(c: &Connection, days: i64) -> Vec<(String, String, i64)> {
    let cutoff = now() - days * 86400;
    let Ok(mut q) = c.prepare(
        "SELECT p, model, COUNT(*) AS n FROM events WHERE t>=? AND model!='' GROUP BY p, model ORDER BY n DESC, model ASC LIMIT 8",
    ) else {
        return vec![];
    };
    q.query_map([cutoff], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })
    .ok()
    .into_iter()
    .flatten()
    .flatten()
    .collect()
}
/// A sample older than this no longer says whether a tool is usable.
const STALE: i64 = 660;
const DIM: &str = "2";
/// The parts of a window that `quotabar status` shows.
struct Quota {
    label: String,
    minutes: i64,
    left: f64,
    reset: Option<i64>,
    known: bool,
}
impl Quota {
    fn new(w: &Value, now_ts: i64, fresh: bool) -> Self {
        let minutes = w["minutes"].as_i64().unwrap_or(i64::MAX);
        let label = match minutes {
            300 => "5-hour",
            1440 => "Daily",
            10080 => "Weekly",
            _ => w["label"].as_str().unwrap_or("Quota"),
        };
        let reset = w["reset"].as_i64();
        Quota {
            label: label.into(),
            minutes,
            left: w["left"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0),
            reset,
            known: fresh && reset.is_none_or(|r| r > now_ts),
        }
    }
}
/// One line of the table: a tool, or one model pool of a tool that reports several.
struct Line {
    name: String,
    detail: String,
    quotas: Vec<Quota>,
}
fn style(text: &str, code: &str, color: bool) -> String {
    if color && !code.is_empty() && !text.trim().is_empty() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.into()
    }
}
fn percent(n: f64) -> String {
    let n = if n > 0.0 && n < 1.0 { 1.0 } else { n.round() };
    format!("{n}%")
}
fn bar(left: f64, width: usize, code: &str, color: bool) -> String {
    let mut filled = (left / 100.0 * width as f64).round() as usize;
    if left > 0.0 {
        filled = filled.max(1);
    }
    style(&"━".repeat(filled), code, color) + &style(&"─".repeat(width - filled), DIM, color)
}
fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}
/// The same headline as the dashboard, with a countdown in place of a clock time.
fn headline(rows: &[Value], now_ts: i64) -> String {
    let (mut ready, mut out) = (vec![], vec![]);
    for row in rows {
        let name = row["provider"].as_str().unwrap_or("?");
        let fresh = is_fresh(row, now_ts);
        let mut pools: Vec<(&str, Vec<Quota>)> = vec![];
        for w in row["windows"].as_array().into_iter().flatten() {
            let pool = w["pool"].as_str().unwrap_or("default");
            let quota = Quota::new(w, now_ts, fresh);
            match pools.iter_mut().find(|(p, _)| *p == pool) {
                Some((_, quotas)) => quotas.push(quota),
                None => pools.push((pool, vec![quota])),
            }
        }
        // "*" limits every pool. Alone, it is the only pool.
        let (shared, mut own): (Vec<_>, Vec<_>) = pools.into_iter().partition(|(p, _)| *p == "*");
        if own.is_empty() {
            own.push(("*", vec![]));
        }
        let mut usable = false;
        let mut blocked = true;
        let mut back: Option<i64> = None;
        for (_, quotas) in &own {
            let all = || quotas.iter().chain(shared.iter().flat_map(|(_, q)| q));
            let spent = |q: &&Quota| q.known && q.left <= 0.0;
            let known = all().next().is_some() && all().all(|q| q.known);
            if !all().any(|q| spent(&q)) {
                blocked = false;
                usable |= known;
            } else if known {
                let resets: Option<Vec<i64>> = all().filter(spent).map(|q| q.reset).collect();
                let at = resets.and_then(|r| r.into_iter().max());
                back = back.into_iter().chain(at).min();
            }
        }
        if usable {
            ready.push(name);
        } else if blocked {
            out.push((name, back));
        }
    }
    let be = |n: usize| if n > 1 { "are" } else { "is" };
    if !out.is_empty() {
        let names: Vec<_> = out.iter().map(|(name, _)| *name).collect();
        let who = if out.len() > 1 && out.len() == rows.len() {
            "All tools".into()
        } else {
            list(&names)
        };
        let next = out
            .iter()
            .filter_map(|(name, back)| back.map(|at| (at, name)))
            .min();
        return match next {
            None => format!("{who} {} out", be(out.len())),
            Some((at, _)) if out.len() == 1 => {
                format!("{who} is out for {}", format_countdown(at - now_ts))
            }
            Some((at, name)) => format!(
                "{who} are out. {name} is back in {}.",
                format_countdown(at - now_ts)
            ),
        };
    }
    if ready.is_empty() {
        "No recent data".into()
    } else if ready.len() > 1 && ready.len() == rows.len() {
        "All tools are ready".into()
    } else {
        format!("{} {} ready", list(&ready), be(ready.len()))
    }
}
fn is_fresh(row: &Value, now_ts: i64) -> bool {
    row["status"] == "ok" && now_ts - row["observed"].as_i64().unwrap_or(0) <= STALE
}
/// What needs saying about a tool. Nothing when its numbers are current.
fn status_note(row: &Value, now_ts: i64) -> String {
    let observed = row["observed"].as_i64().unwrap_or(0);
    match row["status"].as_str().unwrap_or("") {
        "unsupported" => "Not supported".into(),
        "error" => "Last check failed".into(),
        _ if observed <= 0 && row["provider"] == "Claude" => {
            "Shows after your next Claude Code session".into()
        }
        _ if observed <= 0 => "No data yet".into(),
        _ if now_ts - observed > STALE => {
            format!("Updated {} ago", format_countdown(now_ts - observed))
        }
        _ => String::new(),
    }
}
fn status_lines(rows: &[Value], now_ts: i64) -> Vec<Line> {
    let mut lines = vec![];
    for row in rows {
        let name = row["provider"].as_str().unwrap_or("?");
        let note = status_note(row, now_ts);
        let fresh = is_fresh(row, now_ts);
        let windows = row["windows"].as_array().map_or(&[][..], |w| w);
        let mut pools: Vec<&str> = vec![];
        for w in windows {
            let pool = w["pool"].as_str().unwrap_or("default");
            if !pools.contains(&pool) {
                pools.push(pool);
            }
        }
        if pools.is_empty() {
            pools.push("");
        }
        for (i, pool) in pools.iter().enumerate() {
            let named = pools.len() > 1 && !matches!(*pool, "default" | "*" | "codex");
            let mut detail = vec![];
            if named {
                detail.push(*pool);
            }
            if i == 0 && !note.is_empty() {
                detail.push(&note);
            }
            lines.push(Line {
                name: if i == 0 { name.into() } else { String::new() },
                detail: detail.join(", "),
                quotas: windows
                    .iter()
                    .filter(|w| w["pool"].as_str().unwrap_or("default") == *pool)
                    .map(|w| Quota::new(w, now_ts, fresh))
                    .collect(),
            });
        }
    }
    lines
}
/// Columns in the terminal, or 80 when there is none.
fn terminal_width() -> usize {
    #[cfg(unix)]
    {
        let mut size: libc::winsize = unsafe { std::mem::zeroed() };
        let result = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
        if result == 0 && size.ws_col > 0 {
            return size.ws_col.into();
        }
    }
    80
}
fn format_status(
    snap: &Value,
    top_models: &[(String, String, i64)],
    color: bool,
    screen: usize,
) -> String {
    /// The longest reset time, such as "Resets in 22h 21m".
    const RESET: usize = 17;
    const SHORTEST_BAR: usize = 6;
    const LONGEST_BAR: usize = 24;
    const PERCENT: usize = 6;
    const GAP: usize = 3;
    let now_ts = snap["time"].as_i64().unwrap_or_else(now);
    let rows = snap["data"].as_array().map_or(&[][..], |r| r);
    if rows.is_empty() {
        return "No tools configured. Run `quotabar setup`.\n".into();
    }
    let lines = status_lines(rows, now_ts);
    let mut columns: Vec<(i64, &str)> = vec![];
    for q in lines.iter().flat_map(|l| &l.quotas) {
        if !columns.iter().any(|(_, label)| *label == q.label) {
            columns.push((q.minutes, &q.label));
        }
    }
    columns.sort_by_key(|(minutes, _)| *minutes);
    let chars = |s: &str| s.chars().count();
    let screen = screen.min(80);
    let shown = |m: &str| {
        let most = screen.saturating_sub(20).clamp(8, 28);
        m.chars().take(most).collect::<String>()
    };
    let name_width = lines
        .iter()
        .filter(|l| !l.quotas.is_empty())
        .flat_map(|l| [chars(&l.name), chars(&l.detail)])
        .chain(top_models.iter().map(|(_, m, _)| chars(&shown(m))))
        .max()
        .unwrap_or(0)
        .max(12)
        + GAP;
    let count = columns.len().max(1);
    let fixed = name_width + count * PERCENT + (count - 1) * GAP;
    let bar_width = (screen.saturating_sub(2 + fixed) / count).min(LONGEST_BAR);
    // On a narrow screen each quota gets its own line under the tool's name.
    let narrow =
        bar_width + GAP < RESET || fixed + (count - 1) * bar_width + bar_width.max(RESET) > screen;
    let column = PERCENT + bar_width;
    let width = if narrow {
        screen
    } else {
        fixed + count * bar_width
    };
    let rule = style(&"─".repeat(width), DIM, color);
    // Pads by visible width, because colour codes take no space on screen.
    let pad = |text: &str, width: usize, code: &str| {
        style(text, code, color) + &" ".repeat(width.saturating_sub(chars(text)))
    };
    let mut table = vec![style(&headline(rows, now_ts), "1", color), String::new()];
    if !narrow && !columns.is_empty() {
        let mut head = " ".repeat(name_width);
        for (_, label) in &columns {
            head += &pad(&format!("{label} left"), column + GAP, DIM);
        }
        table.push(head);
    }
    let describe = |q: &Quota| {
        let passed = q.reset.is_some_and(|r| r <= now_ts);
        let (number, code) = match q.left {
            _ if passed => ("–".into(), DIM),
            n if !q.known => (percent(n), DIM),
            n if n <= 20.0 => (percent(n), "1;31"),
            n => (percent(n), "1;32"),
        };
        let reset = match q.reset {
            _ if passed => "Has reset".into(),
            Some(r) => format!("Resets in {}", format_countdown(r - now_ts)),
            None => String::new(),
        };
        (number, code, reset, if passed { 0.0 } else { q.left })
    };
    // Bars take the room that is left, or none if that is too little.
    let fit = |used: usize| match screen.saturating_sub(used).min(LONGEST_BAR) {
        n if n < SHORTEST_BAR => 0,
        n => n,
    };
    let label_width = columns.iter().map(|(_, l)| chars(l)).max().unwrap_or(0) + 7;
    let room = fit(label_width + PERCENT + 2 + RESET);
    for line in &lines {
        table.push(rule.clone());
        if narrow {
            for (text, code) in [(&line.name, "1"), (&line.detail, DIM)] {
                if !text.is_empty() {
                    table.push(style(text, code, color));
                }
            }
            let mut quotas: Vec<_> = line.quotas.iter().collect();
            quotas.sort_by_key(|q| q.minutes);
            for q in quotas {
                let (number, code, reset, left) = describe(q);
                let mut text = pad(&format!("{} left", q.label), label_width, "");
                text += &pad(&number, PERCENT, code);
                if room > 0 {
                    text += &(bar(left, room, code, color) + "  ");
                }
                table.push(text + &style(&reset, DIM, color));
            }
            continue;
        }
        let (first, second) = if line.name.is_empty() {
            (pad(&line.detail, name_width, DIM), " ".repeat(name_width))
        } else {
            (
                pad(&line.name, name_width, "1"),
                pad(&line.detail, name_width, DIM),
            )
        };
        let (mut top, mut bottom) = (first, second);
        for (_, label) in &columns {
            let Some(q) = line.quotas.iter().find(|q| q.label == *label) else {
                top += &" ".repeat(column + GAP);
                bottom += &" ".repeat(column + GAP);
                continue;
            };
            let (number, code, reset, left) = describe(q);
            top += &pad(&number, PERCENT, code);
            top += &(bar(left, bar_width, code, color) + &" ".repeat(GAP));
            bottom += &(" ".repeat(PERCENT) + &pad(&reset, bar_width + GAP, DIM));
        }
        table.push(top);
        if !bottom.trim().is_empty() {
            table.push(bottom);
        }
    }
    let total: i64 = top_models.iter().map(|(_, _, n)| *n).sum();
    if total > 0 {
        table.push(String::new());
        table.push(style("Models used in the last 30 days", "1", color));
        table.push(rule);
        let runs = |n: i64| format!("{n} {}", if n == 1 { "run" } else { "runs" });
        let (names, room) = if narrow {
            let longest = |f: &dyn Fn(&(String, String, i64)) -> usize| {
                top_models.iter().map(f).max().unwrap_or(0)
            };
            let names = (longest(&|(_, m, _)| chars(&shown(m))) + 2).max(label_width);
            let last = longest(&|(_, _, n)| chars(&runs(*n)));
            (names, room.min(fit(names + PERCENT + 2 + last)))
        } else {
            (name_width, bar_width)
        };
        for (_, model, n) in top_models {
            let share = *n as f64 * 100.0 / total as f64;
            let mut text = pad(&shown(model), names, "") + &pad(&percent(share), PERCENT, "1");
            if room > 0 {
                text += &bar(share, room, "", color);
                text += &" ".repeat(if narrow { 2 } else { GAP });
            }
            table.push(text + &runs(*n));
        }
    }
    let mut out = String::new();
    for line in table {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}
const RECORD_USAGE: &str = "Usage: quotabar record <provider> <hex-id> [model]";
fn check_record(args: &[String], cfg: &Config) -> Result<(), String> {
    let (2..=3, Some(provider), Some(id)) = (args.len(), args.first(), args.get(1)) else {
        return Err(RECORD_USAGE.into());
    };
    if !cfg.accounts.contains_key(provider) {
        let known: Vec<_> = cfg.accounts.keys().map(String::as_str).collect();
        return Err(format!(
            "Unknown provider: {provider} (configured: {})",
            known.join(", ")
        ));
    }
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("Invalid run ID: {id} (expected 32 hex digits)"));
    }
    Ok(())
}
fn parse_config(raw: &str) -> Result<Config, String> {
    let c: Config = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    if c.clients.is_empty() {
        return Err("`clients` needs at least one token".into());
    }
    if c.clients
        .iter()
        .any(|s| s.len() < 32 || s.starts_with("REPLACE"))
    {
        return Err("every token in `clients` must be random and at least 32 characters".into());
    }
    Ok(c)
}
fn print_help() {
    println!(
        "quotabar {} - Private local AI coding tool quota collector

Usage:
  quotabar                             Start the collector server
  quotabar status [--live] [--json]    Print current quota status in the terminal
  quotabar token [client-index]        Print a configured bearer token (default #0)
  quotabar setup [--yes] [--no-service] Interactive setup wizard & background service
  quotabar uninstall [--purge]         Stop and remove background service & hooks
  quotabar pair [url] [client-index]   Show pairing QR (auto-detects Tailscale when url omitted)
  quotabar hook <claude|codex|grok|grok-status|antigravity> [dir] Provider hook handler (reads JSON on stdin)
  quotabar record <provider> <hex-id> [model] Record a completed run event
  quotabar -v, --version               Print CLI version",
        env!("CARGO_PKG_VERSION")
    );
}
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args
        .first()
        .is_some_and(|s| matches!(s.as_str(), "-h" | "--help" | "help"))
    {
        print_help();
        return;
    }
    if args
        .first()
        .is_some_and(|s| matches!(s.as_str(), "-v" | "-V" | "--version" | "version"))
    {
        println!("quotabar {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let mut pair_after_setup = false;
    if args.first().is_some_and(|s| s == "setup") {
        match setup::run_setup(&args[1..]) {
            Ok(res) if res.pair_now => {
                pair_after_setup = true;
            }
            Ok(_) => return,
            Err(err) => {
                eprintln!("quotabar setup: {err}");
                std::process::exit(1);
            }
        }
    }
    if args.first().is_some_and(|s| s == "uninstall") {
        if let Err(err) = setup::run_uninstall(&args[1..]) {
            eprintln!("quotabar uninstall: {err}");
            std::process::exit(1);
        }
        return;
    }
    if args.first().is_some_and(|s| s == "hook") {
        match args.get(1).map(String::as_str) {
            Some("claude") => {
                let dir = args
                    .get(2)
                    .map(PathBuf::from)
                    .unwrap_or_else(setup::resolve_data_dir);
                if let Some(line) = claude_status(&dir) {
                    if !line.is_empty() {
                        println!("{line}");
                    }
                }
            }
            Some("codex") => {
                let dir = args
                    .get(2)
                    .map(PathBuf::from)
                    .unwrap_or_else(setup::resolve_data_dir);
                let _ = codex_stop(&dir);
                println!("{{}}");
            }
            Some("grok") => {
                let dir = args
                    .get(2)
                    .map(PathBuf::from)
                    .unwrap_or_else(setup::resolve_data_dir);
                let _ = grok_hook(&dir, false);
                println!("{{}}");
            }
            Some("grok-status") => {
                let dir = args
                    .get(2)
                    .map(PathBuf::from)
                    .unwrap_or_else(setup::resolve_data_dir);
                if let Some(line) = grok_hook(&dir, true) {
                    if !line.is_empty() {
                        println!("{line}");
                    }
                }
            }
            Some("antigravity") => {
                let dir = args
                    .get(2)
                    .map(PathBuf::from)
                    .unwrap_or_else(setup::resolve_data_dir);
                let _ = antigravity_hook(&dir);
                println!("{{}}");
            }
            Some("-h" | "--help") | None => {
                println!(
                    "Usage: quotabar hook <claude|codex|grok|grok-status|antigravity> [dir]\n\nProvider hook handlers (read minimal JSON from stdin):\n  claude       Claude Code statusLine hook (records 5h/7d rate limits & model)\n  codex        Codex Stop hook (records completed run events & optional model)\n  grok         Grok Build Stop hook (records completed run events & model)\n  grok-status  Grok Build status-line hook (records pending/backfill model metadata)\n  antigravity  Antigravity PreInvocation/Stop hook (records completed run events & model)"
                );
            }
            Some(other) => {
                eprintln!("Unknown hook target: {other} (expected `claude`, `codex`, `grok`, `grok-status`, or `antigravity`)");
                std::process::exit(2);
            }
        }
        return;
    }
    if args.first().is_some_and(|s| s == "codex-stop") {
        let dir = args
            .get(1)
            .map(PathBuf::from)
            .unwrap_or_else(setup::resolve_data_dir);
        let _ = codex_stop(&dir);
        println!("{{}}");
        return;
    }
    if args.first().is_some_and(|s| s == "claude-status") {
        let dir = args
            .get(1)
            .map(PathBuf::from)
            .unwrap_or_else(setup::resolve_data_dir);
        if let Some(line) = claude_status(&dir) {
            if !line.is_empty() {
                println!("{line}");
            }
        }
        return;
    }
    if !pair_after_setup {
        if let Some(cmd) = args.first() {
            if !matches!(cmd.as_str(), "pair" | "record" | "status" | "token") {
                eprintln!("Unknown command: {cmd}. Run `quotabar --help` for usage.");
                std::process::exit(2);
            }
        }
    }
    if args.first().is_some_and(|s| s == "token")
        && args
            .get(1)
            .is_some_and(|s| matches!(s.as_str(), "-h" | "--help"))
    {
        println!("Usage: quotabar token [client-index]\n\nPrint a configured bearer token (default client #0) for the local web dashboard or API.");
        return;
    }
    if args.first().is_some_and(|s| s == "record")
        && args
            .get(1)
            .is_some_and(|s| matches!(s.as_str(), "-h" | "--help"))
    {
        println!("{RECORD_USAGE}\n\nRecord a completed run once. Use a configured provider name and a new random 32-digit hex ID per run.");
        return;
    }
    let mut status_json = false;
    let mut status_live = false;
    if args.first().is_some_and(|s| s == "status") {
        for arg in &args[1..] {
            match arg.as_str() {
                "--json" => status_json = true,
                "--live" => status_live = true,
                "-h" | "--help" => {
                    println!("Usage: quotabar status [--live] [--json]\n\nPrint current quota status from the local database.\n  --live  Poll configured CLIs before printing\n  --json  Output raw schema v1 snapshot JSON");
                    return;
                }
                other => {
                    eprintln!("Unknown argument for `quotabar status`: {other} (expected `--live`, `--json`, or `--help`)");
                    std::process::exit(2);
                }
            }
        }
    }
    if args.first().is_some_and(|s| s == "pair")
        && args
            .get(1)
            .is_some_and(|s| matches!(s.as_str(), "-h" | "--help"))
    {
        println!("Usage: quotabar pair [url] [client-index]\n\nShow a pairing QR code. When url is omitted, detects Tailscale MagicDNS and runs `tailscale serve --bg`.");
        return;
    }
    let data_dir = setup::resolve_data_dir();
    let cfg: Config = {
        let config_path = data_dir.join("config.json");
        let raw = match std::fs::read_to_string(&config_path) {
            Ok(raw) => raw,
            Err(_) => {
                eprintln!(
                    "No config.json found in current directory or {}. Run `quotabar setup` first.",
                    data_dir.display()
                );
                std::process::exit(1);
            }
        };
        parse_config(&raw).unwrap_or_else(|err| {
            eprintln!("quotabar: invalid config {}: {err}", config_path.display());
            std::process::exit(1);
        })
    };
    if args.first().is_some_and(|s| s == "token") {
        if args.len() > 2 {
            eprintln!("Usage: quotabar token [client-index]");
            std::process::exit(2);
        }
        let idx: usize = args
            .get(1)
            .map(|s| {
                s.parse().unwrap_or_else(|_| {
                    eprintln!("Invalid client-index: {s}");
                    std::process::exit(2);
                })
            })
            .unwrap_or(0);
        let Some(token) = cfg.clients.get(idx) else {
            eprintln!(
                "Client index {idx} out of range ({} client token(s) configured).",
                cfg.clients.len()
            );
            std::process::exit(2);
        };
        println!("{token}");
        return;
    }
    if pair_after_setup || args.first().is_some_and(|s| s == "pair") {
        let (explicit_url, index): (Option<String>, usize) = if pair_after_setup {
            (None, 0)
        } else {
            match args.get(1) {
                None => (None, 0),
                Some(arg1) if arg1.parse::<usize>().is_ok() => {
                    if args.len() > 2 {
                        eprintln!("Usage: quotabar pair [url] [client-index]");
                        std::process::exit(2);
                    }
                    (None, arg1.parse::<usize>().unwrap())
                }
                Some(arg1) => {
                    if args.len() > 3 {
                        eprintln!("Usage: quotabar pair [url] [client-index]");
                        std::process::exit(2);
                    }
                    let idx: usize = args
                        .get(2)
                        .map(|s| {
                            s.parse().unwrap_or_else(|_| {
                                eprintln!("Invalid client-index: {s}");
                                std::process::exit(2);
                            })
                        })
                        .unwrap_or(0);
                    (Some(arg1.clone()), idx)
                }
            }
        };
        let Some(token) = cfg.clients.get(index) else {
            eprintln!(
                "Client index {index} out of range ({} client token(s) configured).",
                cfg.clients.len()
            );
            std::process::exit(2);
        };
        let raw_url = match explicit_url {
            Some(url) => url,
            None => match setup::ensure_tailscale_serve(cfg.port) {
                Ok(url) => url,
                Err(msg) => {
                    eprintln!("{msg}");
                    std::process::exit(2);
                }
            },
        };
        let uri = match pairing_uri(&raw_url, token) {
            Ok(uri) => uri,
            Err(msg) => {
                eprintln!("{msg}");
                std::process::exit(2);
            }
        };
        println!(
            "Pairing QR for {} (client #{index}) · {}",
            cfg.host,
            raw_url.trim().trim_end_matches('/').to_ascii_lowercase()
        );
        println!("{}", render_qr(&uri));
        if raw_url.matches(':').count() > 1 {
            println!("This address has a port. The Android app needs version 0.3.1 or later.");
        }
        println!("Scan in QuotaBar -> Devices -> Scan QR code. Keep this terminal private.");
        return;
    }
    if args.first().is_some_and(|s| s == "record") {
        if let Err(err) = check_record(&args[1..], &cfg) {
            eprintln!("{err}");
            std::process::exit(2);
        }
    }
    let db_path = data_dir.join("quota.db");
    let c = db(&db_path);
    if args.first().is_some_and(|s| s == "status") {
        if status_live {
            let pollable: Vec<(String, String)> = cfg
                .accounts
                .iter()
                .filter(|(p, _)| matches!(p.as_str(), "Codex" | "Antigravity" | "Grok Build"))
                .map(|(p, a)| (p.clone(), a.clone()))
                .collect();
            let results: Vec<(String, String, Option<Vec<Value>>)> = thread::scope(|s| {
                let handles: Vec<_> = pollable
                    .iter()
                    .map(|(p, a)| s.spawn(move || (p.clone(), a.clone(), adapters::read(p))))
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
            let t = now();
            for (p, a, v) in results {
                if let Err(err) = save(&c, &p, &a, t, &json!(v)) {
                    eprintln!("quotabar: failed to save {p} sample: {err}");
                }
            }
        }
        let snap: Value = serde_json::from_str(&query(&c, &cfg, "snapshot")).unwrap();
        if status_json {
            println!("{}", serde_json::to_string_pretty(&snap).unwrap());
        } else {
            let models = query_top_models(&c, 30);
            let color = std::io::stdout().is_terminal()
                && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
                && std::env::var_os("TERM").is_none_or(|v| v != "dumb");
            print!("{}", format_status(&snap, &models, color, terminal_width()));
        }
        return;
    }
    if args.first().is_some_and(|s| s == "record") {
        let (p, id) = (&args[1], &args[2]);
        let model = args.get(3).map(|s| sanitize_model(s)).unwrap_or_default();
        if let Err(err) = c.execute(
            "INSERT OR IGNORE INTO events(p,a,t,id,model) VALUES(?,?,?,?,?)",
            params![p, cfg.accounts[p], now(), id, model],
        ) {
            eprintln!("quotabar: failed to record run: {err}");
            std::process::exit(1);
        }
        return;
    }
    let address = ("127.0.0.1", cfg.port);
    let server = match Server::http(address) {
        Ok(server) => server,
        Err(err) => {
            eprintln!(
                "quotabar: failed to bind 127.0.0.1:{}: {err} (is another instance already running?)",
                cfg.port
            );
            std::process::exit(1);
        }
    };
    for (p, a) in cfg.accounts.clone() {
        if matches!(p.as_str(), "Codex" | "Antigravity" | "Grok Build") {
            let db_path = db_path.clone();
            thread::spawn(move || {
                let conn = db(&db_path);
                let mut delay = 300;
                loop {
                    let v = adapters::read(&p);
                    delay = if v.is_some() {
                        300
                    } else {
                        (delay * 2).min(3600)
                    };
                    if let Err(err) = save(&conn, &p, &a, now(), &json!(v)) {
                        eprintln!("quotabar: failed to save {p} sample: {err}");
                    }
                    thread::sleep(Duration::from_secs(delay));
                }
            });
        }
    }
    thread::spawn(move || loop {
        if let Err(err) = prune(&c, now()) {
            eprintln!("quotabar: failed to remove old samples: {err}");
        }
        thread::sleep(Duration::from_secs(3600));
    });
    println!("http://127.0.0.1:{}", cfg.port);
    let shared = Arc::new((cfg, db_path));
    let active = Arc::new(AtomicUsize::new(0));
    for req in server.incoming_requests() {
        if active.fetch_add(1, Ordering::AcqRel) >= MAX_REQUESTS {
            active.fetch_sub(1, Ordering::AcqRel);
            let _ = req.respond(Response::empty(503));
            continue;
        }
        let (shared, slot) = (shared.clone(), active.clone());
        let worker = thread::Builder::new().stack_size(512 * 1024);
        let spawned = worker.spawn(move || {
            handle(req, &shared.0, &shared.1);
            slot.fetch_sub(1, Ordering::AcqRel);
        });
        if spawned.is_err() {
            active.fetch_sub(1, Ordering::AcqRel);
        }
    }
}
fn handle(req: Request, cfg: &Config, db_path: &Path) {
    let header = |name: &str| {
        req.headers()
            .iter()
            .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
            .map_or("", |h| h.value.as_str())
    };
    let origin = header("origin").to_owned();
    let cors = cfg.origins.contains(&origin);
    let path = req.url().split('?').next().unwrap();
    let (code, mime, body) = if req.method() == &Method::Options && cors {
        (204, "text/plain", String::new())
    } else if req.method() != &Method::Get {
        (405, "text/plain", String::new())
    } else if let Some(route) = path.strip_prefix("/api/v1/") {
        if !authorized(
            cfg,
            header("authorization")
                .strip_prefix("Bearer ")
                .unwrap_or(""),
        ) {
            (401, "text/plain", String::new())
        } else if !matches!(
            route,
            "snapshot" | "activity" | "runs" | "history" | "series" | "health"
        ) {
            (404, "text/plain", String::new())
        } else {
            (
                200,
                "application/json",
                query(&db(db_path), cfg, &req.url()[8..]),
            )
        }
    } else {
        match path {
            "/" => (200, "text/html", include_str!("../web/index.html").into()),
            "/icon.svg" => (200, "image/svg+xml", include_str!("../web/icon.svg").into()),
            "/model.js" => (
                200,
                "text/javascript",
                include_str!("../mobile/model.js").into(),
            ),
            "/app.js" => (200, "text/javascript", include_str!("../web/app.js").into()),
            "/style.css" => (200, "text/css", include_str!("../web/style.css").into()),
            "/manifest.json" => (
                200,
                "application/manifest+json",
                include_str!("../web/manifest.json").into(),
            ),
            "/sw.js" => (200, "text/javascript", include_str!("../web/sw.js").into()),
            _ => (404, "text/plain", String::new()),
        }
    };
    let mut res = Response::from_string(body).with_status_code(code);
    for (k,v) in [("Content-Type",mime),("Cache-Control","no-store"),("Content-Security-Policy","default-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self' https:; frame-ancestors 'none'"),("Access-Control-Allow-Headers","Authorization"),("Access-Control-Allow-Methods","GET")]{
 res.add_header(Header::from_bytes(k,v).unwrap());}
    if cors {
        res.add_header(Header::from_bytes("Access-Control-Allow-Origin", origin).unwrap());
    }
    let _ = req.respond(res);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(c: &Connection, cfg: &Config, path: &str) -> Value {
        serde_json::from_str(&query(c, cfg, path)).unwrap()
    }
    fn lab() -> Config {
        serde_json::from_value(
            json!({"accounts":{"Grok Build":"a","Claude":"b"},"host":"Lab \"1\"","port":8787,"clients":[]}),
        )
        .unwrap()
    }
    fn window(left: f64, reset: i64) -> Value {
        json!([{"pool":"default","id":"short","label":"5-hour","left":left,"reset":reset}])
    }
    #[test]
    fn frequent_saves_keep_one_sample_per_interval() {
        let c = db(":memory:");
        let rows = || {
            c.prepare("SELECT t FROM samples ORDER BY t")
                .unwrap()
                .query_map([], |r| r.get::<_, i64>(0))
                .unwrap()
                .map(Result::unwrap)
                .collect::<Vec<_>>()
        };
        save_frequent(&c, "Claude", "b", 3000, &window(80., 9000)).unwrap();
        save_frequent(&c, "Claude", "b", 3059, &window(80., 9000)).unwrap();
        assert_eq!(rows(), [3000]);
        save_frequent(&c, "Claude", "b", 3060, &window(80., 9000)).unwrap();
        assert_eq!(rows(), [3060]);
        save_frequent(&c, "Claude", "b", 3061, &window(79., 9000)).unwrap();
        assert_eq!(rows(), [3061]);
        save_frequent(&c, "Claude", "b", 3300, &window(79., 9000)).unwrap();
        assert_eq!(rows(), [3061, 3300]);
    }
    #[test]
    fn dense_history_covers_the_whole_range() {
        let (c, cfg, t) = (db(":memory:"), lab(), now());
        c.execute_batch("BEGIN").unwrap();
        for i in 0..20_000 {
            save(&c, "Claude", "b", t - i * 30, &window(50., t)).unwrap();
        }
        c.execute_batch("COMMIT").unwrap();
        let v = read(&c, &cfg, "history?provider=Claude&days=7");
        let rows = v["data"].as_array().unwrap();
        assert!(rows.len() >= 2000 && rows.len() <= 2002, "{}", rows.len());
        assert_eq!(rows[0]["observed"], t);
        assert_eq!(v["host"], "Lab \"1\"");
    }
    #[test]
    fn series_is_compact_and_splits_at_resets() {
        let (c, cfg, t) = (db(":memory:"), lab(), now());
        for i in 0..2000 {
            let reset = if i < 1000 { t } else { t - 300_000 };
            save(
                &c,
                "Grok Build",
                "a",
                t - i * 300,
                &window(50., reset + i % 3),
            )
            .unwrap();
        }
        let path = "series?provider=Grok%20Build&account=a&pool=default&bucket=short";
        let v = read(&c, &cfg, path);
        let points = v["data"].as_array().unwrap();
        assert!(points.len() > 250 && points.len() < 310, "{}", points.len());
        assert_eq!(points.last().unwrap(), &json!([t, 50, t]));
        assert!(points
            .windows(2)
            .all(|w| w[0][0].as_i64() < w[1][0].as_i64()));
        assert_eq!(read(&c, &cfg, "series?provider=Codex")["data"], json!([]));
    }
    #[test]
    fn runs_match_activity() {
        let (c, cfg, t) = (db(":memory:"), lab(), now());
        for (i, model) in ["x", "x", "y", ""].iter().enumerate() {
            record_run(&c, "Claude", "b", t, &format!("{i:032}"), model).unwrap();
        }
        record_run(&c, "Claude", "b", t, &format!("{:032}", 3), "z").unwrap();
        record_run(&c, "Claude", "b", t, &format!("{:032}", 0), "").unwrap();
        let slot = t / RUN_SLOT;
        assert_eq!(
            read(&c, &cfg, "runs")["data"],
            json!([
                {"provider":"Claude","account":"b","model":"x","runs":[slot,2]},
                {"provider":"Claude","account":"b","model":"y","runs":[slot,1]},
                {"provider":"Claude","account":"b","model":"z","runs":[slot,1]},
            ])
        );
        assert_eq!(
            read(&c, &cfg, "activity")["data"].as_array().unwrap().len(),
            4
        );
    }
    #[test]
    fn upgrades_a_database_without_models() {
        let path = std::env::temp_dir().join(format!("quotabar-upgrade-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Connection::open(&path)
            .unwrap()
            .execute_batch("CREATE TABLE events(p TEXT,a TEXT,t INTEGER,id TEXT,PRIMARY KEY(p,a,id)); INSERT INTO events VALUES('Claude','b',1,'i');")
            .unwrap();
        for _ in 0..2 {
            let c = db(&path);
            let model: String = c
                .query_row("SELECT model FROM events", [], |r| r.get(0))
                .unwrap();
            assert_eq!(model, "");
        }
        assert!(open_db(path.with_extension("missing"), false, HOOK_BUSY).is_err());
        let _ = std::fs::remove_file(&path);
    }
    #[test]
    fn query_values_are_decoded() {
        assert_eq!(percent_decode("Grok%20Build+x%2B%zz%"), "Grok Build x+%zz%");
        assert_eq!(percent_decode("%C3%A9é%é"), "éé%é");
    }
    #[test]
    fn config_and_record_errors_are_explained() {
        let error = |raw: &str| parse_config(raw).err().unwrap();
        assert!(error("{").contains("EOF"));
        assert!(error(r#"{"host":"h","port":1,"clients":[],"accounts":{}}"#).contains("clients"));
        assert!(
            error(r#"{"host":"h","port":1,"clients":["REPLACE_WITH_UNIQUE_RANDOM_PHONE_TOKEN"],"accounts":{}}"#)
                .contains("random")
        );
        let check = |args: &[&str]| {
            check_record(
                &args.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                &lab(),
            )
        };
        let id = "a".repeat(32);
        assert!(check(&["Claude", &id]).is_ok());
        assert!(check(&["Claude", &id, "Opus"]).is_ok());
        assert_eq!(check(&[]).unwrap_err(), RECORD_USAGE);
        assert_eq!(check(&["Claude"]).unwrap_err(), RECORD_USAGE);
        assert!(check(&["Nope", &id])
            .unwrap_err()
            .contains("Claude, Grok Build"));
        assert!(check(&["Claude", "xyz"]).unwrap_err().contains("32 hex"));
    }
    #[test]
    fn codex() {
        let v = json!({"result":{"rateLimits":{"primary":{"usedPercent":99,"windowDurationMins":300,"resetsAt":1234},"secondary":{"usedPercent":100,"windowDurationMins":10080}}}});
        let w = adapters::parse("Codex", &v).unwrap();
        assert_eq!(w.len(), 2);
        assert_eq!(w[0]["left"], 1.0);
        assert_eq!(w[1]["label"], "Weekly");
        assert!(adapters::parse(
            "Codex",
            &json!({"result":{"rateLimits":{"primary":{"usedPercent":101}}}})
        )
        .is_none());
    }
    #[test]
    fn groups() {
        let v = json!({"command":{"data":{"groups":[{"name":"Group A","buckets":[{"window":"5h","remaining_fraction":0.25,"reset_time":"2026-01-01T00:00:00Z","id":"a"}]}]}}});
        let w = adapters::parse("Antigravity", &v).unwrap();
        assert_eq!(w[0]["left"], 25.0);
        assert_eq!(w[0]["reset"], 1767225600);
        assert!(adapters::parse("Antigravity", &json!({})).is_none());
    }
    #[test]
    fn history() {
        let cfg: Config = serde_json::from_value(
            json!({"accounts":{"Codex":"a"},"host":"Lab","port":8787,"clients":[]}),
        )
        .unwrap();
        let c = db(":memory:");
        save(&c, "Codex", "a", now() - 700, &json!([{"id":"a"}])).unwrap();
        assert_eq!(read(&c, &cfg, "snapshot")["data"][0]["status"], "stale");
        save(&c, "Codex", "a", now(), &Value::Null).unwrap();
        assert_eq!(read(&c, &cfg, "snapshot")["data"][0]["status"], "error");
        assert_eq!(
            read(&c, &cfg, "history?days=9")["data"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
    #[test]
    fn grok_and_claude() {
        let g = json!({"status":"ok","plan":"Pro","period":"weekly","usedPercent":42.5,"resetsAt":"2026-06-08T00:00:00Z"});
        let gw = adapters::parse("Grok Build", &g).unwrap();
        assert_eq!(gw.len(), 1);
        assert_eq!(gw[0]["pool"], "Pro");
        assert_eq!(gw[0]["id"], "weekly");
        assert_eq!(gw[0]["left"], 57.5);
        let g_acp = json!({"jsonrpc":"2.0","id":2,"result":{"config":{"creditUsagePercent":14.0,"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","end":"2027-01-01T21:39:07.722+00:00"}},"subscription_tier":"SuperGrok"}});
        let gw_acp = adapters::parse("Grok Build", &g_acp).unwrap();
        assert_eq!(gw_acp[0]["pool"], "SuperGrok");
        assert_eq!(gw_acp[0]["left"], 86.0);
        assert!(
            adapters::parse("Grok Build", &json!({"status":"error","usedPercent":10})).is_none()
        );

        let c = json!({"rate_limits":{"five_hour":{"used_percentage":24.5,"resets_at":1786099200},"seven_day":{"used_percentage":30.0,"resets_at":"2026-06-08T00:00:00Z"}}});
        let cw = adapters::parse("Claude", &c).unwrap();
        assert_eq!(cw.len(), 2);
        assert_eq!(cw[0]["id"], "short");
        assert_eq!(cw[0]["left"], 75.5);
        assert_eq!(cw[0]["reset"], 1786099200);
        assert_eq!(cw[1]["id"], "weekly");
        assert_eq!(cw[1]["left"], 70.0);
        assert!(adapters::parse("Claude", &json!({})).is_none());
    }
    #[test]
    fn status_formatting() {
        let snap = json!({
            "schema": 1,
            "host": "Studio",
            "time": 10000,
            "demo": "",
            "data": [
                {
                    "provider": "Codex",
                    "account": "work",
                    "observed": 9880,
                    "status": "ok",
                    "windows": [
                        {"pool": "codex", "id": "primary", "label": "5-hour", "left": 80.0, "reset": 12520},
                        {"pool": "codex", "id": "secondary", "label": "Weekly", "left": 45.0, "reset": 197200}
                    ]
                },
                {
                    "provider": "Claude",
                    "account": "default",
                    "observed": 0,
                    "status": "unavailable",
                    "windows": []
                }
            ]
        });
        let models = vec![
            ("Claude".into(), "Opus".into(), 34),
            ("Codex".into(), "gpt-5-codex".into(), 16),
        ];
        let plain = format_status(&snap, &models, false, 80);
        assert!(plain.starts_with("Codex is ready\n"), "{plain}");
        assert!(!plain.contains('\x1b'));
        assert!(plain.lines().all(|l| l.chars().count() <= 80), "{plain}");
        for text in [
            "5-hour left",
            "Weekly left",
            "80%",
            "Resets in 42m",
            "Resets in 2d 4h",
            "Shows after your next Claude Code session",
            "Opus",
            "34 runs",
        ] {
            assert!(plain.contains(text), "{text} missing in {plain}");
        }
        // Each reset time starts under its bar.
        let columns = |line: &str, text: &str| -> Vec<usize> {
            line.match_indices(text)
                .map(|(i, _)| line[..i].chars().count())
                .collect()
        };
        let lines: Vec<_> = plain.lines().collect();
        let i = lines.iter().position(|l| l.contains("Resets in")).unwrap();
        let bars: Vec<_> = columns(lines[i - 1], " ━").iter().map(|c| c + 1).collect();
        assert_eq!(bars, columns(lines[i], "Resets in"));
        // Colour changes nothing but the codes.
        let mut bare = format_status(&snap, &models, true, 80);
        for code in ["\x1b[0m", "\x1b[1m", "\x1b[2m", "\x1b[1;31m", "\x1b[1;32m"] {
            bare = bare.replace(code, "");
        }
        let trimmed: Vec<_> = bare.lines().map(str::trim_end).collect();
        assert_eq!(trimmed, lines);
        // Green while there is plenty left, red from 20%.
        let mut low = snap.clone();
        low["data"][0]["windows"][1]["left"] = json!(20.0);
        let low = format_status(&low, &models, true, 80);
        assert!(low.contains("\x1b[1;32m80%"), "{low}");
        assert!(low.contains("\x1b[1;31m20%"), "{low}");
        // Phone terminals: nothing wraps, and every column still lines up.
        let mut phone = snap.clone();
        phone["data"][0]["windows"][1]["reset"] = json!(10_000 + 22 * 3600 + 21 * 60);
        for screen in [40, 52, 60, 80] {
            let text = format_status(&phone, &models, false, screen);
            let wide = text.lines().find(|l| l.chars().count() > screen);
            assert_eq!(wide.filter(|l| !l.starts_with("Shows after")), None);
            assert!(text.contains("Resets in 22h 21m"), "{text}");
            let starts: Vec<_> = text.lines().flat_map(|l| columns(l, "Resets in")).collect();
            assert_eq!(starts.len(), 2);
            assert_eq!(starts[0] == starts[1], screen < 80, "{text}");
        }
    }
    #[test]
    fn status_headline() {
        let t = 10_000;
        let window = |pool: &str, left: f64, reset: i64| json!({"pool": pool, "id": pool, "label": "5h", "minutes": 300, "left": left, "reset": reset});
        let tool = |name: &str, windows: Vec<Value>| json!({"provider": name, "account": "a", "observed": t, "status": "ok", "windows": windows});
        let up = |name| tool(name, vec![window("default", 50.0, t + 600)]);
        let down = |name, wait| tool(name, vec![window("default", 0.0, t + wait)]);
        let say = |rows: &[Value]| headline(rows, t);
        assert_eq!(say(&[up("A"), up("B")]), "All tools are ready");
        assert_eq!(say(&[up("A"), down("B", 3600)]), "B is out for 1h");
        assert_eq!(
            say(&[down("A", 3600), down("B", 60)]),
            "All tools are out. B is back in 1m."
        );
        assert_eq!(
            say(&[up("A"), down("B", 60), down("C", 90)]),
            "B and C are out. B is back in 1m."
        );
        // A pool with quota left keeps the tool usable, unless a shared limit is spent.
        let pools = vec![window("x", 0.0, t + 60), window("y", 5.0, t + 60)];
        assert_eq!(say(&[tool("A", pools.clone())]), "A is ready");
        let shared = [pools, vec![window("*", 0.0, t + 120)]].concat();
        assert_eq!(say(&[tool("A", shared)]), "A is out for 2m");
        let mut old = up("A");
        old["observed"] = json!(t - 3600);
        assert_eq!(say(&[old.clone()]), "No recent data");
        assert_eq!(status_note(&old, t), "Updated 1h ago");
        assert_eq!(say(&[tool("A", vec![])]), "No recent data");
    }
    #[test]
    fn pair_uri_and_qr() {
        let uri = pairing_uri("HTTPS://Studio.Tail123.ts.net/", "a".repeat(32).as_str()).unwrap();
        assert_eq!(
            uri,
            format!(
                "privatequota://pair?url=https%3A%2F%2Fstudio.tail123.ts.net&token={}",
                "a".repeat(32)
            )
        );
        assert!(render_qr(&uri).contains('█'));
        let port = |p: &str| pairing_uri(&format!("https://studio.tail123.ts.net:{p}"), "tok");
        assert!(port("8787").unwrap().contains(".ts.net%3A8787&"));
        assert!(port("443").unwrap().contains(".ts.net&"));
        for bad in ["", "0", "70000", "+80", "80:80", "80/x"] {
            assert!(port(bad).is_err(), "{bad}");
        }
        assert!(pairing_uri("http://studio.tail123.ts.net", "tok").is_err());
        assert!(pairing_uri("https://foo.ts.net", "tok").is_err());
        assert!(pairing_uri("https://example.com", "tok").is_err());
        assert!(pairing_uri("https://studio.tail123.ts.net", "").is_err());
    }
}
