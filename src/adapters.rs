use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use wait_timeout::ChildExt;

pub fn parse(provider: &str, v: &Value) -> Option<Vec<Value>> {
    let mut rows = vec![];
    let mut add =
        |pool: &str, id: &str, label: &str, left: f64, reset: &Value, minutes: Option<u64>| {
            if !(0.0..=100.).contains(&left) || id.is_empty() {
                return None;
            }
            let at = match reset {
                Value::Null => None,
                Value::String(s) => Some(OffsetDateTime::parse(s, &Rfc3339).ok()?.unix_timestamp()),
                _ => Some(reset.as_i64()?),
            };
            rows.push(
                json!({"pool":pool,"id":id,"label":label,"left":left,"reset":at,"minutes":minutes}),
            );
            Some(())
        };
    if provider == "Codex" {
        let result = &v["result"];
        let pools = match result["rateLimitsByLimitId"]
            .as_object()
            .filter(|m| !m.is_empty())
        {
            Some(m) => m.iter().map(|(k, v)| (k.as_str(), v)).collect(),
            None => vec![("codex", &result["rateLimits"])],
        };
        for (pool, limits) in pools {
            for key in ["primary", "secondary"] {
                let b = &limits[key];
                if b.is_null() {
                    continue;
                }
                let mins = b["windowDurationMins"].as_u64();
                let label = match mins {
                    Some(10080) => "Weekly".into(),
                    Some(n) if n % 60 == 0 => format!("{}-hour", n / 60),
                    Some(n) => format!("{n} min"),
                    None => key.into(),
                };
                add(
                    pool,
                    key,
                    &label,
                    100. - b["usedPercent"].as_f64()?,
                    &b["resetsAt"],
                    mins,
                )?;
            }
        }
    } else if provider == "Antigravity" {
        let d = &v["command"]["data"];
        for group in std::iter::once(d).chain(d["groups"].as_array().into_iter().flatten()) {
            let name = if std::ptr::eq(group, d) {
                "*"
            } else {
                group["name"].as_str()?
            };
            for b in group["buckets"].as_array().into_iter().flatten() {
                let w = b["window"].as_str()?;
                let mins = match w {
                    "weekly" => Some(10080),
                    "daily" => Some(1440),
                    _ => w
                        .strip_suffix('h')
                        .and_then(|n| n.parse::<u64>().ok()?.checked_mul(60))
                        .or_else(|| w.strip_suffix('s')?.parse::<u64>().ok().map(|s| s / 60)),
                };
                add(
                    name,
                    b["id"].as_str()?,
                    w,
                    b["remaining_fraction"].as_f64()? * 100.,
                    &b["reset_time"],
                    mins,
                )?;
            }
        }
    }
    (!rows.is_empty()).then_some(rows)
}

pub fn read(provider: &str) -> Option<Vec<Value>> {
    let codex = provider == "Codex";
    let mut child = match if codex {
        let mut c = Command::new("codex");
        c.arg("app-server");
        c
    } else {
        let mut c = Command::new("agy");
        c.args(["usage", "--json"]);
        c
    }
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            eprintln!("quotabar: {provider}: failed to spawn CLI: {err}");
            return None;
        }
    };
    let mut input = child.stdin.take()?;
    let out = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let run = || -> Option<Value> {
            let mut r = BufReader::new(out.take(524289));
            if !codex {
                drop(input);
                let mut buf = Vec::new();
                r.read_to_end(&mut buf).ok()?;
                return (buf.len() <= 524288)
                    .then(|| serde_json::from_slice(&buf).ok())
                    .flatten();
            }
            writeln!(input,"{}",json!({"method":"initialize","id":1,"params":{"clientInfo":{"name":"quotabar","version":env!("CARGO_PKG_VERSION"),"title":"QuotaBar"}}})).ok()?;
            for line in r.lines() {
                let v: Value = serde_json::from_str(&line.ok()?).ok()?;
                if v["id"] == 1 && v.get("result").is_some() {
                    writeln!(
                        input,
                        "{}\n{}",
                        json!({"method":"initialized"}),
                        json!({"method":"account/rateLimits/read","id":2,"params":{}})
                    )
                    .ok()?;
                } else if v["id"] == 2 {
                    return Some(v);
                }
            }
            None
        };
        let _ = tx.send(run());
    });
    let data = match rx.recv_timeout(Duration::from_secs(12)) {
        Ok(Some(v)) => Some(v),
        Ok(None) => {
            eprintln!("quotabar: {provider}: CLI returned unreadable or oversized output");
            None
        }
        Err(_) => {
            eprintln!("quotabar: {provider}: timed out after 12s");
            None
        }
    };
    let success = codex
        || child
            .wait_timeout(Duration::from_millis(500))
            .ok()
            .flatten()
            .is_some_and(|s| s.success());
    let _ = child.kill();
    let _ = child.wait();
    if !success {
        eprintln!("quotabar: {provider}: CLI exited with non-zero status");
        return None;
    }
    let parsed = parse(provider, &data?);
    if parsed.is_none() {
        eprintln!("quotabar: {provider}: unable to parse quota windows from CLI output");
    }
    parsed
}
