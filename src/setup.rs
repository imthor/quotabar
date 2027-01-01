use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    io::{self, BufRead as _, IsTerminal as _, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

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
    if is_quotabar_config(&cwd.join("config.json")) {
        return cwd;
    }
    default_data_dir().unwrap_or(cwd)
}

/// Many projects have their own config.json, so only a file that parses as ours counts.
fn is_quotabar_config(path: &Path) -> bool {
    fs::read(path).is_ok_and(|raw| serde_json::from_slice::<crate::Config>(&raw).is_ok())
}

pub fn random_token() -> Result<String, String> {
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

/// The Tailscale command. The Mac app contains it but does not add it to PATH,
/// and a shell alias for it is invisible here.
fn tailscale() -> Option<String> {
    if cli_on_path("tailscale") {
        return Some("tailscale".into());
    }
    let app = std::env::var("QUOTABAR_TAILSCALE_APP")
        .unwrap_or_else(|_| "/Applications/Tailscale.app/Contents/MacOS/Tailscale".into());
    (cfg!(target_os = "macos") && is_executable(Path::new(&app))).then_some(app)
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
    if cli_on_path("claude") {
        accounts.insert("Claude".into(), "default".into());
    }
    if cli_on_path("grok") {
        accounts.insert("Grok Build".into(), "default".into());
    }
    if accounts.is_empty() {
        accounts.insert("Codex".into(), "default".into());
        accounts.insert("Antigravity".into(), "default".into());
    }
    accounts
}

/// Replace a file in one step, so an interrupted write cannot leave it half-written. Follows a
/// symlink to the real file and keeps its permissions unless `private` asks for owner-only.
fn replace_file(path: &Path, content: &str, private: bool) -> Result<(), String> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut name = std::ffi::OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".quotabar-{}", std::process::id()));
    let temp = target.with_file_name(name);
    let write = || -> io::Result<()> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        if private {
            opts.mode(0o600);
        }
        let mut file = opts.open(&temp)?;
        if let (false, Ok(meta)) = (private, fs::metadata(&target)) {
            file.set_permissions(meta.permissions())?;
        }
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &target)
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("Failed to write {}: {e}", path.display())
    })
}

#[cfg(any(target_os = "macos", target_os = "windows", test))]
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

#[cfg(any(target_os = "windows", test))]
fn strip_windows_verbatim(path: &str) -> String {
    if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        path.to_string()
    }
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
fn escape_systemd_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\r' | '\n' => {}
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '%' => out.push_str("%%"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(any(target_os = "linux", test))]
fn render_systemd_unit(exe: &Path, data_dir: &Path, path_env: &str) -> String {
    format!(
        "[Unit]\nDescription=QuotaBar local AI quota collector\nAfter=network.target\n\n[Service]\nWorkingDirectory=\"{}\"\nExecStart=\"{}\"\nEnvironment=\"PATH={}\"\nRestart=on-failure\nRestartSec=5\nUMask=0077\n\n[Install]\nWantedBy=default.target\n",
        escape_systemd_value(&data_dir.to_string_lossy()),
        escape_systemd_value(&exe.to_string_lossy()),
        escape_systemd_value(path_env),
    )
}

#[cfg(any(target_os = "windows", test))]
fn render_windows_task_xml(exe: &Path, data_dir: &Path) -> String {
    let exe_clean = strip_windows_verbatim(&exe.to_string_lossy());
    let dir_clean = strip_windows_verbatim(&data_dir.to_string_lossy());
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
    </LogonTrigger>
  </Triggers>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure>
      <Interval>PT1M</Interval>
      <Count>999</Count>
    </RestartOnFailure>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{}</Command>
      <WorkingDirectory>{}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#,
        xml_escape(&exe_clean),
        xml_escape(&dir_clean),
    )
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "HOME environment variable is not set".to_string())
}

fn user_home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
}

fn prompt_line(question: &str, default: &str) -> String {
    print!("{question} [{default}]: ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_ok() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    default.to_string()
}

fn prompt_yes_no(question: &str, default_yes: bool) -> bool {
    let hint = if default_yes { "Y/n" } else { "y/N" };
    print!("{question} [{hint}]: ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_ok() {
        match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => return true,
            "n" | "no" => return false,
            _ => {}
        }
    }
    default_yes
}

fn claude_status_command(exe: &Path) -> String {
    if cli_on_path("quotabar") {
        "quotabar hook claude".into()
    } else {
        format!("\"{}\" hook claude", exe.display())
    }
}

fn is_quotabar_status_line(val: &Value) -> bool {
    val.get("command")
        .and_then(|c| c.as_str())
        .is_some_and(|cmd| {
            cmd.contains("quotabar")
                && (cmd.contains("hook claude") || cmd.contains("claude-status"))
        })
}

pub fn configure_claude_status_line(settings_path: &Path, command: &str) -> Result<String, String> {
    let mut root: Value = if settings_path.is_file() {
        let raw = fs::read_to_string(settings_path)
            .map_err(|e| format!("Failed to read {}: {e}", settings_path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("{} is not valid JSON: {e}", settings_path.display()))?
    } else {
        json!({})
    };
    let obj = root
        .as_object_mut()
        .ok_or_else(|| format!("{} must contain a JSON object", settings_path.display()))?;
    if let Some(existing) = obj.get("statusLine") {
        if is_quotabar_status_line(existing) {
            return Ok("already configured".into());
        }
        return Ok(format!(
            "skipped (existing statusLine preserved in {})",
            settings_path.display()
        ));
    }
    obj.insert(
        "statusLine".into(),
        json!({ "type": "command", "command": command }),
    );
    if let Some(parent) = settings_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }
    let pretty = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Failed to serialize {}: {e}", settings_path.display()))?;
    replace_file(settings_path, &(pretty + "\n"), false)?;
    Ok(format!("configured in {}", settings_path.display()))
}

pub fn remove_claude_status_line(settings_path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(settings_path) else {
        return false;
    };
    let Ok(mut root) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let Some(obj) = root.as_object_mut() else {
        return false;
    };
    if !obj.get("statusLine").is_some_and(is_quotabar_status_line) {
        return false;
    }
    obj.shift_remove("statusLine");
    if let Ok(pretty) = serde_json::to_string_pretty(&root) {
        if replace_file(settings_path, &(pretty + "\n"), false).is_ok() {
            return true;
        }
    }
    false
}

const CODEX_HOOK: &[&str] = &["hook codex", "codex-stop"];
const ANTIGRAVITY_HOOK: &[&str] = &["hook antigravity"];
const ANTIGRAVITY_EVENTS: [&str; 2] = ["PreInvocation", "Stop"];

fn is_quotabar_hook(item: &Value, markers: &[&str]) -> bool {
    item["command"]
        .as_str()
        .is_some_and(|cmd| cmd.contains("quotabar") && markers.iter().any(|m| cmd.contains(m)))
}

pub fn configure_stop_hook(
    hooks_path: &Path,
    command: &str,
    markers: &[&str],
) -> Result<String, String> {
    let mut root: Value = if hooks_path.is_file() {
        let raw = fs::read_to_string(hooks_path)
            .map_err(|e| format!("Failed to read {}: {e}", hooks_path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("{} is not valid JSON: {e}", hooks_path.display()))?
    } else {
        json!({})
    };
    let obj = root
        .as_object_mut()
        .ok_or_else(|| format!("{} must contain a JSON object", hooks_path.display()))?;
    let hooks = obj
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| format!("`hooks` in {} must be a JSON object", hooks_path.display()))?;
    let stop = hooks
        .entry("Stop")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| format!("`hooks.Stop` in {} must be an array", hooks_path.display()))?;
    let already = stop
        .iter()
        .filter_map(|entry| entry.get("hooks")?.as_array())
        .flatten()
        .any(|item| is_quotabar_hook(item, markers));
    if already {
        return Ok("already configured".into());
    }
    stop.push(json!({ "hooks": [{ "type": "command", "command": command }] }));
    if let Some(parent) = hooks_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }
    let pretty = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Failed to serialize {}: {e}", hooks_path.display()))?;
    replace_file(hooks_path, &(pretty + "\n"), false)?;
    Ok(format!("configured in {}", hooks_path.display()))
}

/// Remove only QuotaBar's own Stop hooks, dropping containers this leaves empty.
pub fn remove_stop_hook(hooks_path: &Path, markers: &[&str]) -> bool {
    let Some(mut root) = fs::read_to_string(hooks_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
    else {
        return false;
    };
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else {
        return false;
    };
    let Some(stop) = hooks.get_mut("Stop").and_then(Value::as_array_mut) else {
        return false;
    };
    let mut removed = false;
    stop.retain_mut(|entry| {
        let Some(items) = entry.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let before = items.len();
        items.retain(|item| !is_quotabar_hook(item, markers));
        let changed = items.len() != before;
        removed |= changed;
        !(changed && items.is_empty())
    });
    if !removed {
        return false;
    }
    if stop.is_empty() {
        hooks.shift_remove("Stop");
    }
    if hooks.is_empty() {
        if let Some(obj) = root.as_object_mut() {
            obj.shift_remove("hooks");
        }
    }
    // Setup names Grok's file after QuotaBar, so nothing else needs it once empty.
    if root.as_object().is_some_and(|o| o.is_empty())
        && hooks_path.file_name().is_some_and(|n| n == "quotabar.json")
    {
        return fs::remove_file(hooks_path).is_ok();
    }
    serde_json::to_string_pretty(&root)
        .is_ok_and(|pretty| replace_file(hooks_path, &(pretty + "\n"), false).is_ok())
}

fn parse_command_argv(cmd: &str) -> Option<Vec<String>> {
    if cmd.chars().any(|c| matches!(c, '\n' | '\r' | '\0')) {
        return None;
    }
    let mut argv = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut chars = cmd.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' => {
                if in_token {
                    argv.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            '\'' => {
                in_token = true;
                let mut closed = false;
                for sc in chars.by_ref() {
                    if sc == '\'' {
                        closed = true;
                        break;
                    }
                    current.push(sc);
                }
                if !closed {
                    return None;
                }
            }
            '"' => {
                in_token = true;
                let mut closed = false;
                while let Some(dc) = chars.next() {
                    match dc {
                        '"' => {
                            closed = true;
                            break;
                        }
                        '\\' => match chars.peek().copied() {
                            Some('"' | '\\') => current.push(chars.next()?),
                            Some(_) => current.push('\\'),
                            None => return None,
                        },
                        '$' | '`' => return None,
                        other => current.push(other),
                    }
                }
                if !closed {
                    return None;
                }
            }
            '\\' => {
                in_token = true;
                current.push(chars.next()?);
            }
            '|' | '&' | ';' | '<' | '>' | '(' | ')' | '`' | '$' | '#' | '*' | '?' | '~' | '!' => {
                return None;
            }
            other => {
                in_token = true;
                current.push(other);
            }
        }
    }
    if in_token {
        argv.push(current);
    }
    (!argv.is_empty()).then_some(argv)
}

fn is_owned_grok_command(cmd: &str, expected_subcmd: &str) -> bool {
    let Some(argv) = parse_command_argv(cmd) else {
        return false;
    };
    if !(argv.len() == 3 || argv.len() == 4) {
        return false;
    }
    let base = argv[0].rsplit(['/', '\\']).next().unwrap_or("");
    let is_quotabar_bin = base == "quotabar" || base.eq_ignore_ascii_case("quotabar.exe");
    if !is_quotabar_bin || argv[1] != "hook" || argv[2] != expected_subcmd {
        return false;
    }
    argv.get(3)
        .is_none_or(|dir| !dir.is_empty() && !dir.starts_with('-'))
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn reject_dangling_symlink(path: &Path) -> Result<(), String> {
    if is_symlink(path) && fs::metadata(path).is_err() {
        return Err(format!("{} is a dangling symlink", path.display()));
    }
    Ok(())
}

fn is_owned_grok_stop_item(item: &Value) -> bool {
    item["type"].as_str() == Some("command")
        && item["command"]
            .as_str()
            .is_some_and(|cmd| is_owned_grok_command(cmd, "grok"))
}

pub fn configure_grok_stop_hook(hooks_path: &Path, command: &str) -> Result<String, String> {
    reject_dangling_symlink(hooks_path)?;
    let mut root: Value = if hooks_path.is_file() {
        let raw = fs::read_to_string(hooks_path)
            .map_err(|e| format!("Failed to read {}: {e}", hooks_path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("{} is not valid JSON: {e}", hooks_path.display()))?
    } else {
        json!({})
    };
    let obj = root
        .as_object_mut()
        .ok_or_else(|| format!("{} must contain a JSON object", hooks_path.display()))?;
    let hooks = obj
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| format!("`hooks` in {} must be a JSON object", hooks_path.display()))?;
    let stop = hooks
        .entry("Stop")
        .or_insert_with(|| json!([]))
        .as_array_mut()
        .ok_or_else(|| format!("`hooks.Stop` in {} must be an array", hooks_path.display()))?;
    let mut updated = false;
    let mut found = false;
    for item in stop
        .iter_mut()
        .filter_map(|entry| entry.get_mut("hooks")?.as_array_mut())
        .flatten()
    {
        if is_owned_grok_stop_item(item) {
            found = true;
            if item["command"].as_str() != Some(command) {
                item["command"] = Value::String(command.to_string());
                updated = true;
            }
        }
    }
    if found && !updated {
        return Ok("already configured".into());
    }
    if !found {
        stop.push(json!({ "hooks": [{ "type": "command", "command": command }] }));
    }
    if let Some(parent) = hooks_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }
    let pretty = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Failed to serialize {}: {e}", hooks_path.display()))?;
    replace_file(hooks_path, &(pretty + "\n"), false)?;
    Ok(format!(
        "{} in {}",
        if updated { "updated" } else { "configured" },
        hooks_path.display()
    ))
}

/// Remove only QuotaBar's positively owned Grok Stop hooks, preserving user metadata and symlinks.
pub fn remove_grok_stop_hook(hooks_path: &Path) -> bool {
    if reject_dangling_symlink(hooks_path).is_err() {
        return false;
    }
    let Some(mut root) = fs::read_to_string(hooks_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
    else {
        return false;
    };
    let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else {
        return false;
    };
    let Some(stop) = hooks.get_mut("Stop").and_then(Value::as_array_mut) else {
        return false;
    };
    let mut removed = false;
    stop.retain_mut(|entry| {
        let extra_meta = entry.as_object().is_some_and(|o| o.len() > 1);
        let Some(items) = entry.get_mut("hooks").and_then(Value::as_array_mut) else {
            return true;
        };
        let before = items.len();
        items.retain(|item| !is_owned_grok_stop_item(item));
        let changed = items.len() != before;
        removed |= changed;
        !(changed && items.is_empty() && !extra_meta)
    });
    if !removed {
        return false;
    }
    if stop.is_empty() {
        hooks.shift_remove("Stop");
    }
    if hooks.is_empty() {
        if let Some(obj) = root.as_object_mut() {
            obj.shift_remove("hooks");
        }
    }
    if root.as_object().is_some_and(|o| o.is_empty())
        && hooks_path.file_name().is_some_and(|n| n == "quotabar.json")
        && !is_symlink(hooks_path)
    {
        return fs::remove_file(hooks_path).is_ok();
    }
    serde_json::to_string_pretty(&root)
        .is_ok_and(|pretty| replace_file(hooks_path, &(pretty + "\n"), false).is_ok())
}

enum GrokStatusOwnership {
    Owned(String),
    Foreign,
}

fn classify_grok_status_table(tbl: &toml_edit::Table) -> GrokStatusOwnership {
    let ty = tbl.get("type").and_then(|v| v.as_str());
    let cmd = tbl.get("command").and_then(|v| v.as_str());
    if ty == Some("command") && cmd.is_some_and(|c| is_owned_grok_command(c, "grok-status")) {
        GrokStatusOwnership::Owned(cmd.unwrap().to_string())
    } else {
        GrokStatusOwnership::Foreign
    }
}

fn classify_grok_status_inline(tbl: &toml_edit::InlineTable) -> GrokStatusOwnership {
    let ty = tbl.get("type").and_then(|v| v.as_str());
    let cmd = tbl.get("command").and_then(|v| v.as_str());
    if ty == Some("command") && cmd.is_some_and(|c| is_owned_grok_command(c, "grok-status")) {
        GrokStatusOwnership::Owned(cmd.unwrap().to_string())
    } else {
        GrokStatusOwnership::Foreign
    }
}

fn classify_grok_status_item(item: &toml_edit::Item) -> GrokStatusOwnership {
    match item {
        toml_edit::Item::Table(t) => classify_grok_status_table(t),
        toml_edit::Item::Value(toml_edit::Value::InlineTable(t)) => classify_grok_status_inline(t),
        _ => GrokStatusOwnership::Foreign,
    }
}

fn update_toml_string_preserving_decor(slot: &mut toml_edit::Value, new_val: &str) {
    let decor = slot.decor().clone();
    let mut v = toml_edit::Value::from(new_val);
    *v.decor_mut() = decor;
    *slot = v;
}

fn collect_comments(raw: Option<&toml_edit::RawString>, out: &mut Vec<String>) {
    let Some(s) = raw.and_then(|r| r.as_str()) else {
        return;
    };
    for line in s.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            out.push(trimmed.to_string());
        }
    }
}

fn collect_table_key_comments(tbl: &toml_edit::Table, key: &str, out: &mut Vec<String>) {
    if let Some((k, item)) = tbl.get_key_value(key) {
        collect_comments(k.leaf_decor().prefix(), out);
        if let Some(v) = item.as_value() {
            collect_comments(v.decor().suffix(), out);
        }
    }
}

fn collect_inline_key_comments(tbl: &toml_edit::InlineTable, key: &str, out: &mut Vec<String>) {
    if let Some((k, val)) = tbl.get_key_value(key) {
        collect_comments(k.leaf_decor().prefix(), out);
        if let Some(v) = val.as_value() {
            collect_comments(v.decor().suffix(), out);
        }
    }
}

fn prepend_comments_to_decor(decor: &mut toml_edit::Decor, comments: &[String]) {
    if comments.is_empty() {
        return;
    }
    let existing = decor.prefix().and_then(|r| r.as_str()).unwrap_or("");
    let prefix = format!("{}\n{existing}", comments.join("\n"));
    decor.set_prefix(prefix);
}

fn preserve_line_endings(raw: &str, mut rendered: String) -> String {
    let pure_crlf = raw.contains("\r\n") && !raw.replace("\r\n", "").contains('\n');
    if !rendered.is_empty() && !rendered.ends_with('\n') {
        rendered.push('\n');
    }
    if pure_crlf {
        rendered.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        rendered
    }
}

pub fn configure_grok_status_line(config_path: &Path, command: &str) -> Result<String, String> {
    reject_dangling_symlink(config_path)?;
    let raw = if config_path.is_file() {
        fs::read_to_string(config_path)
            .map_err(|e| format!("Failed to read {}: {e}", config_path.display()))?
    } else {
        String::new()
    };
    let mut doc = raw
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| format!("{} is not valid TOML: {e}", config_path.display()))?;
    let mut action = "configured";
    match doc.get_mut("ui") {
        None => {
            let mut ui = toml_edit::Table::new();
            ui.set_implicit(true);
            let mut sl = toml_edit::Table::new();
            sl.insert("type", toml_edit::value("command"));
            sl.insert("command", toml_edit::value(command));
            ui.insert("status_line", toml_edit::Item::Table(sl));
            doc.insert("ui", toml_edit::Item::Table(ui));
        }
        Some(toml_edit::Item::Table(ui)) => match ui.get_mut("status_line") {
            None => {
                let mut sl = toml_edit::Table::new();
                sl.insert("type", toml_edit::value("command"));
                sl.insert("command", toml_edit::value(command));
                ui.insert("status_line", toml_edit::Item::Table(sl));
            }
            Some(sl_item) => match classify_grok_status_item(sl_item) {
                GrokStatusOwnership::Foreign => {
                    return Ok(format!(
                        "skipped (existing ui.status_line preserved in {})",
                        config_path.display()
                    ));
                }
                GrokStatusOwnership::Owned(existing) => {
                    if existing == command {
                        return Ok("already configured".into());
                    }
                    match sl_item {
                        toml_edit::Item::Table(t) => {
                            if let Some(toml_edit::Item::Value(v)) = t.get_mut("command") {
                                update_toml_string_preserving_decor(v, command);
                            } else {
                                t.insert("command", toml_edit::value(command));
                            }
                        }
                        toml_edit::Item::Value(toml_edit::Value::InlineTable(t)) => {
                            if let Some(v) = t.get_mut("command") {
                                update_toml_string_preserving_decor(v, command);
                            } else {
                                t.insert("command", toml_edit::Value::from(command));
                            }
                        }
                        _ => unreachable!(),
                    }
                    action = "updated";
                }
            },
        },
        Some(toml_edit::Item::Value(toml_edit::Value::InlineTable(ui))) => {
            match ui.get_mut("status_line") {
                None => {
                    return Ok(format!(
                        "skipped (inline ui table preserved in {})",
                        config_path.display()
                    ));
                }
                Some(toml_edit::Value::InlineTable(sl)) => match classify_grok_status_inline(sl) {
                    GrokStatusOwnership::Foreign => {
                        return Ok(format!(
                            "skipped (existing ui.status_line preserved in {})",
                            config_path.display()
                        ));
                    }
                    GrokStatusOwnership::Owned(existing) => {
                        if existing == command {
                            return Ok("already configured".into());
                        }
                        if let Some(v) = sl.get_mut("command") {
                            update_toml_string_preserving_decor(v, command);
                        } else {
                            sl.insert("command", toml_edit::Value::from(command));
                        }
                        action = "updated";
                    }
                },
                Some(_) => {
                    return Ok(format!(
                        "skipped (existing ui.status_line preserved in {})",
                        config_path.display()
                    ));
                }
            }
        }
        Some(_) => {
            return Err(format!(
                "`ui` in {} is not a TOML table",
                config_path.display()
            ));
        }
    }
    let rendered = preserve_line_endings(&raw, doc.to_string());
    rendered
        .parse::<toml_edit::DocumentMut>()
        .map_err(|e| format!("Failed to validate updated {}: {e}", config_path.display()))?;
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }
    replace_file(config_path, &rendered, false)?;
    Ok(format!("{action} in {}", config_path.display()))
}

pub fn remove_grok_status_line(config_path: &Path) -> bool {
    if reject_dangling_symlink(config_path).is_err() {
        return false;
    }
    let Ok(raw) = fs::read_to_string(config_path) else {
        return false;
    };
    let Ok(mut doc) = raw.parse::<toml_edit::DocumentMut>() else {
        return false;
    };
    let mut removed = false;
    let mut drop_ui = false;
    let mut saved_comments: Vec<String> = Vec::new();
    match doc.get_mut("ui") {
        Some(toml_edit::Item::Table(ui)) => {
            let mut drop_sl = false;
            let mut sl_key_comments = Vec::new();
            collect_table_key_comments(ui, "status_line", &mut sl_key_comments);
            if let Some(sl_item) = ui.get_mut("status_line") {
                if matches!(
                    classify_grok_status_item(sl_item),
                    GrokStatusOwnership::Owned(_)
                ) {
                    removed = true;
                    match sl_item {
                        toml_edit::Item::Table(t) => {
                            let mut key_comments = Vec::new();
                            collect_table_key_comments(t, "type", &mut key_comments);
                            collect_table_key_comments(t, "command", &mut key_comments);
                            t.remove("type");
                            t.remove("command");
                            if t.is_empty() {
                                collect_comments(t.decor().prefix(), &mut saved_comments);
                                collect_comments(t.decor().suffix(), &mut saved_comments);
                                saved_comments.extend(key_comments);
                                drop_sl = true;
                            } else if let Some((mut first_k, _)) =
                                t.iter_mut().find(|(_, i)| i.is_value())
                            {
                                prepend_comments_to_decor(first_k.leaf_decor_mut(), &key_comments);
                            } else {
                                saved_comments.extend(key_comments);
                            }
                        }
                        toml_edit::Item::Value(toml_edit::Value::InlineTable(t)) => {
                            let mut key_comments = Vec::new();
                            collect_inline_key_comments(t, "type", &mut key_comments);
                            collect_inline_key_comments(t, "command", &mut key_comments);
                            t.remove("type");
                            t.remove("command");
                            if t.is_empty() {
                                saved_comments.extend(sl_key_comments);
                                saved_comments.extend(key_comments);
                                drop_sl = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            if drop_sl {
                ui.remove("status_line");
            }
            if removed && ui.is_implicit() && ui.is_empty() {
                drop_ui = true;
            }
        }
        Some(toml_edit::Item::Value(toml_edit::Value::InlineTable(ui))) => {
            let mut drop_sl = false;
            if let Some(toml_edit::Value::InlineTable(sl)) = ui.get_mut("status_line") {
                if matches!(
                    classify_grok_status_inline(sl),
                    GrokStatusOwnership::Owned(_)
                ) {
                    removed = true;
                    collect_inline_key_comments(sl, "type", &mut saved_comments);
                    collect_inline_key_comments(sl, "command", &mut saved_comments);
                    sl.remove("type");
                    sl.remove("command");
                    if sl.is_empty() {
                        drop_sl = true;
                    }
                }
            }
            if drop_sl {
                collect_inline_key_comments(ui, "status_line", &mut saved_comments);
                ui.remove("status_line");
            }
        }
        _ => return false,
    }
    if !removed {
        return false;
    }
    if drop_ui {
        doc.remove("ui");
    }
    if !saved_comments.is_empty() {
        let current = doc.to_string();
        let trailing = doc.trailing().as_str().unwrap_or("");
        let sep = if !current.is_empty() && !current.ends_with('\n') {
            "\n"
        } else {
            ""
        };
        let new_trailing = format!("{trailing}{sep}{}\n", saved_comments.join("\n"));
        doc.set_trailing(new_trailing);
    }
    let mut rendered = doc.to_string();
    if rendered.trim().is_empty() {
        rendered.clear();
    } else {
        rendered = preserve_line_endings(&raw, rendered);
    }
    rendered.parse::<toml_edit::DocumentMut>().is_ok()
        && replace_file(config_path, &rendered, false).is_ok()
}

fn antigravity_hooks_path(home: &Path) -> PathBuf {
    home.join(".gemini").join("config").join("hooks.json")
}

/// Antigravity's hooks.json maps a hook name to its events, each a flat list of handlers.
pub fn configure_antigravity_hook(hooks_path: &Path, command: &str) -> Result<String, String> {
    let mut root: Value = if hooks_path.is_file() {
        let raw = fs::read_to_string(hooks_path)
            .map_err(|e| format!("Failed to read {}: {e}", hooks_path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("{} is not valid JSON: {e}", hooks_path.display()))?
    } else {
        json!({})
    };
    let obj = root
        .as_object_mut()
        .ok_or_else(|| format!("{} must contain a JSON object", hooks_path.display()))?;
    let missing: Vec<&str> = ANTIGRAVITY_EVENTS
        .into_iter()
        .filter(|event| {
            !obj.values()
                .filter_map(|hook| hook.get(event)?.as_array())
                .flatten()
                .any(|item| is_quotabar_hook(item, ANTIGRAVITY_HOOK))
        })
        .collect();
    if missing.is_empty() {
        return Ok("already configured".into());
    }
    let ours = obj
        .entry("quotabar")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or_else(|| {
            format!(
                "`quotabar` in {} must be a JSON object",
                hooks_path.display()
            )
        })?;
    for event in missing {
        ours.entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| {
                format!(
                    "`quotabar.{event}` in {} must be an array",
                    hooks_path.display()
                )
            })?
            .push(json!({ "type": "command", "command": command, "timeout": 5 }));
    }
    if let Some(parent) = hooks_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }
    let pretty = serde_json::to_string_pretty(&root)
        .map_err(|e| format!("Failed to serialize {}: {e}", hooks_path.display()))?;
    replace_file(hooks_path, &(pretty + "\n"), false)?;
    Ok(format!("configured in {}", hooks_path.display()))
}

/// Remove only QuotaBar's own Antigravity handlers, dropping containers this leaves empty.
pub fn remove_antigravity_hook(hooks_path: &Path) -> bool {
    let Some(mut root) = fs::read_to_string(hooks_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
    else {
        return false;
    };
    let Some(obj) = root.as_object_mut() else {
        return false;
    };
    let mut removed = false;
    obj.retain(|_, hook| {
        let Some(events) = hook.as_object_mut() else {
            return true;
        };
        let mut changed = false;
        for event in ANTIGRAVITY_EVENTS {
            let Some(items) = events.get_mut(event).and_then(Value::as_array_mut) else {
                continue;
            };
            let before = items.len();
            items.retain(|item| !is_quotabar_hook(item, ANTIGRAVITY_HOOK));
            if items.len() != before {
                changed = true;
                if items.is_empty() {
                    events.shift_remove(event);
                }
            }
        }
        removed |= changed;
        !(changed && events.keys().all(|k| k == "enabled"))
    });
    removed
        && serde_json::to_string_pretty(&root)
            .is_ok_and(|pretty| replace_file(hooks_path, &(pretty + "\n"), false).is_ok())
}

#[cfg(target_os = "macos")]
fn current_uid(path: &Path) -> u32 {
    fs::metadata(path)
        .or_else(|_| fs::metadata(home_dir().unwrap_or_else(|_| PathBuf::from("."))))
        .map(|m| std::os::unix::fs::MetadataExt::uid(&m))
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

        let run_sc = |args: &[&str]| -> Result<(), String> {
            match Command::new("systemctl").args(args).output() {
                Ok(out) if out.status.success() => Ok(()),
                Ok(out) => Err(format!(
                    "`systemctl {}` failed: {}",
                    args.join(" "),
                    String::from_utf8_lossy(&out.stderr).trim()
                )),
                Err(err) => Err(format!("could not run `systemctl`: {err}")),
            }
        };

        if let Err(msg) = run_sc(&["--user", "daemon-reload"])
            .and_then(|()| run_sc(&["--user", "enable", "quotabar.service"]))
            .and_then(|()| run_sc(&["--user", "restart", "quotabar.service"]))
        {
            eprintln!(
                "Warning: systemd unit written to {}, but {msg}",
                unit_path.display()
            );
        } else {
            println!(
                "Installed and started systemd user service: {}",
                unit_path.display()
            );
        }
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        let _ = path_env;
        let xml_path = data_dir.join("quotabar-task.xml");
        let xml = render_windows_task_xml(exe, data_dir);
        // Write UTF-16LE with BOM as required by schtasks /XML.
        let mut utf16 = Vec::with_capacity(2 + xml.len() * 2);
        utf16.extend_from_slice(&[0xFF, 0xFE]);
        for unit in xml.encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        fs::write(&xml_path, utf16)
            .map_err(|e| format!("Failed to write {}: {e}", xml_path.display()))?;
        let res = Command::new("schtasks")
            .arg("/Create")
            .arg("/F")
            .arg("/TN")
            .arg("QuotaBar")
            .arg("/XML")
            .arg(&xml_path)
            .output();
        let _ = fs::remove_file(&xml_path);
        match res {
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

fn parse_port(val: &Value) -> Option<u16> {
    val["port"]
        .as_u64()
        .and_then(|p| u16::try_from(p).ok())
        .filter(|&p| p > 0)
}

pub struct SetupResult {
    pub pair_now: bool,
}

pub fn run_setup(args: &[String]) -> Result<SetupResult, String> {
    let mut no_service = false;
    let mut assume_yes = false;
    for arg in args {
        match arg.as_str() {
            "--no-service" => no_service = true,
            "-y" | "--yes" => assume_yes = true,
            "-h" | "--help" => {
                println!(
                    "Usage: quotabar setup [--yes] [--no-service]\n\nInteractive setup wizard: creates config, configures provider hooks (Claude Code statusLine, optional Codex, Grok Build and Antigravity run hooks), installs the background service, and optionally pairs over Tailscale.\n  -y, --yes       Accept defaults without prompting\n  --no-service    Skip installing the background service"
                );
                return Ok(SetupResult { pair_now: false });
            }
            other => {
                return Err(format!(
                    "Unknown argument for `quotabar setup`: {other} (expected `--yes`, `--no-service`, or `--help`)"
                ));
            }
        }
    }

    let interactive = !assume_yes && io::stdin().is_terminal();
    let data_dir = default_data_dir()?;
    fs::create_dir_all(&data_dir)
        .map_err(|e| format!("Failed to create {}: {e}", data_dir.display()))?;
    #[cfg(unix)]
    fs::set_permissions(&data_dir, fs::Permissions::from_mode(0o700))
        .map_err(|e| format!("Failed to set permissions on {}: {e}", data_dir.display()))?;

    let exe = std::env::current_exe()
        .map_err(|e| format!("Failed to determine quotabar executable path: {e}"))?;
    #[cfg(not(windows))]
    let exe = fs::canonicalize(&exe).unwrap_or(exe);

    let providers = [
        ("Codex", "codex"),
        ("Antigravity", "agy"),
        ("Claude", "claude"),
        ("Grok Build", "grok"),
    ];

    let config_path = data_dir.join("config.json");
    let port: u16;
    let mut accounts: BTreeMap<String, String>;
    let first_token: Option<String>;

    if config_path.is_file() {
        let raw = fs::read_to_string(&config_path)
            .map_err(|e| format!("Failed to read {}: {e}", config_path.display()))?;
        let mut val: Value = serde_json::from_str(&raw)
            .map_err(|e| format!("Existing {} is invalid JSON: {e}", config_path.display()))?;
        port = parse_port(&val)
            .ok_or_else(|| format!("Existing {} has an invalid port", config_path.display()))?;
        first_token = val["clients"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
        accounts = val["accounts"]
            .as_object()
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        println!("Using existing config: {}", config_path.display());

        if interactive && prompt_yes_no("Update monitored providers?", false) {
            let mut next = BTreeMap::new();
            for (name, bin) in providers {
                let detected = cli_on_path(bin);
                let currently = accounts.contains_key(name);
                let tag = if detected {
                    "detected"
                } else {
                    "not found on PATH"
                };
                if prompt_yes_no(&format!("  Monitor {name} ({tag})?"), currently || detected) {
                    let alias = accounts
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| "default".into());
                    next.insert(name.into(), alias);
                }
            }
            if !next.is_empty() {
                accounts = next;
                val["accounts"] = json!(accounts);
                let pretty = serde_json::to_string_pretty(&val)
                    .map_err(|e| format!("Failed to serialize config: {e}"))?;
                replace_file(&config_path, &(pretty + "\n"), true)?;
                println!("Updated providers in {}", config_path.display());
            }
        }
    } else {
        let default_host = detect_host();
        let host = if interactive {
            println!("QuotaBar setup");
            prompt_line("Host label", &default_host)
        } else {
            default_host
        };
        port = if interactive {
            loop {
                let raw = prompt_line("Local port", "8787");
                if let Ok(p) = raw.parse::<u16>() {
                    if p > 0 {
                        break p;
                    }
                }
                eprintln!("Please enter a valid port number (1-65535).");
            }
        } else {
            8787
        };

        accounts = if interactive {
            let mut chosen = BTreeMap::new();
            println!("Select providers to monitor:");
            for (name, bin) in providers {
                let detected = cli_on_path(bin);
                let tag = if detected {
                    "detected"
                } else {
                    "not found on PATH"
                };
                if prompt_yes_no(&format!("  Monitor {name} ({tag})?"), detected) {
                    chosen.insert(name.into(), "default".into());
                }
            }
            if chosen.is_empty() {
                detect_accounts()
            } else {
                chosen
            }
        } else {
            detect_accounts()
        };

        let clients = vec![random_token()?, random_token()?];
        first_token = clients.first().cloned();
        let cfg = json!({
            "host": host,
            "port": port,
            "clients": clients,
            "accounts": accounts,
            "origins": []
        });
        let pretty = serde_json::to_string_pretty(&cfg)
            .map_err(|e| format!("Failed to serialize config: {e}"))?;
        replace_file(&config_path, &(pretty + "\n"), true)?;
        println!("Created config: {}", config_path.display());
    }

    if let Some(home) = user_home_dir() {
        if accounts.contains_key("Claude") {
            let settings_path = home.join(".claude").join("settings.json");
            let should_hook = if interactive {
                prompt_yes_no(
                    &format!(
                        "Configure Claude Code statusLine hook in {}?",
                        settings_path.display()
                    ),
                    true,
                )
            } else {
                cli_on_path("claude") || settings_path.is_file()
            };
            if should_hook {
                let cmd = claude_status_command(&exe);
                match configure_claude_status_line(&settings_path, &cmd) {
                    Ok(msg) => println!("Claude Code statusLine hook: {msg}"),
                    Err(err) => eprintln!("Warning: could not configure Claude Code hook: {err}"),
                }
            }
        }

        if interactive && accounts.contains_key("Codex") {
            let hooks_path = home.join(".codex").join("hooks.json");
            if prompt_yes_no(
                &format!(
                    "Configure Codex Stop hook to record runs in {}?",
                    hooks_path.display()
                ),
                false,
            ) {
                let cmd = format!(
                    "\"{}\" hook codex \"{}\"",
                    exe.display(),
                    data_dir.display()
                );
                match configure_stop_hook(&hooks_path, &cmd, CODEX_HOOK) {
                    Ok(msg) => println!("Codex Stop hook: {msg}"),
                    Err(err) => eprintln!("Warning: could not configure Codex Stop hook: {err}"),
                }
            }
        }

        if interactive && accounts.contains_key("Grok Build") {
            let hooks_path = home.join(".grok").join("hooks").join("quotabar.json");
            let config_path = home.join(".grok").join("config.toml");
            println!("Note: Grok Build's [ui.status_line] replaces its built-in status row (any existing custom status_line is preserved).");
            if prompt_yes_no(
                &format!(
                    "Configure Grok Build Stop hook in {} and [ui.status_line] in {}?",
                    hooks_path.display(),
                    config_path.display()
                ),
                false,
            ) {
                let cmd = format!("\"{}\" hook grok \"{}\"", exe.display(), data_dir.display());
                match configure_grok_stop_hook(&hooks_path, &cmd) {
                    Ok(msg) => println!("Grok Build hook: {msg}"),
                    Err(err) => eprintln!("Warning: could not configure Grok Build hook: {err}"),
                }
                let status_cmd = format!(
                    "\"{}\" hook grok-status \"{}\"",
                    exe.display(),
                    data_dir.display()
                );
                match configure_grok_status_line(&config_path, &status_cmd) {
                    Ok(msg) => println!("Grok Build status_line hook: {msg}"),
                    Err(err) => {
                        eprintln!("Warning: could not configure Grok Build status_line hook: {err}")
                    }
                }
            }
        }

        if interactive && accounts.contains_key("Antigravity") {
            let hooks_path = antigravity_hooks_path(&home);
            if prompt_yes_no(
                &format!(
                    "Configure Antigravity hook to record runs in {}?",
                    hooks_path.display()
                ),
                false,
            ) {
                let cmd = format!(
                    "\"{}\" hook antigravity \"{}\"",
                    exe.display(),
                    data_dir.display()
                );
                match configure_antigravity_hook(&hooks_path, &cmd) {
                    Ok(msg) => println!("Antigravity hook: {msg}"),
                    Err(err) => eprintln!("Warning: could not configure Antigravity hook: {err}"),
                }
            }
        }
    }

    if !no_service {
        let install = if interactive {
            prompt_yes_no("Install and start background service?", true)
        } else {
            true
        };
        if install {
            install_service(&exe, &data_dir)?;
        }
    }

    let pair_now = interactive
        && tailscale().is_some()
        && prompt_yes_no(
            "Expose privately via Tailscale Serve and show pairing QR code now?",
            false,
        );

    println!("Dashboard: http://127.0.0.1:{port}/");
    if let Some(tok) = first_token {
        println!("Local token (client #0): {tok}");
        println!("  Open the dashboard and paste this token (or run `quotabar token`).");
    }
    println!("Check status anytime: `quotabar status` (or `quotabar status --live`).");
    if !pair_now {
        println!(
            "Next: run `quotabar pair` to expose via Tailscale Serve and show the pairing QR code."
        );
    }
    Ok(SetupResult { pair_now })
}

pub fn run_uninstall(args: &[String]) -> Result<(), String> {
    let mut purge = false;
    for arg in args {
        match arg.as_str() {
            "--purge" => purge = true,
            "-h" | "--help" => {
                println!("Usage: quotabar uninstall [--purge]\n\nStop and remove the user background service, provider hooks, and QuotaBar Tailscale Serve route.\nPass --purge to also delete the data directory.");
                return Ok(());
            }
            other => {
                return Err(format!(
                    "Unknown argument for `quotabar uninstall`: {other} (expected `--purge` or `--help`)"
                ));
            }
        }
    }

    let data_dir = default_data_dir()?;

    let port = fs::read_to_string(data_dir.join("config.json"))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| parse_port(&v))
        .unwrap_or(8787);

    uninstall_service(&data_dir);
    remove_tailscale_serve_if_owned(port);
    if let Some(home) = user_home_dir() {
        let settings_path = home.join(".claude").join("settings.json");
        if remove_claude_status_line(&settings_path) {
            println!(
                "Removed Claude Code statusLine hook from {}",
                settings_path.display()
            );
        }
        let codex_hooks = home.join(".codex").join("hooks.json");
        if remove_stop_hook(&codex_hooks, CODEX_HOOK) {
            println!("Removed Codex Stop hook from {}", codex_hooks.display());
        }
        let grok_hooks = home.join(".grok").join("hooks").join("quotabar.json");
        if remove_grok_stop_hook(&grok_hooks) {
            println!("Removed Grok Build Stop hook from {}", grok_hooks.display());
        }
        let grok_config = home.join(".grok").join("config.toml");
        if remove_grok_status_line(&grok_config) {
            println!(
                "Removed Grok Build status_line hook from {}",
                grok_config.display()
            );
        }
        let path = antigravity_hooks_path(&home);
        if remove_antigravity_hook(&path) {
            println!("Removed Antigravity hook from {}", path.display());
        }
    }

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
    match v["BackendState"].as_str() {
        Some("Running") => {}
        Some(state) => {
            return Err(format!(
                "Tailscale is not connected (state: {state}). Run `tailscale up` first."
            ));
        }
        None => {
            return Err(
                "Could not determine Tailscale connection state. Run `tailscale status` to check."
                    .into(),
            );
        }
    }
    if v.get("CertDomains")
        .and_then(|c| c.as_array())
        .is_some_and(|domains| domains.is_empty())
    {
        return Err(
            "HTTPS certificates are not enabled on your tailnet. Enable HTTPS in the Tailscale admin console first."
                .into(),
        );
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

/// What Tailscale Serve already does on this computer, by HTTPS port.
#[derive(Debug, Default, PartialEq, Eq)]
struct ServeState {
    /// Where "/" leads.
    roots: BTreeMap<u16, String>,
    /// Ports that anything uses, including other paths.
    used: BTreeSet<u16>,
    /// Ports open to the public internet.
    public: BTreeSet<u16>,
    /// Ports that Serve can't add a page to, because they forward raw TCP.
    raw: BTreeSet<u16>,
}
impl ServeState {
    fn parse(raw: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(raw)
            .map_err(|e| format!("Invalid JSON from `tailscale serve status --json`: {e}"))?;
        let mut state = Self::default();
        state.add(&v);
        // Commands still open in a terminal are listed apart.
        for session in v["Foreground"].as_object().into_iter().flatten() {
            state.add(session.1);
        }
        Ok(state)
    }
    fn add(&mut self, v: &Value) {
        let entries = |name: &str| v[name].as_object().into_iter().flatten();
        let port = |key: &str| key.rsplit(':').next().and_then(|p| p.parse::<u16>().ok());
        for (key, tcp) in entries("TCP") {
            if let Some(port) = port(key) {
                self.used.insert(port);
                if tcp["HTTPS"] != true {
                    self.raw.insert(port);
                }
            }
        }
        for (key, site) in entries("Web") {
            let Some(port) = port(key) else { continue };
            self.used.insert(port);
            if let Some(root) = site["Handlers"].get("/") {
                let target = match root["Proxy"].as_str() {
                    Some(proxy) => proxy.trim_end_matches('/').into(),
                    None => root.to_string(),
                };
                self.roots.insert(port, target);
            }
        }
        for (key, on) in entries("AllowFunnel") {
            if let (Some(port), Some(true)) = (port(key), on.as_bool()) {
                self.used.insert(port);
                self.public.insert(port);
            }
        }
    }
    fn port_of(&self, target: &str) -> Option<u16> {
        let mut ports = self.roots.iter().filter(|(_, t)| *t == target);
        ports.next().map(|(port, _)| *port)
    }
    /// The plain address when it is free, or else the first unused port from `first`.
    fn free_port(&self, first: u16) -> Option<u16> {
        let taken =
            self.roots.contains_key(&443) || self.public.contains(&443) || self.raw.contains(&443);
        if !taken {
            return Some(443);
        }
        (first..=first.saturating_add(20)).find(|port| !self.used.contains(port))
    }
}

fn remove_tailscale_serve_if_owned(port: u16) {
    let program = tailscale().unwrap_or_else(|| "tailscale".into());
    let Ok(out) = Command::new(&program)
        .args(["serve", "status", "--json"])
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let target = format!("http://127.0.0.1:{port}");
    let Ok(state) = ServeState::parse(&String::from_utf8_lossy(&out.stdout)) else {
        return;
    };
    let Some(https) = state.port_of(&target) else {
        return;
    };
    let removed = Command::new(&program)
        .args(["serve", &format!("--https={https}"), "--set-path=/", "off"])
        .output();
    if removed.is_ok_and(|off| off.status.success()) {
        println!("Removed Tailscale Serve route for {target}");
    }
}

fn run_with_timeout(program: &str, args: &[&str], timeout: Duration) -> Result<(), String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to run `{program} {}`: {e}", args.join(" ")))?;
    match child.wait_timeout(timeout) {
        Ok(Some(status)) => {
            if status.success() {
                Ok(())
            } else {
                let out = child.wait_with_output().ok();
                let detail = out
                    .as_ref()
                    .map(|o| {
                        let err = String::from_utf8_lossy(&o.stderr);
                        if !err.trim().is_empty() {
                            err.trim().to_string()
                        } else {
                            String::from_utf8_lossy(&o.stdout).trim().to_string()
                        }
                    })
                    .unwrap_or_default();
                Err(format!("`{program} {}` failed: {detail}", args.join(" ")))
            }
        }
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(format!(
                "`{program} {}` timed out (Tailscale Serve may need to be enabled in your admin console). Run `{program} {}` directly to finish activation.",
                args.join(" "),
                args.join(" ")
            ))
        }
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(format!("Failed while waiting for `{program}`: {e}"))
        }
    }
}

/// Shares QuotaBar on the tailnet and returns its address. Leaves other routes alone.
pub fn ensure_tailscale_serve(port: u16) -> Result<String, String> {
    let program = tailscale().unwrap_or_else(|| "tailscale".into());
    let ask = |args: &[&str]| -> Result<String, String> {
        let out = Command::new(&program).args(args).output().map_err(|_| {
            "Could not run `tailscale`. Install Tailscale or pass an explicit URL: quotabar pair https://<device>.<tailnet>.ts.net"
                .to_string()
        })?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            Err(format!(
                "`tailscale {}` failed: {}",
                args.join(" "),
                err.trim()
            ))
        }
    };
    let url = parse_tailscale_status(&ask(&["status", "--json"])?)?;
    let state = ServeState::parse(&ask(&["serve", "status", "--json"])?)?;
    let target = format!("http://127.0.0.1:{port}");
    let https = match state.port_of(&target) {
        Some(https) if state.public.contains(&https) => {
            return Err(format!(
                "Tailscale Funnel exposes QuotaBar to the public internet. Turn it off first: tailscale funnel --https={https} off"
            ));
        }
        Some(https) => https,
        None => {
            let https = state
                .free_port(port)
                .ok_or("Tailscale Serve has no free port near QuotaBar's. Remove a route first.")?;
            let flag = format!("--https={https}");
            let mut args = vec!["serve", "--bg", &target];
            if https != 443 {
                args.insert(2, &flag);
            }
            run_with_timeout(&program, &args, Duration::from_secs(15))?;
            https
        }
    };
    Ok(match https {
        443 => url,
        _ => format!("{url}:{https}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailscale_status_parsing() {
        let ok = r#"{"BackendState":"Running","CertDomains":["studio.tail123.ts.net"],"Self":{"DNSName":"Studio.Tail123.ts.net."}}"#;
        assert_eq!(
            parse_tailscale_status(ok).unwrap(),
            "https://studio.tail123.ts.net"
        );
        let stopped = r#"{"BackendState":"Stopped","Self":{"DNSName":"studio.tail123.ts.net."}}"#;
        assert!(parse_tailscale_status(stopped).is_err());
        let missing_state = r#"{"Self":{"DNSName":"studio.tail123.ts.net."}}"#;
        assert!(parse_tailscale_status(missing_state).is_err());
        let no_certs = r#"{"BackendState":"Running","CertDomains":[],"Self":{"DNSName":"studio.tail123.ts.net."}}"#;
        assert!(parse_tailscale_status(no_certs).is_err());
        let no_dns = r#"{"BackendState":"Running","Self":{"DNSName":""}}"#;
        assert!(parse_tailscale_status(no_dns).is_err());
    }

    #[test]
    fn serve_status_parsing() {
        let parse = |raw: &str| ServeState::parse(raw).unwrap();
        let quotabar = "http://127.0.0.1:8787";
        assert_eq!(parse("{}"), ServeState::default());
        assert_eq!(parse("null").free_port(8787), Some(443));
        assert!(ServeState::parse("oops").is_err());

        // Another app has the plain address, and a second one the next choice.
        let busy = parse(
            r#"{"TCP":{"443":{"HTTPS":true},"8787":{"HTTPS":true}},
                "Web":{"a.b.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:3000/"}}},
                       "a.b.ts.net:8787":{"Handlers":{"/x":{"Path":"/tmp"}}}}}"#,
        );
        assert_eq!(busy.port_of("http://127.0.0.1:3000"), Some(443));
        assert_eq!(busy.port_of(quotabar), None);
        assert_eq!(busy.free_port(8787), Some(8788));

        // Other paths leave the plain address free. Funnel and raw TCP do not.
        let path = r#"{"TCP":{"443":{"HTTPS":true}},"Web":{"a.b.ts.net:443":{"Handlers":{"/x":{"Path":"/tmp"}}}}}"#;
        assert_eq!(parse(path).free_port(8787), Some(443));
        let funnel = parse(r#"{"AllowFunnel":{"a.b.ts.net:443":true}}"#);
        assert_eq!(funnel.free_port(8787), Some(8787));
        let raw = parse(r#"{"TCP":{"443":{"TCPForward":"127.0.0.1:22"}}}"#);
        assert_eq!(raw.free_port(8787), Some(8787));

        // Ours is found again on any port, also while a terminal holds it open.
        let ours = r#"{"Foreground":{"1":{"Web":{"a.b.ts.net:9000":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:8787"}}}}}}}"#;
        assert_eq!(parse(ours).port_of(quotabar), Some(9000));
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
            Path::new("/home/me/my bin/quotabar"),
            Path::new("/home/me/100% data/quotabar"),
            "/home/me/.local/bin:/usr/bin\nExecStart=/evil",
        );
        assert!(unit.contains("WorkingDirectory=\"/home/me/100%% data/quotabar\""));
        assert!(unit.contains("ExecStart=\"/home/me/my bin/quotabar\""));
        assert!(unit.contains("Environment=\"PATH=/home/me/.local/bin:/usr/binExecStart=/evil\""));
        assert!(!unit.contains("\nExecStart=/evil"));
        assert!(unit.contains("UMask=0077"));

        let win = render_windows_task_xml(
            Path::new(r"\\?\C:\Users\me\quotabar.exe"),
            Path::new(r"\\?\C:\Users\me\AppData\Local\quotabar"),
        );
        assert!(win.contains(r"<Command>C:\Users\me\quotabar.exe</Command>"));
        assert!(win
            .contains(r"<WorkingDirectory>C:\Users\me\AppData\Local\quotabar</WorkingDirectory>"));
        assert!(win.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(win.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert_eq!(
            strip_windows_verbatim(r"\\?\UNC\server\share\quotabar.exe"),
            r"\\server\share\quotabar.exe"
        );
    }

    #[test]
    fn random_token_format() {
        let a = random_token().unwrap();
        let b = random_token().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn claude_and_codex_hook_helpers() {
        let dir =
            std::env::temp_dir().join(format!("quotabar-hook-test-{}", random_token().unwrap()));
        fs::create_dir_all(&dir).unwrap();
        let settings = dir.join("settings.json");
        fs::write(&settings, r#"{"theme":"dark"}"#).unwrap();

        let msg = configure_claude_status_line(&settings, "quotabar hook claude").unwrap();
        assert!(msg.contains("configured"));
        let v: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["statusLine"]["command"], "quotabar hook claude");

        // Idempotent on second call.
        assert_eq!(
            configure_claude_status_line(&settings, "quotabar hook claude").unwrap(),
            "already configured"
        );
        // Removal cleans only statusLine and preserves other keys.
        assert!(remove_claude_status_line(&settings));
        let v2: Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(v2["theme"], "dark");
        assert!(v2.get("statusLine").is_none());

        // Never overwrites or removes a user's custom statusLine.
        fs::write(
            &settings,
            r#"{"statusLine":{"type":"command","command":"my-custom-bar"}}"#,
        )
        .unwrap();
        assert!(
            configure_claude_status_line(&settings, "quotabar claude-status")
                .unwrap()
                .contains("skipped")
        );
        assert!(!remove_claude_status_line(&settings));

        // Codex Stop hook merges cleanly and is idempotent.
        let hooks = dir.join("hooks.json");
        let cmd = "\"/usr/local/bin/quotabar\" hook codex \"/d\"";
        fs::write(
            &hooks,
            r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"mine"}]}]}}"#,
        )
        .unwrap();
        assert!(configure_stop_hook(&hooks, cmd, CODEX_HOOK)
            .unwrap()
            .contains("configured in"));
        assert_eq!(
            configure_stop_hook(&hooks, cmd, CODEX_HOOK).unwrap(),
            "already configured"
        );
        let load =
            || -> Value { serde_json::from_str(&fs::read_to_string(&hooks).unwrap()).unwrap() };
        assert_eq!(load()["hooks"]["Stop"].as_array().unwrap().len(), 2);
        // Removal keeps the user's own hook and reports when nothing is left to remove.
        assert!(remove_stop_hook(&hooks, CODEX_HOOK));
        assert!(!remove_stop_hook(&hooks, CODEX_HOOK));
        assert_eq!(load()["hooks"]["Stop"][0]["hooks"][0]["command"], "mine");
        assert_eq!(load()["hooks"]["Stop"].as_array().unwrap().len(), 1);
        // Exact argv ownership checks reject wrappers, comments, extra flags, and foreign commands.
        for owned in [
            "quotabar hook grok-status",
            "\"/usr/local/bin/quotabar\" hook grok-status \"/d\"",
            "\"/path with spaces/quotabar\" hook grok-status \"/dir with spaces\"",
            "\"C:\\Tools\\quotabar.exe\" hook grok-status \"C:\\Data\"",
        ] {
            assert!(is_owned_grok_command(owned, "grok-status"), "{owned}");
            assert!(!is_owned_grok_command(owned, "grok"), "{owned}");
        }
        for foreign in [
            "echo quotabar hook grok-status",
            "my-custom-bar # quotabar hook grok-status",
            "tee >(quotabar hook grok-status) | mine",
            "~/quotabar-tools/bar.sh --hook grok",
            "\"/usr/local/bin/quotabar\" hook grok-status \"/d\" --verbose",
            "wrapper quotabar hook grok --extra",
            "quotabar hook grok-status \"/d\" && true",
            "quotabar hook grok-status $(id)",
        ] {
            assert!(!is_owned_grok_command(foreign, "grok-status"), "{foreign}");
            assert!(!is_owned_grok_command(foreign, "grok"), "{foreign}");
        }

        // Grok's dedicated Stop hook file: exact ownership, preserves wrappers, updates moved paths, deletes when empty.
        let grok = dir.join("quotabar.json");
        let grok_cmd1 = "\"/usr/local/bin/quotabar\" hook grok \"/d\"";
        let grok_cmd2 = "\"/moved/quotabar\" hook grok \"/new\"";
        fs::write(
            &grok,
            r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"wrapper quotabar hook grok --extra"}]}]}}"#,
        )
        .unwrap();
        assert!(configure_grok_stop_hook(&grok, grok_cmd1)
            .unwrap()
            .contains("configured in"));
        assert_eq!(
            configure_grok_stop_hook(&grok, grok_cmd1).unwrap(),
            "already configured"
        );
        assert!(configure_grok_stop_hook(&grok, grok_cmd2)
            .unwrap()
            .contains("updated in"));
        let grok_val: Value = serde_json::from_str(&fs::read_to_string(&grok).unwrap()).unwrap();
        assert_eq!(grok_val["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(
            grok_val["hooks"]["Stop"][1]["hooks"][0]["command"],
            grok_cmd2
        );
        assert!(remove_grok_stop_hook(&grok));
        assert!(!remove_grok_stop_hook(&grok));
        let grok_after: Value = serde_json::from_str(&fs::read_to_string(&grok).unwrap()).unwrap();
        assert_eq!(
            grok_after["hooks"]["Stop"][0]["hooks"][0]["command"],
            "wrapper quotabar hook grok --extra"
        );
        fs::remove_file(&grok).unwrap();
        configure_grok_stop_hook(&grok, grok_cmd1).unwrap();
        assert!(remove_grok_stop_hook(&grok));
        assert!(!grok.exists());

        // Grok status_line config in config.toml: format-preserving TOML, exact ownership, updates moved path.
        let grok_cfg = dir.join("grok_config.toml");
        let status_cmd = "\"/usr/local/bin/quotabar\" hook grok-status \"/d\"";
        let status_cmd2 = "\"/moved/quotabar\" hook grok-status \"/new\"";
        assert!(configure_grok_status_line(&grok_cfg, status_cmd)
            .unwrap()
            .contains("configured in"));
        assert_eq!(
            configure_grok_status_line(&grok_cfg, status_cmd).unwrap(),
            "already configured"
        );
        assert!(configure_grok_status_line(&grok_cfg, status_cmd2)
            .unwrap()
            .contains("updated in"));
        assert!(fs::read_to_string(&grok_cfg)
            .unwrap()
            .contains("/moved/quotabar"));
        assert!(remove_grok_status_line(&grok_cfg));
        assert!(grok_cfg.exists());
        assert_eq!(fs::read_to_string(&grok_cfg).unwrap(), "");
        assert!(!remove_grok_status_line(&grok_cfg));

        // U1: Symlink whose target has only our block keeps the symlink, target mode, and empties the target.
        #[cfg(unix)]
        {
            let target = dir.join("dotfiles.toml");
            fs::write(&target, "").unwrap();
            fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
            let link = dir.join("config_link.toml");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            assert!(configure_grok_status_line(&link, status_cmd)
                .unwrap()
                .contains("configured in"));
            assert!(fs::read_to_string(&target)
                .unwrap()
                .contains("hook grok-status"));
            assert!(remove_grok_status_line(&link));
            assert!(fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink());
            assert_eq!(
                fs::metadata(&target).unwrap().permissions().mode() & 0o777,
                0o640
            );
            assert_eq!(fs::read_to_string(&target).unwrap(), "");

            // Dangling symlinks are refused without replacing them.
            let dangling = dir.join("dangling.toml");
            std::os::unix::fs::symlink(dir.join("missing.toml"), &dangling).unwrap();
            assert!(configure_grok_status_line(&dangling, status_cmd).is_err());
            assert!(!remove_grok_status_line(&dangling));
            assert!(fs::symlink_metadata(&dangling)
                .unwrap()
                .file_type()
                .is_symlink());
            assert!(!dangling.exists());

            let dangling_hook = dir.join("dangling_quotabar.json");
            std::os::unix::fs::symlink(dir.join("missing.json"), &dangling_hook).unwrap();
            assert!(configure_grok_stop_hook(&dangling_hook, grok_cmd1).is_err());
            assert!(!remove_grok_stop_hook(&dangling_hook));
            assert!(fs::symlink_metadata(&dangling_hook)
                .unwrap()
                .file_type()
                .is_symlink());

            // Symlinked quotabar.json is emptied in-place without deleting the symlink.
            let real_hooks = dir.join("real_hooks.json");
            fs::write(&real_hooks, "{}\n").unwrap();
            let link_hooks = dir.join("quotabar.json");
            std::os::unix::fs::symlink(&real_hooks, &link_hooks).unwrap();
            configure_grok_stop_hook(&link_hooks, grok_cmd1).unwrap();
            assert!(remove_grok_stop_hook(&link_hooks));
            assert!(fs::symlink_metadata(&link_hooks)
                .unwrap()
                .file_type()
                .is_symlink());
            assert_eq!(
                serde_json::from_str::<Value>(&fs::read_to_string(&real_hooks).unwrap()).unwrap(),
                json!({})
            );
            fs::remove_file(&link_hooks).unwrap();
        }

        // U2: Comments above, next to header, inside, and inline are preserved on uninstall and path update.
        let post_edit = format!(
            "[ui]\ntheme = \"d\"\n# compact_mode = true\n\n[ui.status_line] # header-note\n# inside-note\ntype = \"command\" # type-note\ncommand = {} # cmd-note\n",
            serde_json::to_string(status_cmd).unwrap()
        );
        fs::write(&grok_cfg, &post_edit).unwrap();
        assert!(configure_grok_status_line(&grok_cfg, status_cmd2)
            .unwrap()
            .contains("updated in"));
        let after_upd = fs::read_to_string(&grok_cfg).unwrap();
        assert!(after_upd.contains("/moved/quotabar"));
        assert!(after_upd.contains("# cmd-note"), "{after_upd}");
        assert!(remove_grok_status_line(&grok_cfg));
        let after_rem = fs::read_to_string(&grok_cfg).unwrap();
        for comment in [
            "# compact_mode = true",
            "# header-note",
            "# inside-note",
            "# type-note",
            "# cmd-note",
        ] {
            assert!(
                after_rem.contains(comment),
                "missing {comment} in:\n{after_rem}"
            );
        }
        assert!(!after_rem.contains("status_line"));
        assert!(after_rem.parse::<toml_edit::DocumentMut>().is_ok());

        // U2 regressions: comments survive when followed by dotted/implicit tables ([mcp_servers.github], [model.x], [[z.a]]),
        // or a sub-table / dotted key under our block ([ui.status_line.x], z.a = 1), with no loss or duplication.
        for (tail, expected_key) in [
            ("\n[mcp_servers.github]\ncommand = \"gh-mcp\"\n", "gh-mcp"),
            ("\n[model.x]\nid = \"m1\"\n", "m1"),
            ("\n[[z.a]]\nk = 1\n", "k = 1"),
        ] {
            let doc_text = format!(
                "[ui]\ntheme = \"d\"\n# compact_mode = true\n\n[ui.status_line] # hdr-note\ntype = \"command\" # ty-note\ncommand = {} # cm-note\n{tail}",
                serde_json::to_string(status_cmd).unwrap()
            );
            fs::write(&grok_cfg, &doc_text).unwrap();
            assert!(remove_grok_status_line(&grok_cfg), "{tail}");
            let out = fs::read_to_string(&grok_cfg).unwrap();
            assert!(out.parse::<toml_edit::DocumentMut>().is_ok(), "{out}");
            assert!(!out.contains("status_line"), "{out}");
            assert!(out.contains("theme = \"d\""), "{out}");
            assert!(out.contains(expected_key), "{out}");
            for c in [
                "# compact_mode = true",
                "# hdr-note",
                "# ty-note",
                "# cm-note",
            ] {
                assert_eq!(out.matches(c).count(), 1, "comment {c} in:\n{out}");
            }
        }
        // Sub-table [ui.status_line.x] and dotted key z.a = 1 under our block: removes our keys, keeps sub-table/key and comments once.
        for (extra, expected) in [
            ("\n[ui.status_line.x]\nk = 1\n", "[ui.status_line.x]"),
            ("z.a = 1\n", "z.a = 1"),
        ] {
            let sub_tbl = format!(
                "[ui.status_line]\ntype = \"command\" # sub-ty\ncommand = {} # sub-cm\n{extra}",
                serde_json::to_string(status_cmd).unwrap()
            );
            fs::write(&grok_cfg, &sub_tbl).unwrap();
            assert!(remove_grok_status_line(&grok_cfg), "{extra}");
            let sub_out = fs::read_to_string(&grok_cfg).unwrap();
            assert!(
                sub_out.parse::<toml_edit::DocumentMut>().is_ok(),
                "{sub_out}"
            );
            assert!(!sub_out.contains("hook grok-status"), "{sub_out}");
            assert!(sub_out.contains(expected), "{sub_out}");
            assert_eq!(sub_out.matches("# sub-ty").count(), 1, "{sub_out}");
            assert_eq!(sub_out.matches("# sub-cm").count(), 1, "{sub_out}");
        }

        // Comments-only file after removing sole owned block is preserved, never deleted.
        let comments_only = format!(
            "# top-only comment\n[ui.status_line]\ntype = \"command\"\ncommand = {}\n",
            serde_json::to_string(status_cmd).unwrap()
        );
        fs::write(&grok_cfg, &comments_only).unwrap();
        assert!(remove_grok_status_line(&grok_cfg));
        assert!(grok_cfg.exists());
        let co_after = fs::read_to_string(&grok_cfg).unwrap();
        assert!(co_after.contains("# top-only comment"), "{co_after}");
        assert!(!co_after.contains("status_line"));
        assert!(co_after.parse::<toml_edit::DocumentMut>().is_ok());

        // Owned table with extra user key preserves extra key and removed-key comments.
        let with_extra = format!(
            "[ui.status_line]\ntype = \"command\" # keep-type\ncommand = {} # keep-cmd\npadding = 2\n",
            serde_json::to_string(status_cmd).unwrap()
        );
        fs::write(&grok_cfg, &with_extra).unwrap();
        assert!(remove_grok_status_line(&grok_cfg));
        let ex_after = fs::read_to_string(&grok_cfg).unwrap();
        assert!(ex_after.contains("padding = 2"), "{ex_after}");
        assert!(ex_after.contains("# keep-type"), "{ex_after}");
        assert!(ex_after.contains("# keep-cmd"), "{ex_after}");
        assert!(!ex_after.contains("hook grok-status"));
        assert!(ex_after.parse::<toml_edit::DocumentMut>().is_ok());

        // Mixed line endings (LF doc with one CRLF inside multiline string) do not convert LF lines to CRLF.
        let mixed = "note = \"\"\"\r\ninner\n\"\"\"\n[ui]\ntheme = \"dark\"\n";
        fs::write(&grok_cfg, mixed).unwrap();
        assert!(configure_grok_status_line(&grok_cfg, status_cmd)
            .unwrap()
            .contains("configured in"));
        let mixed_after = fs::read_to_string(&grok_cfg).unwrap();
        assert!(mixed_after.contains("[ui]\ntheme = \"dark\"\n"));
        assert!(!mixed_after.contains("[ui]\r\n"));

        // Grok Stop hook checks exact type="command" and preserves entry matcher/note metadata.
        let meta_hooks = dir.join("meta_hooks.json");
        fs::write(
            &meta_hooks,
            json!({
                "hooks": {
                    "Stop": [
                        {"hooks": [{"type": "prompt", "command": grok_cmd1}]},
                        {"matcher": "*", "note": "keep", "hooks": [{"type": "command", "command": grok_cmd1}]}
                    ]
                }
            })
            .to_string(),
        )
        .unwrap();
        assert!(remove_grok_stop_hook(&meta_hooks));
        let mh: Value = serde_json::from_str(&fs::read_to_string(&meta_hooks).unwrap()).unwrap();
        assert_eq!(mh["hooks"]["Stop"][0]["hooks"][0]["type"], "prompt");
        assert_eq!(mh["hooks"]["Stop"][1]["matcher"], "*");
        assert_eq!(mh["hooks"]["Stop"][1]["note"], "keep");
        assert_eq!(mh["hooks"]["Stop"][1]["hooks"], json!([]));

        // Preserves comments, other sections, and CRLF line endings.
        let base_toml = "# User Grok config\r\n[ui]\r\ntheme = \"dark\"\r\n\r\n# Above next table\r\n[other]\r\nx = 1\r\n";
        fs::write(&grok_cfg, base_toml).unwrap();
        assert!(configure_grok_status_line(&grok_cfg, status_cmd)
            .unwrap()
            .contains("configured in"));
        let with_status = fs::read_to_string(&grok_cfg).unwrap();
        assert!(with_status.parse::<toml_edit::DocumentMut>().is_ok());
        assert!(with_status.contains("# Above next table"));
        assert!(remove_grok_status_line(&grok_cfg));
        assert!(!remove_grok_status_line(&grok_cfg));
        let restored = fs::read_to_string(&grok_cfg).unwrap();
        assert!(restored.contains("# User Grok config\r\n"));
        assert!(restored.contains("# Above next table\r\n[other]\r\nx = 1\r\n"));
        assert!(!restored.contains("status_line"));

        // Owned inline status_line under [ui] is updated on setup and removed cleanly on uninstall.
        let owned_inline = format!(
            "[ui]\ntheme = \"dark\"\nstatus_line = {{ type = \"command\", command = {} }}\n",
            serde_json::to_string(status_cmd).unwrap()
        );
        fs::write(&grok_cfg, &owned_inline).unwrap();
        assert!(configure_grok_status_line(&grok_cfg, status_cmd2)
            .unwrap()
            .contains("updated in"));
        assert!(remove_grok_status_line(&grok_cfg));
        assert_eq!(
            fs::read_to_string(&grok_cfg).unwrap(),
            "[ui]\ntheme = \"dark\"\n"
        );

        // Multiline string containing fake [ui.status_line] is never altered by configure or remove.
        let ml = "note = \"\"\"\nKEEP_MULTILINE\n[ui.status_line]\ntype = \"command\"\ncommand = \"/usr/bin/quotabar hook grok-status /tmp/not-real\"\n\"\"\"\n[ui]\ntheme = \"dark\"\n";
        fs::write(&grok_cfg, ml).unwrap();
        assert!(configure_grok_status_line(&grok_cfg, status_cmd)
            .unwrap()
            .contains("configured in"));
        let ml_cfg = fs::read_to_string(&grok_cfg).unwrap();
        assert!(ml_cfg.contains("KEEP_MULTILINE\n[ui.status_line]\ntype = \"command\"\ncommand = \"/usr/bin/quotabar hook grok-status /tmp/not-real\""));
        assert!(remove_grok_status_line(&grok_cfg));
        let ml_after = fs::read_to_string(&grok_cfg).unwrap();
        assert!(ml_after.contains("KEEP_MULTILINE\n[ui.status_line]\ntype = \"command\"\ncommand = \"/usr/bin/quotabar hook grok-status /tmp/not-real\""));
        assert!(ml_after.parse::<toml_edit::DocumentMut>().is_ok());

        // B1/B2 adversarial cases: inline ui, escaped keys, arrays, wrappers, comments, extra flags -> fail-closed skip & never deleted.
        for custom in [
            "ui = { theme = \"dark\" }\n",
            "ui = { status_line = { type = \"command\", command = \"mine\" } }\n",
            "[ui.\"status\\u005fline\"]\ntype = \"command\"\ncommand = \"mine\"\n",
            "[[ui.status_line]]\ntype = \"command\"\ncommand = \"mine\"\n",
            "[ui.status_line]\ntype = \"command\"\ncommand = \"mine\" # was quotabar hook grok-status\n",
            "[ui.status_line]\ntype = \"command\"\ncommand = \"tee >(quotabar hook grok-status) | mine\"\n",
            "[ui.status_line]\ntype = \"command\"\ncommand = \"~/quotabar-tools/bar.sh --hook grok\"\n",
            "[ui.status_line]\ntype = \"command\"\ncommand = \"echo quotabar hook grok-status\"\n",
            "[ui.status_line]\ntype = \"command\"\ncommand = \"\\\"/usr/local/bin/quotabar\\\" hook grok-status \\\"/d\\\" --verbose\"\n",
            "[ui]\nstatus_line = { type = \"command\", command = \"my-grok-bar\" }\n",
            "ui.status_line.command = \"my-grok-bar\"\n",
        ] {
            fs::write(&grok_cfg, custom).unwrap();
            assert!(
                configure_grok_status_line(&grok_cfg, status_cmd)
                    .unwrap()
                    .contains("skipped"),
                "{custom}"
            );
            assert_eq!(fs::read_to_string(&grok_cfg).unwrap(), custom, "{custom}");
            assert!(!remove_grok_status_line(&grok_cfg), "{custom}");
            assert_eq!(fs::read_to_string(&grok_cfg).unwrap(), custom, "{custom}");
        }

        // Invalid TOML or non-table `ui = 1`: configure returns Err, remove returns false, file untouched.
        for invalid in ["[ui\nbroken", "ui = 1\n", "note = \"\"\"\nunclosed\n"] {
            fs::write(&grok_cfg, invalid).unwrap();
            assert!(
                configure_grok_status_line(&grok_cfg, status_cmd).is_err(),
                "{invalid}"
            );
            assert_eq!(fs::read_to_string(&grok_cfg).unwrap(), invalid);
            assert!(!remove_grok_status_line(&grok_cfg), "{invalid}");
            assert_eq!(fs::read_to_string(&grok_cfg).unwrap(), invalid);
        }

        // Antigravity names each hook and lists its handlers directly under the event.
        let agy = dir.join("agy.json");
        let cmd = "\"/usr/local/bin/quotabar\" hook antigravity \"/d\"";
        let own = json!({"type":"command","command":cmd,"timeout":5});
        let read =
            || -> Value { serde_json::from_str(&fs::read_to_string(&agy).unwrap()).unwrap() };
        for (before, installed, removed) in [
            // The user's handlers survive, even under our name.
            (
                json!({"quotabar":{"Stop":[{"command":"mine"}]},"other":{"Stop":"odd"},"odd":1}),
                json!({"quotabar":{"Stop":[{"command":"mine"},own],"PreInvocation":[own]},"other":{"Stop":"odd"},"odd":1}),
                json!({"quotabar":{"Stop":[{"command":"mine"}]},"other":{"Stop":"odd"},"odd":1}),
            ),
            // A half-installed hook is completed, and one the user turned off stays off.
            (
                json!({"quotabar":{"enabled":false,"Stop":[own]}}),
                json!({"quotabar":{"enabled":false,"Stop":[own],"PreInvocation":[own]}}),
                json!({}),
            ),
        ] {
            fs::write(&agy, before.to_string()).unwrap();
            assert!(configure_antigravity_hook(&agy, cmd)
                .unwrap()
                .contains("configured in"));
            assert_eq!(read(), installed);
            assert_eq!(
                configure_antigravity_hook(&agy, cmd).unwrap(),
                "already configured"
            );
            assert!(remove_antigravity_hook(&agy));
            assert!(!remove_antigravity_hook(&agy));
            assert_eq!(read(), removed);
        }
        for bad in ["", "[]", r#"{"quotabar":1}"#, r#"{"quotabar":{"Stop":{}}}"#] {
            fs::write(&agy, bad).unwrap();
            assert!(configure_antigravity_hook(&agy, cmd).is_err());
            assert!(!remove_antigravity_hook(&agy));
            assert_eq!(fs::read_to_string(&agy).unwrap(), bad);
        }

        // Edits keep key order, permissions and symlinks, and leave no temporary files.
        let real = dir.join("real.json");
        let ordered = "{\n  \"zeta\": 1,\n  \"alpha\": 2,\n  \"mid\": 3\n}\n";
        fs::write(&real, ordered).unwrap();
        #[cfg(unix)]
        let edited = {
            fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
            let link = dir.join("link.json");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            link
        };
        #[cfg(not(unix))]
        let edited = real.clone();
        configure_claude_status_line(&edited, "quotabar hook claude").unwrap();
        assert!(fs::read_to_string(&real).unwrap().contains("statusLine"));
        assert!(remove_claude_status_line(&edited));
        assert_eq!(fs::read_to_string(&real).unwrap(), ordered);
        #[cfg(unix)]
        {
            assert!(fs::symlink_metadata(&edited).unwrap().is_symlink());
            assert_eq!(
                fs::metadata(&real).unwrap().permissions().mode() & 0o777,
                0o640
            );
        }
        replace_file(&dir.join("private.json"), "{}", true).unwrap();
        #[cfg(unix)]
        assert_eq!(
            fs::metadata(dir.join("private.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert!(!fs::read_dir(&dir).unwrap().any(|f| f
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".quotabar-")));

        // An unrelated config.json is not mistaken for ours.
        let other = dir.join("config.json");
        fs::write(&other, r#"{"name":"app","port":3000}"#).unwrap();
        assert!(!is_quotabar_config(&other));
        fs::write(
            &other,
            r#"{"host":"h","port":1,"clients":[],"accounts":{}}"#,
        )
        .unwrap();
        assert!(is_quotabar_config(&other));

        let _ = fs::remove_dir_all(&dir);
    }
}
