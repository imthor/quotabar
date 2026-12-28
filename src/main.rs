mod adapters;
mod setup;
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;
use tiny_http::{Header, Method, Response, Server};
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
    let c = Connection::open(path).unwrap();
    c.busy_timeout(Duration::from_secs(5)).unwrap();
    c.execute_batch(
        "PRAGMA journal_mode=WAL;
 CREATE TABLE IF NOT EXISTS samples(p TEXT,a TEXT,t INTEGER,data TEXT,PRIMARY KEY(p,a,t));
 CREATE TABLE IF NOT EXISTS events(p TEXT,a TEXT,t INTEGER,id TEXT,model TEXT NOT NULL DEFAULT '',PRIMARY KEY(p,a,id));
 CREATE INDEX IF NOT EXISTS chronological ON events(t);",
    )
    .unwrap();
    let _ = c.execute(
        "ALTER TABLE events ADD COLUMN model TEXT NOT NULL DEFAULT ''",
        [],
    );
    c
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
    let tx = c.unchecked_transaction()?;
    tx.execute(
        "INSERT OR REPLACE INTO samples VALUES(?,?,?,?)",
        params![p, a, t, rows.to_string()],
    )?;
    tx.execute("DELETE FROM samples WHERE t<?", [t - 30 * 86400])?;
    tx.execute("DELETE FROM events WHERE t<?", [t - 366 * 86400])?;
    tx.commit()
}
fn query(c: &Connection, cfg: &Config, path: &str) -> Value {
    let mut data = vec![];
    let t = now();
    let (route, args) = path.split_once('?').unwrap_or((path, ""));
    let arg = |name: &str| {
        args.split('&')
            .filter_map(|x| x.split_once('='))
            .find(|x| x.0 == name)
            .map(|x| x.1)
    };
    let days = arg("days")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(7)
        .clamp(1, 30);
    for (p, a) in &cfg.accounts {
        if route == "activity" {
            let mut q = c
                .prepare("SELECT t,id,model FROM events WHERE p=? AND a=? AND t>=? ORDER BY t DESC LIMIT 50000")
                .unwrap();
            for x in q
                .query_map(params![p, a, t - 366 * 86400], |r| {
                    Ok(json!({
                        "provider": p,
                        "account": a,
                        "time": r.get::<_, i64>(0)?,
                        "id": r.get::<_, String>(1)?,
                        "model": r.get::<_, String>(2)?,
                    }))
                })
                .unwrap()
            {
                data.push(x.unwrap())
            }
        } else if route == "snapshot" || route == "history" {
            let history = route == "history";
            if history
                && (arg("provider").is_some_and(|v| v != p)
                    || arg("account").is_some_and(|v| v != a))
            {
                continue;
            }
            let mut q = c
                .prepare(
                    "SELECT t,data FROM samples WHERE p=? AND a=? AND t>=? ORDER BY t DESC LIMIT ?",
                )
                .unwrap();
            let mut found = false;
            let mut failed = false;
            for x in q
                .query_map(
                    params![
                        p,
                        a,
                        if history { t - days * 86400 } else { 0 },
                        if history { 9000 } else { 1 }
                    ],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
                )
                .unwrap()
            {
                let (at, s) = x.unwrap();
                let mut windows: Value = serde_json::from_str(&s).unwrap();
                if windows.is_null() {
                    failed = true;
                    continue;
                }
                if history {
                    if let Some(id) = arg("bucket") {
                        windows.as_array_mut().unwrap().retain(|w| w["id"] == id);
                    }
                }
                data.push(json!({"provider":p,"account":a,"observed":at,"windows":windows,"status":if !history&&t-at>660{"stale"}else{"ok"}}));
                found = true;
            }
            if !history && !found {
                let supported = matches!(
                    p.as_str(),
                    "Antigravity" | "Codex" | "Claude" | "Grok Build"
                );
                let last:Option<(i64,String)>=c.query_row("SELECT t,data FROM samples WHERE p=? AND a=? AND data!='null' ORDER BY t DESC LIMIT 1",[p,a],|r|Ok((r.get(0)?,r.get(1)?))).ok();
                let (at, w) = last.unwrap_or((0, "[]".into()));
                data.push(json!({"provider":p,"account":a,"observed":at,"windows":serde_json::from_str::<Value>(&w).unwrap(),"status":if !supported{"unsupported"}else if failed{"error"}else{"unavailable"}}));
            }
        }
    }
    json!({"schema":1,"host":cfg.host,"time":t,"demo":"","data":data})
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
    let host = base.strip_prefix("https://").ok_or(
        "URL must be a private Tailscale HTTPS origin (https://<device>.<tailnet>.ts.net)",
    )?;
    if !host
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
        percent_encode(&base),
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
    let conn = Connection::open_with_flags(
        directory.join("quota.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
    )
    .ok()?;
    conn.busy_timeout(Duration::from_millis(200)).ok()?;
    let _ = conn.execute(
        "ALTER TABLE events ADD COLUMN model TEXT NOT NULL DEFAULT ''",
        [],
    );
    conn.execute(
        "INSERT OR IGNORE INTO events(p,a,t,id,model) VALUES('Codex',?,?,?,?)",
        params![alias, now(), id, model],
    )
    .ok()?;
    Some(())
}
// Deserialize only hook_event_name, opaque turn/session ID, and optional model from Grok hooks.
fn grok_hook(directory: &std::path::Path) -> Option<()> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Hook {
        #[serde(default)]
        hook_event_name: String,
        #[serde(default)]
        turn_id: String,
        #[serde(default)]
        session_id: String,
        #[serde(default)]
        model: Value,
    }
    let hook: Hook = serde_json::from_reader(std::io::stdin().lock().take(4 * 1024 * 1024)).ok()?;
    if !matches!(hook.hook_event_name.as_str(), "Stop" | "SessionEnd") {
        return None;
    }
    let id = normalize_hex_id(&hook.turn_id).or_else(|| normalize_hex_id(&hook.session_id))?;
    let model = extract_model(&hook.model);
    let cfg: Config =
        serde_json::from_slice(&std::fs::read(directory.join("config.json")).ok()?).ok()?;
    let alias = cfg.accounts.get("Grok Build")?;
    let conn = Connection::open(directory.join("quota.db")).ok()?;
    conn.busy_timeout(Duration::from_millis(200)).ok()?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
 CREATE TABLE IF NOT EXISTS samples(p TEXT,a TEXT,t INTEGER,data TEXT,PRIMARY KEY(p,a,t));
 CREATE TABLE IF NOT EXISTS events(p TEXT,a TEXT,t INTEGER,id TEXT,model TEXT NOT NULL DEFAULT '',PRIMARY KEY(p,a,id));
 CREATE INDEX IF NOT EXISTS chronological ON events(t);",
    )
    .ok()?;
    let _ = conn.execute(
        "ALTER TABLE events ADD COLUMN model TEXT NOT NULL DEFAULT ''",
        [],
    );
    conn.execute(
        "INSERT INTO events(p,a,t,id,model) VALUES('Grok Build',?,?,?,?)
         ON CONFLICT(p,a,id) DO UPDATE SET model=CASE WHEN excluded.model!='' THEN excluded.model ELSE events.model END",
        params![alias, now(), id, model],
    )
    .ok()?;
    Some(())
}
// Deserialize only rate_limits, optional model, and opaque session/turn ID from Claude Code JSON.
fn claude_status(directory: &std::path::Path) -> Option<String> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Payload {
        #[serde(default)]
        rate_limits: Value,
        #[serde(default)]
        model: Value,
        #[serde(default)]
        session_id: String,
        #[serde(default)]
        turn_id: String,
    }
    let payload: Payload =
        serde_json::from_reader(std::io::stdin().lock().take(4 * 1024 * 1024)).ok()?;
    let rows = if payload.rate_limits.is_null() {
        None
    } else {
        adapters::parse("Claude", &json!({"rate_limits": payload.rate_limits}))
    };
    let model = extract_model(&payload.model);
    let event_id =
        normalize_hex_id(&payload.turn_id).or_else(|| normalize_hex_id(&payload.session_id));
    if rows.is_none() && (event_id.is_none() || model.is_empty()) {
        return None;
    }
    let cfg: Config =
        serde_json::from_slice(&std::fs::read(directory.join("config.json")).ok()?).ok()?;
    let alias = cfg.accounts.get("Claude")?;
    let conn = Connection::open(directory.join("quota.db")).ok()?;
    conn.busy_timeout(Duration::from_millis(200)).ok()?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
 CREATE TABLE IF NOT EXISTS samples(p TEXT,a TEXT,t INTEGER,data TEXT,PRIMARY KEY(p,a,t));
 CREATE TABLE IF NOT EXISTS events(p TEXT,a TEXT,t INTEGER,id TEXT,model TEXT NOT NULL DEFAULT '',PRIMARY KEY(p,a,id));
 CREATE INDEX IF NOT EXISTS chronological ON events(t);",
    )
    .ok()?;
    let _ = conn.execute(
        "ALTER TABLE events ADD COLUMN model TEXT NOT NULL DEFAULT ''",
        [],
    );
    let t = now();
    if let Some(id) = event_id {
        let _ = conn.execute(
            "INSERT INTO events(p,a,t,id,model) VALUES('Claude',?,?,?,?)
             ON CONFLICT(p,a,id) DO UPDATE SET model=CASE WHEN excluded.model!='' THEN excluded.model ELSE events.model END",
            params![alias, t, id, model],
        );
    }
    let rows = rows?;
    save(&conn, "Claude", alias, t, &json!(rows)).ok()?;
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
fn format_age(now_ts: i64, observed: i64) -> String {
    if observed <= 0 {
        return String::new();
    }
    let diff = (now_ts - observed).max(0);
    if diff < 60 {
        "just now".into()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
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
fn format_status(snap: &Value, top_models: &[(String, String, i64)]) -> String {
    use std::fmt::Write as _;
    let host = snap["host"].as_str().unwrap_or("QuotaBar");
    let now_ts = snap["time"].as_i64().unwrap_or_else(now);
    let mut out = String::new();
    let Some(rows) = snap["data"].as_array() else {
        let _ = writeln!(&mut out, "QuotaBar · {host}");
        let _ = writeln!(&mut out, "{}", "─".repeat(56));
        return out;
    };
    let window_label = |w: &Value, multi_pool: bool| -> String {
        let pool = w["pool"].as_str().unwrap_or("default");
        let raw_label = w["label"]
            .as_str()
            .or_else(|| w["id"].as_str())
            .unwrap_or("window");
        if multi_pool || (!matches!(pool, "default" | "*" | "codex") && !pool.is_empty()) {
            format!("{pool} · {raw_label}")
        } else {
            raw_label.to_string()
        }
    };
    let mut label_width = 16usize;
    for row in rows {
        if let Some(ws) = row["windows"].as_array() {
            let multi_pool = ws
                .iter()
                .filter_map(|w| w["pool"].as_str())
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                > 1;
            for w in ws {
                label_width = label_width.max(window_label(w, multi_pool).chars().count());
            }
        }
    }
    for (p, m, _) in top_models {
        label_width = label_width.max(format!("{m} ({p})").chars().count());
    }
    label_width = label_width.min(34);
    let line_width = (label_width + 40).max(56);
    let _ = writeln!(&mut out, "QuotaBar · {host}");
    let _ = writeln!(&mut out, "{}", "─".repeat(line_width));
    if rows.is_empty() {
        let _ = writeln!(&mut out, "No accounts configured.");
        return out;
    }
    let mut any_unavailable = false;
    for (idx, row) in rows.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let provider = row["provider"].as_str().unwrap_or("?");
        let account = row["account"].as_str().unwrap_or("");
        let status = row["status"].as_str().unwrap_or("unknown");
        let observed = row["observed"].as_i64().unwrap_or(0);
        let age = format_age(now_ts, observed);
        let state = if age.is_empty() {
            status.to_string()
        } else {
            format!("{status} · {age}")
        };
        let header = format!("{provider} ({account})");
        let pad = line_width.saturating_sub(header.chars().count() + state.chars().count());
        let _ = writeln!(&mut out, "{header}{}{state}", " ".repeat(pad.max(2)));

        let windows = row["windows"].as_array();
        let has_windows = windows.is_some_and(|w| !w.is_empty());
        if let Some(ws) = windows {
            let multi_pool = ws
                .iter()
                .filter_map(|w| w["pool"].as_str())
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                > 1;
            for w in ws {
                let label = window_label(w, multi_pool);
                let left = w["left"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0);
                let filled = ((left / 5.0).round() as usize).min(20);
                let bar = format!("{}{}", "█".repeat(filled), "░".repeat(20 - filled));
                let reset_str = w["reset"]
                    .as_i64()
                    .map(|r| format!("  resets in {}", format_countdown(r - now_ts)))
                    .unwrap_or_default();
                let _ = writeln!(
                    &mut out,
                    "  {label:<label_width$} [{bar}] {:>3}%{reset_str}",
                    left.round() as i64
                );
            }
        }
        if !has_windows {
            match status {
                "unavailable" => {
                    any_unavailable = true;
                    if provider == "Claude" {
                        let _ = writeln!(
                            &mut out,
                            "  no samples yet (configure Claude Code statusLine hook)"
                        );
                    } else {
                        let _ = writeln!(&mut out, "  no samples yet");
                    }
                }
                "error" => {
                    let _ = writeln!(&mut out, "  last read failed");
                }
                "unsupported" => {
                    let _ = writeln!(&mut out, "  unsupported provider");
                }
                _ => {
                    let _ = writeln!(&mut out, "  no quota windows reported");
                }
            }
        }
    }
    if !top_models.is_empty() {
        let total: i64 = top_models.iter().map(|(_, _, n)| *n).sum();
        let _ = writeln!(&mut out, "\nTop models (30d)");
        for (p, m, n) in top_models {
            let pct = if total > 0 {
                (*n as f64 * 100.0) / total as f64
            } else {
                0.0
            };
            let filled = ((pct / 5.0).round() as usize).min(20);
            let bar = format!("{}{}", "█".repeat(filled), "░".repeat(20 - filled));
            let label = format!("{m} ({p})");
            let _ = writeln!(
                &mut out,
                "  {label:<label_width$} [{bar}] {:>3}%  ({n} {})",
                pct.round() as i64,
                if *n == 1 { "run" } else { "runs" }
            );
        }
    }
    if any_unavailable {
        let _ = writeln!(
            &mut out,
            "\nTip: run `quotabar status --live` to poll CLIs now."
        );
    }
    out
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
  quotabar hook <claude|codex|grok> [dir] Provider hook handler (reads JSON on stdin)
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
                let _ = grok_hook(&dir);
                println!("{{}}");
            }
            Some("-h" | "--help") | None => {
                println!(
                    "Usage: quotabar hook <claude|codex|grok> [dir]\n\nProvider hook handlers (read minimal JSON from stdin):\n  claude  Claude Code statusLine hook (records 5h/7d rate limits & model)\n  codex   Codex Stop hook (records completed run events & optional model)\n  grok    Grok Build Stop/SessionEnd hook (records completed run events & model)"
                );
            }
            Some(other) => {
                eprintln!("Unknown hook target: {other} (expected `claude`, `codex`, or `grok`)");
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
        let c: Config = serde_json::from_str(&raw).expect("Invalid config");
        assert!(
            !c.clients.is_empty()
                && c.clients
                    .iter()
                    .all(|s| s.len() >= 32 && !s.starts_with("REPLACE"))
        );
        c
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
        println!("Scan in QuotaBar -> Devices -> Scan QR code. Keep this terminal private.");
        return;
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
        let snap = query(&c, &cfg, "snapshot");
        if status_json {
            println!("{}", serde_json::to_string_pretty(&snap).unwrap());
        } else {
            let models = query_top_models(&c, 30);
            print!("{}", format_status(&snap, &models));
        }
        return;
    }
    if args.first().is_some_and(|s| s == "record") {
        let p = &args[1];
        let id = &args[2];
        let model = args.get(3).map(|s| sanitize_model(s)).unwrap_or_default();
        assert!(id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()));
        c.execute(
            "INSERT OR IGNORE INTO events(p,a,t,id,model) VALUES(?,?,?,?,?)",
            params![p, cfg.accounts[p], now(), id, model],
        )
        .unwrap();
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
    println!("http://127.0.0.1:{}", cfg.port);
    for req in server.incoming_requests() {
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
                &cfg,
                header("authorization")
                    .strip_prefix("Bearer ")
                    .unwrap_or(""),
            ) {
                (401, "text/plain", String::new())
            } else if !matches!(route, "snapshot" | "activity" | "history" | "health") {
                (404, "text/plain", String::new())
            } else {
                (
                    200,
                    "application/json",
                    query(&c, &cfg, &req.url()[8..]).to_string(),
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
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(query(&c, &cfg, "snapshot")["data"][0]["status"], "stale");
        save(&c, "Codex", "a", now(), &Value::Null).unwrap();
        assert_eq!(query(&c, &cfg, "snapshot")["data"][0]["status"], "error");
        assert_eq!(
            query(&c, &cfg, "history?days=9")["data"]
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
        let rendered = format_status(&snap, &models);
        assert!(rendered.contains("QuotaBar · Studio"));
        assert!(rendered.contains("Codex (work)"));
        assert!(rendered.contains("ok · 2m ago"));
        assert!(rendered.contains("[████████████████░░░░]  80%  resets in 42m"));
        assert!(rendered.contains("resets in 2d 4h"));
        assert!(rendered.contains("Claude (default)"));
        assert!(rendered.contains("Top models (30d)"));
        assert!(rendered.contains("Opus (Claude)"));
        assert!(rendered.contains("(34 runs)"));
        assert!(rendered.contains("quotabar status --live"));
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
        assert!(pairing_uri("http://studio.tail123.ts.net", "tok").is_err());
        assert!(pairing_uri("https://foo.ts.net", "tok").is_err());
        assert!(pairing_uri("https://example.com", "tok").is_err());
        assert!(pairing_uri("https://studio.tail123.ts.net", "").is_err());
    }
}
