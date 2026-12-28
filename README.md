<p align="center">
  <img src="mobile/icon.png" alt="QuotaBar logo" width="140" />
</p>

<h1 align="center">QuotaBar (<code>quotabar</code>)</h1>

**QuotaBar** combines private quota windows from your own computers. A Rust binary (`quotabar`) serves a dashboard and a read-only API on IPv4 loopback. The Android app is an Expo React Native app with local Java modules for alarms, a widget and verified APK updates. The iPad dashboard runs in Safari, with an optional Swift shell for local reminders.

## Try it without accounts

Install stable Rust (tested with 1.90), Cargo and a C compiler. From the repository root run

```sh
cargo run --locked -- demo partial
```

Open http://127.0.0.1:8787/ on that machine. Stop with Ctrl-C. Replace `partial` with `ready`, `blocked`, `offline` or `stale`. These in-memory samples never run a provider CLI. The demo token is `demo`. Use a separate browser profile for demo and production. For Android, open **Devices → Explore sample data** before adding any collector. Forget the sample device to start pairing.

The blocked demo has simultaneous short resets in 42 minutes. Antigravity can resume then. Codex must wait for its weekly limit in 2 days 4 hours. The dashboard treats all applicable limits in each pool together and separate pools as alternatives. One percent left counts as ready. A stale or unsupported tool cannot turn the entire dashboard red.

## Quick setup (one collector per computer)

1. Install via `cargo binstall quotabar`, `cargo install quotabar`, or build with `cargo build --release --locked`.
2. Run `quotabar setup` (interactive wizard; pass `--yes` for non-interactive defaults). It lets you pick which detected providers to monitor (`codex`, `agy`, `claude`, `grok`), creates a private data directory (`~/.local/share/quotabar` on macOS/Linux, `%LOCALAPPDATA%\quotabar` on Windows; mode `700` with `config.json` mode `600` on Unix), generates random 64-hex client tokens, automatically wires the Claude Code `statusLine` hook in `~/.claude/settings.json` (and optional Codex `Stop` hook), installs and starts the user background service (LaunchAgent on macOS, systemd user service on Linux, Task Scheduler job on Windows), and can optionally pair over Tailscale Serve on the spot. Re-running `quotabar setup` preserves your existing `config.json` tokens.
3. Check your quotas directly in the terminal anytime with `quotabar status` (add `--live` to poll CLIs immediately, or `--json` for machine-readable output), or open the local web dashboard at `http://127.0.0.1:8787/`.
4. Authenticate supported CLIs locally as the service user. To pair a phone over Tailscale, run `quotabar pair` (no arguments): it detects your Tailscale MagicDNS hostname, runs `tailscale serve --bg http://127.0.0.1:<port>`, and prints a pairing QR code to scan in **QuotaBar → Devices → Scan QR code**. Pass a client index (`quotabar pair 1`) for a second device, or an explicit URL (`quotabar pair https://<device>.<tailnet>.ts.net [client-index]`).
5. To stop and remove the background service (and any Tailscale Serve route pointing to QuotaBar), run `quotabar uninstall`. Pass `--purge` to also delete the data directory.

### Manual configuration & security notes

- `quotabar`, `quotabar pair`, `quotabar record`, and `quotabar codex-stop` read `config.json` and `quota.db` from the current working directory if `./config.json` exists, and otherwise fall back to the default data directory (`~/.local/share/quotabar` or `%LOCALAPPDATA%\quotabar`).
- To configure manually, copy [the example](config.example.json) to `config.json` in a user-only directory and generate a different token per client **and** host using a password manager or `openssl rand -hex 32`. Restart the daemon after editing. Remove a token and restart to revoke it. Never commit config, database, signing keys or bearer headers.
- Give hosts distinct labels. Remove providers you do not want to monitor. Use the same alias on two hosts only for the same provider account. Each CLI reads its active local account. If you switch sign-ins, stop and change aliases first. There is one active account per provider per collector. Clients select the freshest sample per provider, alias, pool and bucket, without summing percentages.
- On your own tailnet, enable HTTPS and restrict access to the collector's TCP 443 to the intended phone and tablet in your Tailscale grants. Avoid Funnel, port forwarding and public proxies. See [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve).
- For a local browser, open `http://127.0.0.1:8787/`, leave the URL blank, and enter a token in Devices. For Safari on iPad use the first collector's HTTPS address, then Share → Add to Home Screen. For additional collectors add that dashboard's exact HTTPS origin (no trailing slash) to each additional server's `origins` array. The web dashboard stores credentials and cached data in origin-local storage. Trust every host serving it and use a locked device. Android uses SecureStore for tokens and app-private preferences for cached quota data. Forget lost clients and revoke keys on all collectors.

## Provider and event boundaries

- **Codex** uses [App Server](https://developers.openai.com/codex/app-server/) over stdio, initializes, then calls `account/rateLimits/read`. It normalizes primary and secondary windows from the limit map or the single legacy limit. CLI authentication stays on the machine.
- **Antigravity** runs [agy usage --json](https://antigravity.google/docs/cli/commands/usage/) on a supporting version (try 1.5.22 or later). It accepts grouped or top-level fractional buckets under `command.data`. Count-only output, missing fields, incompatible sign-ins or changed schema may yield unknown. No model prompts, private APIs or token extraction.
- **Grok Build** uses `grok agent stdio` over ACP JSON-RPC (`initialize`, then `_x.ai/billing`), normalizing `creditUsagePercent`, `currentPeriod`, and `subscription_tier` without scraping web APIs or extracting credentials.
- **Claude** uses Claude Code's native `statusLine` JSON hook (`quotabar claude-status`), reading only `rate_limits.five_hour` and `rate_limits.seven_day` from `stdin`, discarding all other fields, and writing normalized windows into `quota.db` while printing a compact status line (`5h 76% · 7d 70%`). Never reads Keychain, OAuth tokens, or transcripts. Other unknown provider names show `unsupported`.
- The collector samples every five minutes. Each supported CLI gets one worker, a 30-second read deadline, a 512 KiB output cap, and exponential retry up to one hour. Failed reads keep prior reset metadata labeled unknown. History holds 30 days of normalized snapshots. Estimated burn uses positive changes within an unchanged reset window and is separate from activity.
- **Cooking** counts explicit completed runs. A trusted local completion hook or wrapper can execute `quotabar record Codex 0123456789abcdef0123456789abcdef` from the private directory, replacing the example with a stable opaque 32-hex event ID for that completion. Use the exact configured provider name. On retries or mirrored hooks reuse the ID. Generate a new random ID for each distinct completion, never derive it from prompts or paths. For example, after one successful command use `./quotabar record Codex "$(openssl rand -hex 16)"`. Nothing automatically scans logs. Without a completion integration the run count is unavailable. Events hold provider, alias, ID and completion time only. Clients deduplicate across hosts, group by local time and mark missing days as no data. Activity reads the most recent 50,000 events per account within 366 days. Old events are pruned on polling.

## Background start

`quotabar setup` installs the background service automatically and `quotabar uninstall` removes it. If you prefer manual setup, run as the account already signed into the tools, keep the active directory private, and configure the full PATH explicitly for GUI login services:

- **macOS** LaunchAgent at `~/Library/LaunchAgents/app.privatequota.plist` with Label `app.privatequota`, ProgramArguments containing the absolute binary path, WorkingDirectory set to `~/.local/share/quotabar`, EnvironmentVariables containing PATH, and RunAtLoad and KeepAlive true. Start with `launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/app.privatequota.plist` and stop with `launchctl bootout gui/$(id -u)/app.privatequota`.
- **Linux** systemd user unit at `~/.config/systemd/user/quotabar.service`. Run `systemctl --user daemon-reload`, then `systemctl --user enable --now quotabar.service`. Stop via `systemctl --user disable --now quotabar.service`.

```ini
[Unit]
Description=QuotaBar local AI quota collector
After=network.target
[Service]
WorkingDirectory=%h/.local/share/quotabar
ExecStart=%h/.cargo/bin/quotabar
Environment=PATH=%h/.local/bin:/usr/local/bin:/usr/bin:/bin
Restart=on-failure
RestartSec=5
UMask=0077
[Install]
WantedBy=default.target
```

- **Windows** Task Scheduler task (`QuotaBar`) at logon for your own user, without elevation, pointing to `quotabar.exe`. Stop or disable the task to shut down. Use native CLI executables accessible from that user's PATH.

## Clients, updates and tests

See [Android build and updates](mobile/README.md). The widget shows the first tool when narrow and up to four when wide. Tap it to refresh. Its countdown is the next reported reset, which may precede availability. Data refreshes on app open and every five minutes while active. Cached reminders remain scheduled when offline. Reopen after a reset to learn the next one.

Safari caches the shell and snapshots after an online visit. A closed PWA cannot reliably schedule local alerts. For native iPad notifications install XcodeGen and Xcode on macOS, run `cd ios && xcodegen generate && open Quotas.xcodeproj`, select your signing team and bundle ID and run on iPadOS 17+. The bundled file-origin dashboard needs `"null"` in collector `origins` for CORS. This permits other opaque origins to request access too, so keep bearer tokens private and omit it unless using that shell. iPad uses expected-time calendar notifications for the nearest 60 selected windows. Grant notifications and open again to refresh. No push service.

All `GET /api/v1/{health,snapshot,history,activity}` calls require `Authorization: Bearer <token>`. Responses have schema 1, host, Unix time in seconds, demo marker and data array. History takes optional provider, account, bucket and days (1–30, default 7). Use simple URL-safe aliases. No remote edits, command execution or CORS wildcard.

For local verification use Rust with rustfmt and clippy, Node 22+, JDK 17+, Python 3 and Playwright. Run `python3 -m pip install playwright`, `python3 -m playwright install chromium`, then `./test.sh` on Linux or macOS. Set BROWSER to a Chromium executable if necessary. The CLI integration test supplies isolated stand-ins. No live account is used. CI also builds the collector on three operating systems, Expo on Android and the iPad simulator target.

### Optional Claude Code statusLine hook

To feed Claude Code's native `rate_limits` into QuotaBar without touching credentials or transcripts, add `"Claude": "default"` to `accounts` in your `config.json` (done automatically by `quotabar setup` when `claude` is on `PATH`) and configure `statusLine` in `~/.claude/settings.json`:

```json
{"statusLine":{"type":"command","command":"quotabar claude-status"}}
```

The handler selects only `rate_limits.five_hour` and `rate_limits.seven_day`, discards every other field, writes a normalized sample to `quota.db`, and prints a concise summary (e.g. `5h 76% · 7d 70%`) for Claude Code's status bar.

### Optional Codex completion hook

Start the collector once to initialize the database. For versions supporting the [Codex Stop hook](https://learn.chatgpt.com/docs/hooks), merge this entry into your user hooks.json and substitute both absolute paths. Approve the hook in your CLI if prompted. Use a trusted local installation outside project directories.

```json
{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"\"/absolute/path/quotabar\" codex-stop \"/absolute/path/private-directory\""}]}]}}
```

Codex supplies a JSON envelope on stdin. The handler selects only the event type and a UUID-shaped turn ID, ignores other fields, returns an empty JSON object, and records at most one Stop per turn. It never opens the transcript. Interrupt events, malformed IDs, oversized input, absent configuration and unavailable databases produce no event. This measures observed Stops, including a turn that another hook later continues. Avoid also recording the same turn manually.
