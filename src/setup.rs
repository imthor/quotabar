use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};

pub fn default_data_dir() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(local).join("quotabar"));
        }
        if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(profile)
                .join("AppData")
                .join("Local")
                .join("quotabar"));
        }
        Err("Neither LOCALAPPDATA nor USERPROFILE is set".into())
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .ok_or_else(|| "HOME environment variable is not set".to_string())?;
        Ok(PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("quotabar"))
    }
}

pub fn resolve_data_dir() -> PathBuf {
    let cwd = PathBuf::from(".");
    if cwd.join("config.json").is_file() {
        return cwd;
    }
    default_data_dir().unwrap_or(cwd)
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("Failed to generate random token: {e}"))?;
    let mut out = String::with_capacity(64);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    Ok(out)
}

fn detect_host() -> String {
    if let Ok(out) = Command::new("hostname").output() {
        if out.status.success() {
            let raw = String::from_utf8_lossy(&out.stdout);
            let trimmed = raw.trim().trim_end_matches(".local");
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim().trim_end_matches(".local");
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    "QuotaBar".to_string()
}

fn cli_on_path(name: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    #[cfg(windows)]
    let exts: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into())
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect();

    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return true;
        }
        #[cfg(windows)]
        for ext in &exts {
            let with_ext = dir.join(format!("{name}{ext}"));
            if with_ext.is_file() {
                return true;
            }
        }
    }
    false
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn detect_accounts() -> BTreeMap<String, String> {
    let mut accounts = BTreeMap::new();
    if cli_on_path("codex") {
        accounts.insert("Codex".into(), "default".into());
    }
    if cli_on_path("agy") {
        accounts.insert("Antigravity".into(), "default".into());
    }
    if accounts.is_empty() {
        accounts.insert("Codex".into(), "default".into());
        accounts.insert("Antigravity".into(), "default".into());
    }
    accounts
}

fn write_private_file(path: &Path, content: &str) -> Result<(), String> {
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    opts.mode(0o600);
    let mut file = opts
        .open(path)
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    file.write_all(content.as_bytes())
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    #[cfg(unix)]
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .map_err(|e| format!("Failed to set permissions on {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(any(target_os = "macos", test))]
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(any(target_os = "macos", test))]
fn render_launchd_plist(exe: &Path, data_dir: &Path, path_env: &str) -> String {
    let log = data_dir.join("quotabar.log");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>app.privatequota</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
  </array>
  <key>WorkingDirectory</key>
  <string>{}</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>{}</string>
  </dict>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>StandardOutPath</key>
  <string>{}</string>
  <key>StandardErrorPath</key>
  <string>{}</string>
</dict>
</plist>
"#,
        xml_escape(&exe.to_string_lossy()),
        xml_escape(&data_dir.to_string_lossy()),
        xml_escape(path_env),
        xml_escape(&log.to_string_lossy()),
        xml_escape(&log.to_string_lossy()),
    )
}

#[cfg(any(target_os = "linux", test))]
fn render_systemd_unit(exe: &Path, data_dir: &Path, path_env: &str) -> String {
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "[Unit]\nDescription=QuotaBar local AI quota collector\nAfter=network.target\n\n[Service]\nWorkingDirectory={}\nExecStart={}\nEnvironment=\"PATH={}\"\nRestart=on-failure\nRestartSec=5\nUMask=0077\n\n[Install]\nWantedBy=default.target\n",
        data_dir.display(),
        exe.display(),
        esc(path_env),
    )
}

#[cfg(target_os = "macos")]
fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "HOME environment variable is not set".to_string())
}

#[cfg(target_os = "linux")]
fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "HOME environment variable is not set".to_string())
}

#[cfg(target_os = "macos")]
fn current_uid(path: &Path) -> u32 {
    fs::metadata(path)
        .or_else(|_| fs::metadata(home_dir().unwrap_or_else(|_| PathBuf::from("."))))
        .map(|m| m.uid())
        .unwrap_or(0)
}

fn install_service(exe: &Path, data_dir: &Path) -> Result<(), String> {
    let path_env = std::env::var("PATH").unwrap_or_default();

    #[cfg(target_os = "macos")]
    {
        let agents_dir = home_dir()?.join("Library").join("LaunchAgents");
        fs::create_dir_all(&agents_dir)
            .map_err(|e| format!("Failed to create {}: {e}", agents_dir.display()))?;
        let plist_path = agents_dir.join("app.privatequota.plist");
        let content = render_launchd_plist(exe, data_dir, &path_env);
        fs::write(&plist_path, content)
            .map_err(|e| format!("Failed to write {}: {e}", plist_path.display()))?;
        let uid = current_uid(data_dir);
        let domain = format!("gui/{uid}");
        let _ = Command::new("launchctl")
            .args(["bootout", &format!("{domain}/app.privatequota")])
            .output();
        match Command::new("launchctl")
            .arg("bootstrap")
            .arg(&domain)
            .arg(&plist_path)
            .output()
        {
            Ok(out) if out.status.success() => {
                println!(
                    "Installed and started LaunchAgent: {}",
                    plist_path.display()
                );
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr);
                eprintln!(
                    "Warning: LaunchAgent written to {}, but `launchctl bootstrap` failed: {}",
                    plist_path.display(),
                    err.trim()
                );
            }
            Err(err) => {
                eprintln!(
                    "Warning: LaunchAgent written to {}, but could not run `launchctl`: {err}",
                    plist_path.display()
                );
            }
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        let systemd_dir = home_dir()?.join(".config").join("systemd").join("user");
        fs::create_dir_all(&systemd_dir)
            .map_err(|e| format!("Failed to create {}: {e}", systemd_dir.display()))?;
        let unit_path = systemd_dir.join("quotabar.service");
        let content = render_systemd_unit(exe, data_dir, &path_env);
        fs::write(&unit_path, content)
            .map_err(|e| format!("Failed to write {}: {e}", unit_path.display()))?;
        let reload = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .output();
        let enable = Command::new("systemctl")
            .args(["--user", "enable", "--now", "quotabar.service"])
            .output();
        match (reload, enable) {
            (Ok(r), Ok(e)) if r.status.success() && e.status.success() => {
                println!(
                    "Installed and started systemd user service: {}",
                    unit_path.display()
                );
            }
            (_, Ok(e)) => {
                let err = String::from_utf8_lossy(&e.stderr);
                eprintln!(
                    "Warning: systemd unit written to {}, but `systemctl --user enable --now` failed: {}",
                    unit_path.display(),
                    err.trim()
                );
            }
            (_, Err(err)) => {
                eprintln!(
                    "Warning: systemd unit written to {}, but could not run `systemctl`: {err}",
                    unit_path.display()
                );
            }
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let _ = (data_dir, path_env);
        let task_cmd = format!("\"{}\"", exe.display());
        match Command::new("schtasks")
            .args([
                "/Create", "/F", "/TN", "QuotaBar", "/SC", "ONLOGON", "/TR", &task_cmd,
            ])
            .output()
        {
            Ok(out) if out.status.success() => {
                let _ = Command::new("schtasks")
                    .args(["/Run", "/TN", "QuotaBar"])
                    .output();
                println!("Installed and started Task Scheduler job: QuotaBar");
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr);
                eprintln!(
                    "Warning: could not register Task Scheduler job: {}",
                    err.trim()
                );
            }
            Err(err) => {
                eprintln!("Warning: could not run `schtasks`: {err}");
            }
        }
        Ok(())
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = (exe, data_dir, path_env);
        eprintln!("Automatic background service installation is not supported on this OS.");
        Ok(())
    }
}

fn uninstall_service(data_dir: &Path) {
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = home_dir() {
            let plist_path = home
                .join("Library")
                .join("LaunchAgents")
                .join("app.privatequota.plist");
            let uid = current_uid(data_dir);
            let _ = Command::new("launchctl")
                .args(["bootout", &format!("gui/{uid}/app.privatequota")])
                .output();
            if plist_path.exists() {
                if let Err(e) = fs::remove_file(&plist_path) {
                    eprintln!("Warning: failed to remove {}: {e}", plist_path.display());
                } else {
                    println!("Removed LaunchAgent: {}", plist_path.display());
                }
            }
        }
    }

    #[cfg(target_os = "linux")]
    {
        let _ = data_dir;
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "--now", "quotabar.service"])
            .output();
        if let Ok(home) = home_dir() {
            let unit_path = home
                .join(".config")
                .join("systemd")
                .join("user")
                .join("quotabar.service");
            if unit_path.exists() {
                if let Err(e) = fs::remove_file(&unit_path) {
                    eprintln!("Warning: failed to remove {}: {e}", unit_path.display());
                } else {
                    println!("Removed systemd user service: {}", unit_path.display());
                }
            }
        }
        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .output();
    }

    #[cfg(target_os = "windows")]
    {
        let _ = data_dir;
        let _ = Command::new("schtasks")
            .args(["/End", "/TN", "QuotaBar"])
            .output();
        if let Ok(out) = Command::new("schtasks")
            .args(["/Delete", "/TN", "QuotaBar", "/F"])
            .output()
        {
            if out.status.success() {
                println!("Removed Task Scheduler job: QuotaBar");
            }
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = data_dir;
    }
}

pub fn run_setup(args: &[String]) -> Result<(), String> {
    let no_service = args.iter().any(|a| a == "--no-service");
    let data_dir = default_data_dir()?;
    fs::create_dir_all(&data_dir)
        .map_err(|e| format!("Failed to create {}: {e}", data_dir.display()))?;
    #[cfg(unix)]
    fs::set_permissions(&data_dir, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("Failed to set permissions on {}: {e}", data_dir.display()))?;

    let config_path = data_dir.join("config.json");
    let port: u16;
    if config_path.is_file() {
        let raw = fs::read_to_string(&config_path)
            .map_err(|e| format!("Failed to read {}: {e}", config_path.display()))?;
        let val: Value = serde_json::from_str(&raw)
            .map_err(|e| format!("Existing {} is invalid JSON: {e}", config_path.display()))?;
        port = val["port"].as_u64().unwrap_or(8787) as u16;
        println!("Using existing config: {}", config_path.display());
    } else {
        port = 8787;
        let host = detect_host();
        let clients = vec![random_token()?, random_token()?];
        let accounts = detect_accounts();
        let cfg = json!({
            "host": host,
            "port": port,
            "clients": clients,
            "accounts": accounts,
            "origins": []
        });
        let pretty = serde_json::to_string_pretty(&cfg)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        write_private_file(&config_path, &(pretty + "\n"))?;
        println!("Created config: {}", config_path.display());
    }

    if !no_service {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Failed to determine quotabar executable path: {e}"))?;
        let exe = fs::canonicalize(&exe).unwrap_or(exe);
        install_service(&exe, &data_dir)?;
    }

    println!("Dashboard: http://127.0.0.1:{port}/");
    println!(
        "Next: run `quotabar pair` to expose via Tailscale Serve and show the pairing QR code."
    );
    Ok(())
}

pub fn run_uninstall(args: &[String]) -> Result<(), String> {
    let purge = args.iter().any(|a| a == "--purge");
    let data_dir = default_data_dir()?;

    let port = fs::read_to_string(data_dir.join("config.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v["port"].as_u64())
        .unwrap_or(8787) as u16;

    uninstall_service(&data_dir);
    remove_tailscale_serve_if_owned(port);

    if purge {
        if data_dir.exists() {
            fs::remove_dir_all(&data_dir)
                .map_err(|e| format!("Failed to remove {}: {e}", data_dir.display()))?;
            println!("Removed data directory: {}", data_dir.display());
        }
    } else if data_dir.exists() {
        println!(
            "Data preserved at {} (run `quotabar uninstall --purge` to delete config and history).",
            data_dir.display()
        );
    }

    println!("QuotaBar uninstalled.");
    Ok(())
}

pub fn parse_tailscale_status(raw: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(raw)
        .map_err(|e| format!("Invalid JSON from `tailscale status --json`: {e}"))?;
    if let Some(state) = v["BackendState"].as_str() {
        if state != "Running" {
            return Err(format!(
                "Tailscale is not connected (state: {state}). Run `tailscale up` first."
            ));
        }
    }
    let dns = v["Self"]["DNSName"]
        .as_str()
        .unwrap_or("")
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if dns.is_empty() || !dns.ends_with(".ts.net") {
        return Err(
            "Could not detect Tailscale MagicDNS hostname. Enable MagicDNS and HTTPS in your Tailscale admin console, or pass an explicit URL: quotabar pair https://<device>.<tailnet>.ts.net"
                .into(),
        );
    }
    Ok(format!("https://{dns}"))
}

pub fn parse_serve_root_proxy(raw: &str) -> Option<String> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let web = v.get("Web")?.as_object()?;
    for (host_port, entry) in web {
        if host_port.ends_with(":443") {
            if let Some(handler) = entry.get("Handlers").and_then(|h| h.get("/")) {
                if let Some(proxy) = handler.get("Proxy").and_then(|p| p.as_str()) {
                    return Some(proxy.trim_end_matches('/').to_string());
                }
                return Some(handler.to_string());
            }
        }
    }
    None
}

fn remove_tailscale_serve_if_owned(port: u16) {
    let Ok(out) = Command::new("tailscale")
        .args(["serve", "status", "--json"])
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let target = format!("http://127.0.0.1:{port}");
    if parse_serve_root_proxy(&String::from_utf8_lossy(&out.stdout)).as_deref()
        == Some(target.as_str())
    {
        if let Ok(off) = Command::new("tailscale")
            .args(["serve", "--https=443", "off"])
            .output()
        {
            if off.status.success() {
                println!("Removed Tailscale Serve route for {target}");
            }
        }
    }
}

pub fn ensure_tailscale_serve(port: u16) -> Result<String, String> {
    let status = Command::new("tailscale")
        .args(["status", "--json"])
        .output()
        .map_err(|_| {
            "Could not run `tailscale`. Install Tailscale or pass an explicit URL: quotabar pair https://<device>.<tailnet>.ts.net"
                .to_string()
        })?;
    if !status.status.success() {
        let err = String::from_utf8_lossy(&status.stderr);
        return Err(format!("`tailscale status --json` failed: {}", err.trim()));
    }
    let url = parse_tailscale_status(&String::from_utf8_lossy(&status.stdout))?;
    let target = format!("http://127.0.0.1:{port}");

    let mut already_configured = false;
    if let Ok(serve_status) = Command::new("tailscale")
        .args(["serve", "status", "--json"])
        .output()
    {
        if serve_status.status.success() {
            if let Some(existing) =
                parse_serve_root_proxy(&String::from_utf8_lossy(&serve_status.stdout))
            {
                if existing == target {
                    already_configured = true;
                } else {
                    return Err(format!(
                        "Tailscale Serve on :443 is already bound to {existing}. Remove it first or pass an explicit URL: quotabar pair {url}"
                    ));
                }
            }
        }
    }

    if !already_configured {
        let serve = Command::new("tailscale")
            .args(["serve", "--bg", &target])
            .output()
            .map_err(|e| format!("Failed to run `tailscale serve --bg`: {e}"))?;
        if !serve.status.success() {
            let err = String::from_utf8_lossy(&serve.stderr);
            let out = String::from_utf8_lossy(&serve.stdout);
            let detail = if !err.trim().is_empty() {
                err.trim()
            } else {
                out.trim()
            };
            return Err(format!("`tailscale serve --bg {target}` failed: {detail}"));
        }
    }

    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailscale_status_parsing() {
        let ok = r#"{"BackendState":"Running","Self":{"DNSName":"Studio.Tail123.ts.net."}}"#;
        assert_eq!(
            parse_tailscale_status(ok).unwrap(),
            "https://studio.tail123.ts.net"
        );
        let stopped = r#"{"BackendState":"Stopped","Self":{"DNSName":"studio.tail123.ts.net."}}"#;
        assert!(parse_tailscale_status(stopped).is_err());
        let no_dns = r#"{"BackendState":"Running","Self":{"DNSName":""}}"#;
        assert!(parse_tailscale_status(no_dns).is_err());
    }

    #[test]
    fn serve_status_parsing() {
        assert_eq!(parse_serve_root_proxy("{}"), None);
        let active = r#"{"Web":{"studio.tail123.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:8787"}}}}}"#;
        assert_eq!(
            parse_serve_root_proxy(active).as_deref(),
            Some("http://127.0.0.1:8787")
        );
        let other = r#"{"Web":{"studio.tail123.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:3000/"}}}}}"#;
        assert_eq!(
            parse_serve_root_proxy(other).as_deref(),
            Some("http://127.0.0.1:3000")
        );
    }

    #[test]
    fn service_templates() {
        let plist = render_launchd_plist(
            Path::new("/usr/local/bin/quotabar"),
            Path::new("/Users/me/.local/share/quotabar"),
            "/usr/local/bin:/usr/bin",
        );
        assert!(plist.contains("<string>app.privatequota</string>"));
        assert!(plist.contains("<string>/usr/local/bin/quotabar</string>"));
        assert!(plist.contains("<string>/Users/me/.local/share/quotabar</string>"));
        assert_eq!(xml_escape("a&b<c>"), "a&amp;b&lt;c&gt;");

        let unit = render_systemd_unit(
            Path::new("/home/me/.cargo/bin/quotabar"),
            Path::new("/home/me/.local/share/quotabar"),
            "/home/me/.local/bin:/usr/bin",
        );
        assert!(unit.contains("WorkingDirectory=/home/me/.local/share/quotabar"));
        assert!(unit.contains("ExecStart=/home/me/.cargo/bin/quotabar"));
        assert!(unit.contains("UMask=0077"));
    }

    #[test]
    fn random_token_format() {
        let a = random_token().unwrap();
        let b = random_token().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
