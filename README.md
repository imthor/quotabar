# QuotaBar (`quotabar`)

**QuotaBar** combines private quota windows from your own computers. A Rust binary (`quotabar`) serves a dashboard and a read-only API on IPv4 loopback. The Android app is an Expo React Native app with local Java modules for alarms, a widget and verified APK updates. The iPad dashboard runs in Safari, with an optional Swift shell for local reminders.

## Try it without accounts

Install stable Rust (tested with 1.90), Cargo and a C compiler. From the repository root run

```sh
cargo run --locked -- demo partial
```

Open http://127.0.0.1:8787/ on that machine. Stop with Ctrl-C. Replace `partial` with `ready`, `blocked`, `offline` or `stale`. These in-memory samples never run a provider CLI. The demo token is `demo`. Use a separate browser profile for demo and production. For Android, open **Devices → Explore sample data** before adding any collector. Forget the sample device to start pairing.

The blocked demo has simultaneous short resets in 42 minutes. Antigravity can resume then. Codex must wait for its weekly limit in 2 days 4 hours. The dashboard treats all applicable limits in each pool together and separate pools as alternatives. One percent left counts as ready. A stale or unsupported tool cannot turn the entire dashboard red.

## Configure one collector per computer

1. Install via `cargo binstall quotabar`, `cargo install quotabar`, or run `cargo build --release --locked` and copy `target/release/quotabar` (Windows `quotabar.exe`) into a private application directory outside the repository. Create `config.json` there from [the example](config.example.json). The working directory determines the config and SQLite database. Use a user-only directory, e.g. mode 700 with files 600 on Unix, or a user-restricted ACL on Windows.
2. Generate a different token per client **and** host using a password manager or `openssl rand -hex 32`. Replace every placeholder or remove unused entries. Restart the daemon after editing. Remove a token and restart to revoke it. The collector stores tokens in its local config. Never commit config, database, signing keys or bearer headers.
3. Give hosts distinct labels. Remove providers you do not want to monitor. Use the same alias on two hosts only for the same provider account. Each CLI reads its active local account. If you switch sign-ins, stop and change aliases first. There is one active account per provider per collector. Clients select the freshest sample per provider, alias, pool and bucket, without summing percentages.
4. Authenticate supported CLIs locally as the service user. Ensure the same executable directory is on the service PATH. Launch `./quotabar` (PowerShell `.\quotabar.exe`) from the private directory. For a local browser, leave the URL blank and enter the token in Devices.
5. On your own tailnet, enable HTTPS and restrict access to the collector's TCP 443 to the intended phone and tablet in your Tailscale grants. Check for existing Serve routes first. Run `tailscale serve --bg http://127.0.0.1:8787`, then `tailscale serve status`. Use only the private HTTPS address it reports. Avoid Funnel, port forwarding and public proxies. See [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve).
6. Connect the phone or iPad to Tailscale. Add the HTTPS origin and its dedicated token on each client—or on Android, run `./quotabar pair https://<device>.<tailnet>.ts.net [client-index]` from the collector directory and tap **Devices → Scan QR code**. For Safari use the first collector's HTTPS address, then Share → Add to Home Screen. Leave the URL blank for that same origin. For additional collectors add that dashboard's exact HTTPS origin (no trailing slash) to each additional server's `origins` array. The web dashboard stores credentials and cached data in origin-local storage. Trust every host serving it and use a locked device. Android uses SecureStore for tokens and app-private preferences for cached quota data. Forget lost clients and revoke keys on all collectors.

## Provider and event boundaries

- **Codex** uses [App Server](https://developers.openai.com/codex/app-server/) over stdio, initializes, then calls `account/rateLimits/read`. It normalizes primary and secondary windows from the limit map or the single legacy limit. CLI authentication stays on the machine.
- **Antigravity** runs [agy usage --json](https://antigravity.google/docs/cli/commands/usage/) on a supporting version (try 1.5.22 or later). It accepts grouped or top-level fractional buckets under `command.data`. Count-only output, missing fields, incompatible sign-ins or changed schema may yield unknown. No model prompts, private APIs or token extraction.
- **Grok Build** is unsupported until a documented machine-readable quota interface can be verified. The sample weekly window is fictional. No inference is made about bot or chat quotas. Claude and other unknown names also show unsupported.
- The collector samples every five minutes. Each supported CLI gets one worker, a 12-second read deadline, a 512 KiB output cap, and exponential retry up to one hour. Failed reads keep prior reset metadata labeled unknown. History holds 30 days of normalized snapshots. Estimated burn uses positive changes within an unchanged reset window and is separate from activity.
- **Cooking** counts explicit completed runs. A trusted local completion hook or wrapper can execute `quotabar record Codex 0123456789abcdef0123456789abcdef` from the private directory, replacing the example with a stable opaque 32-hex event ID for that completion. Use the exact configured provider name. On retries or mirrored hooks reuse the ID. Generate a new random ID for each distinct completion, never derive it from prompts or paths. For example, after one successful command use `./quotabar record Codex "$(openssl rand -hex 16)"`. Nothing automatically scans logs. Without a completion integration the run count is unavailable. Events hold provider, alias, ID and completion time only. Clients deduplicate across hosts, group by local time and mark missing days as no data. Activity reads the most recent 50,000 events per account within 366 days. Old events are pruned on polling.

## Background start

Run as the account already signed into the tools. Keep the active directory private and configure the full PATH explicitly for GUI login services.

- **macOS** install a LaunchAgent in `~/Library/LaunchAgents/app.privatequota.plist` with Label `app.privatequota`, ProgramArguments containing the absolute binary path, WorkingDirectory set to the private directory, EnvironmentVariables containing PATH, and RunAtLoad and KeepAlive true. Run `launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/app.privatequota.plist`. Stop with `launchctl bootout gui/$(id -u)/app.privatequota`.
- **Linux** place this unit at `~/.config/systemd/user/quota.service` and copy the binary and config to `~/.local/share/quota`. Adjust PATH to include your CLI installation. Run `systemctl --user daemon-reload`, then `systemctl --user enable --now quota.service`. Stop via `systemctl --user disable --now quota.service`.

```ini
[Unit]
Description=Local AI quota collector
[Service]
WorkingDirectory=%h/.local/share/quota
ExecStart=%h/.local/share/quota/quotabar
Environment=PATH=%h/.local/bin:/usr/local/bin:/usr/bin:/bin
Restart=on-failure
UMask=0077
[Install]
WantedBy=default.target
```

- **Windows** create a Task Scheduler task at logon for your own user, without elevation. Choose the absolute executable as Program, the private directory as Start in, allow restart on failure, disable the execution time limit, and select Do not start a new instance. Stop or disable the task to shut down. Use native CLI executables accessible from that user's PATH.

## Clients, updates and tests

See [Android build and updates](mobile/README.md). The widget shows the first tool when narrow and up to four when wide. Tap it to refresh. Its countdown is the next reported reset, which may precede availability. Data refreshes on app open and every five minutes while active. Cached reminders remain scheduled when offline. Reopen after a reset to learn the next one.

Safari caches the shell and snapshots after an online visit. A closed PWA cannot reliably schedule local alerts. For native iPad notifications install XcodeGen and Xcode on macOS, run `cd ios && xcodegen generate && open Quotas.xcodeproj`, select your signing team and bundle ID and run on iPadOS 17+. The bundled file-origin dashboard needs `"null"` in collector `origins` for CORS. This permits other opaque origins to request access too, so keep bearer tokens private and omit it unless using that shell. iPad uses expected-time calendar notifications for the nearest 60 selected windows. Grant notifications and open again to refresh. No push service.

All `GET /api/v1/{health,snapshot,history,activity}` calls require `Authorization: Bearer <token>`. Responses have schema 1, host, Unix time in seconds, demo marker and data array. History takes optional provider, account, bucket and days (1–30, default 7). Use simple URL-safe aliases. No remote edits, command execution or CORS wildcard.

For local verification use Rust with rustfmt and clippy, Node 22+, JDK 17+, Python 3 and Playwright. Run `python3 -m pip install playwright`, `python3 -m playwright install chromium`, then `./test.sh` on Linux or macOS. Set BROWSER to a Chromium executable if necessary. The CLI integration test supplies isolated stand-ins. No live account is used. CI also builds the collector on three operating systems, Expo on Android and the iPad simulator target.

### Optional Codex completion hook

Start the collector once to initialize the database. For versions supporting the [Codex Stop hook](https://learn.chatgpt.com/docs/hooks), merge this entry into your user hooks.json and substitute both absolute paths. Approve the hook in your CLI if prompted. Use a trusted local installation outside project directories.

```json
{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"\"/absolute/path/quotabar\" codex-stop \"/absolute/path/private-directory\""}]}]}}
```

Codex supplies a JSON envelope on stdin. The handler selects only the event type and a UUID-shaped turn ID, ignores other fields, returns an empty JSON object, and records at most one Stop per turn. It never opens the transcript. Interrupt events, malformed IDs, oversized input, absent configuration and unavailable databases produce no event. This measures observed Stops, including a turn that another hook later continues. Avoid also recording the same turn manually.
