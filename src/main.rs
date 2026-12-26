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
 CREATE TABLE IF NOT EXISTS events(p TEXT,a TEXT,t INTEGER,id TEXT,PRIMARY KEY(p,a,id));
 CREATE INDEX IF NOT EXISTS chronological ON events(t);",
    )
    .unwrap();
    c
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
fn query(c: &Connection, cfg: &Config, path: &str, demo: &str) -> Value {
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
            let mut q=c.prepare("SELECT t,id FROM events WHERE p=? AND a=? AND t>=? ORDER BY t DESC LIMIT 50000").unwrap();
            for x in q.query_map(params![p,a,t-366*86400],|r|Ok(json!({"provider":p,"account":a,"time":r.get::<_,i64>(0)?,"id":r.get::<_,String>(1)?}))).unwrap(){data.push(x.unwrap())}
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
                let supported = matches!(p.as_str(), "Antigravity" | "Codex");
                let last:Option<(i64,String)>=c.query_row("SELECT t,data FROM samples WHERE p=? AND a=? AND data!='null' ORDER BY t DESC LIMIT 1",[p,a],|r|Ok((r.get(0)?,r.get(1)?))).ok();
                let (at, w) = last.unwrap_or((0, "[]".into()));
                data.push(json!({"provider":p,"account":a,"observed":at,"windows":serde_json::from_str::<Value>(&w).unwrap(),"status":if !supported{"unsupported"}else if failed{"error"}else{"unavailable"}}));
            }
        }
    }
    json!({"schema":1,"host":cfg.host,"time":t,"demo":demo,"data":data})
}
fn seed(c: &Connection, cfg: &Config, mode: &str) {
    let t = now() - if mode == "stale" { 3600 } else { 0 };
    for (i, (p, a)) in cfg.accounts.iter().enumerate() {
        for n in (0..=24).rev() {
            let blocked = mode == "blocked" || mode == "partial" && i != 2;
            let mut w = vec![];
            for (id, label, left, delay) in [
                (
                    "short",
                    "5-hour",
                    if blocked { 0 } else { [82, 64, 55][i] },
                    2520,
                ),
                (
                    "weekly",
                    "Weekly",
                    if blocked && i != 0 {
                        0
                    } else {
                        [46, 38, 18][i]
                    },
                    [212400, 187200, 352800][i],
                ),
            ] {
                if i == 2 && id == "short" {
                    continue;
                }
                w.push(json!({"pool":"default","id":id,"label":label,"left":(left+n).min(100),"reset":t+delay}));
            }
            save(c, p, a, t - n * 300, &json!(w)).unwrap();
        }
        for j in 0..1400 {
            let i = i as i64;
            c.execute(
                "INSERT OR IGNORE INTO events VALUES(?,?,?,?)",
                params![
                    p,
                    a,
                    t - ((j * 7919 + i * 1327) % 366) * 86400 - ((j * 257 + i * 917) % 72000),
                    j
                ],
            )
            .unwrap();
        }
    }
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
// Deserialize only the hook name and opaque ID. Discard every other field.
fn codex_stop(directory: &std::path::Path) -> Option<()> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Stop {
        hook_event_name: String,
        turn_id: String,
    }
    let stop: Stop = serde_json::from_reader(std::io::stdin().lock().take(4 * 1024 * 1024)).ok()?;
    let id = stop.turn_id.replace('-', "").to_ascii_lowercase();
    if stop.hook_event_name != "Stop"
        || id.len() != 32
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let cfg: Config =
        serde_json::from_slice(&std::fs::read(directory.join("config.json")).ok()?).ok()?;
    let alias = cfg.accounts.get("Codex")?;
    let conn = Connection::open_with_flags(
        directory.join("quota.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE,
    )
    .ok()?;
    conn.busy_timeout(Duration::from_millis(200)).ok()?;
    conn.execute(
        "INSERT OR IGNORE INTO events VALUES('Codex',?,?,?)",
        params![alias, now(), id],
    )
    .ok()?;
    Some(())
}
fn print_help() {
    println!(
        "quotabar {} - Private local AI coding tool quota collector

Usage:
  quotabar                             Start the collector server
  quotabar setup [--no-service]        Create config and install background service
  quotabar uninstall [--purge]         Stop and remove background service
  quotabar pair [url] [client-index]   Show pairing QR (auto-detects Tailscale when url omitted)
  quotabar demo [mode]                 Run in-memory demo (partial|ready|blocked|stale|offline)
  quotabar record <provider> <hex-id>  Record a completed run event
  quotabar codex-stop [dir]            Codex Stop hook handler",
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
        .is_some_and(|s| matches!(s.as_str(), "-V" | "--version"))
    {
        println!("quotabar {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.first().is_some_and(|s| s == "setup") {
        if let Err(err) = setup::run_setup(&args[1..]) {
            eprintln!("quotabar setup: {err}");
            std::process::exit(1);
        }
        return;
    }
    if args.first().is_some_and(|s| s == "uninstall") {
        if let Err(err) = setup::run_uninstall(&args[1..]) {
            eprintln!("quotabar uninstall: {err}");
            std::process::exit(1);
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
    if let Some(cmd) = args.first() {
        if !matches!(cmd.as_str(), "demo" | "pair" | "record") {
            eprintln!("Unknown command: {cmd}. Run `quotabar --help` for usage.");
            std::process::exit(2);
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
    let mode = if args.first().is_some_and(|x| x == "demo") {
        args.get(1).map_or("partial", String::as_str)
    } else {
        ""
    };
    let data_dir = if mode.is_empty() {
        setup::resolve_data_dir()
    } else {
        PathBuf::from(".")
    };
    let cfg: Config = if mode.is_empty() {
        let config_path = data_dir.join("config.json");
        let raw = match std::fs::read_to_string(&config_path) {
            Ok(raw) => raw,
            Err(_) => {
                eprintln!(
                    "No config.json found in current directory or {}. Run `quotabar setup` or `quotabar demo`.",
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
    } else {
        assert!(matches!(
            mode,
            "partial" | "ready" | "blocked" | "stale" | "offline"
        ));
        Config {
            host: "Studio".into(),
            port: 8787,
            clients: vec!["demo".into()],
            origins: vec![],
            accounts: ["Codex", "Antigravity", "Grok Build"]
                .into_iter()
                .map(|s| (s.into(), "Sample".into()))
                .collect(),
        }
    };
    if args.first().is_some_and(|s| s == "pair") {
        let (explicit_url, index): (Option<String>, usize) = match args.get(1) {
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
    let db_path = if mode.is_empty() {
        data_dir.join("quota.db")
    } else {
        PathBuf::from(":memory:")
    };
    let c = db(&db_path);
    if args.first().is_some_and(|s| s == "record") {
        let p = &args[1];
        let id = &args[2];
        assert!(id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()));
        c.execute(
            "INSERT OR IGNORE INTO events VALUES(?,?,?,?)",
            params![p, cfg.accounts[p], now(), id],
        )
        .unwrap();
        return;
    }
    let address = ("127.0.0.1", cfg.port);
    let server = Server::http(address).unwrap();
    if mode.is_empty() {
        for (p, a) in cfg.accounts.clone() {
            if matches!(p.as_str(), "Codex" | "Antigravity") {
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
    } else {
        seed(&c, &cfg, mode)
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
                    query(&c, &cfg, &req.url()[8..], mode).to_string(),
                )
            }
        } else {
            match path {
                "/" => (
                    200,
                    "text/html",
                    include_str!("../web/index.html").replace("DEMO_MODE", mode),
                ),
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
        assert_eq!(
            query(&c, &cfg, "snapshot", "")["data"][0]["status"],
            "stale"
        );
        save(&c, "Codex", "a", now(), &Value::Null).unwrap();
        assert_eq!(
            query(&c, &cfg, "snapshot", "")["data"][0]["status"],
            "error"
        );
        assert_eq!(
            query(&c, &cfg, "history?days=9", "")["data"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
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
