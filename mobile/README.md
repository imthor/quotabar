# Android · Expo

Use Node 22+, JDK 17 and an Android SDK with platform 36, build-tools 35.0.0 and 36.0.0, CMake 3.22.1 and NDK 27.1.12297006. Set ANDROID_HOME and JAVA_HOME. Run from this folder on macOS or Linux.

```sh
npm ci
npm test
npm run export
./build.sh
adb install -r android/app/build/outputs/apk/release/app-release.apk
```

The script generates the Android project using the Expo config plugin, then builds an ARM64 APK with the JS bundle embedded for Android 12+. Use `npm run android` for development with Metro. Expo Go cannot run the custom native modules. Keep all changes in this folder outside the generated android subdirectory. The default Expo release variant uses a **development signing key**. Keep test installs separate from production. Changing keys requires uninstalling and pairing again.

**Devices** adds a collector from the code that `quotabar pair` shows, or from its Tailscale Serve HTTPS address and a token from `quotabar token`. The app asks the collector for a snapshot before saving either. Tokens are in Expo SecureStore. The last snapshot of each device, run totals and selected reminders are in the app's private storage. Android app backups are disabled.

**Quotas** fetches only the snapshot, about 1 KB, on open, on resume after a minute, on pull-to-refresh and every five minutes in the foreground. A tool's page fetches its chart and **Activity** fetches run totals when opened. Collectors older than v0.1.6 have no charts here, and send full run events instead of totals. With two or more devices the app always uses events, to count a run both report once. Force-stop and OS power policies can interrupt background operation. Opening the app refreshes the widget and reconciles alarms.

`Refresh.java` runs `refresh.js` about every 30 minutes while the app is closed, but only while a widget is on the home screen or a notification is on. It fetches one snapshot per device, then updates the widget and alarms. Android decides the exact time. Tailscale must be connected, otherwise the last quotas stay and turn grey.

The widget shows one line per tool: its tightest limit, from the best pool if it has several. Its layout depends on its size, and tapping a tool opens that tool's page.

Each window on a tool's page has a **Notify me when it resets** switch, off by default. **Settings → Notify me when any quota resets** covers every limit on every device, and single limits can still be turned off. It skips limits that are still at 100%. Allow notifications on Android 13+. If exact alarms are off, the page links to that setting. Without it Android schedules inexact alarms, which can arrive late. Android may also delay alerts while idle, suppress them with notification settings, or cancel them after force-stop or exact-access revocation. See [Android scheduling rules](https://developer.android.com/develop/background-work/services/alarms/schedule). On reboot, clock changes and exact-access grants the receiver restores saved schedules. Each occurrence is identified by provider, alias, pool, window and UTC timestamp. An alarm is never intentionally fired early. At delivery, the notification says the quota should have reset, unless a fresh later window with available quota confirms it before delivery. A newer snapshot replaces a moved reset.

`Scanner.java` reads the pairing code on the phone with ZXing (Apache 2.0). It replaces expo-camera, whose ML Kit scanner added over 3 MB to the APK.

`model.js` holds the rules and wording shared with the web dashboard, which embeds the same file. Tool logos in `images` come from @lobehub/icons-static-svg (MIT) and the other icons from Lucide (ISC).

## APK distribution

Updates check the public [hub](https://github.com/imthor/apps) manifest at `https://imthor.github.io/apps/quotabar/v1/app.json` when opened, at most every 6 hours, and on demand via **Settings → Check for updates**. A missing entry is normal before publication. No collector token, quota or device label is included. There is no Expo OTA channel. A newer version shows notes and size. Download requires an explicit tap. Android may ask to allow installs from this app. Return to the app to launch the installer automatically. The native module only constructs the hub's versioned GitHub release URL, caps the download at 200 MB, verifies byte length, SHA-256, package, version and signing certificates, then passes the file to Android for confirmation. The APK signer must match the installed app. No silent install.

For maintainers preparing a release for review:

1. Bump version (numeric x.y.z) and versionCode in app.json, and align package.json. Use the same privately backed-up signing key every time. Supply QUOTA_KEYSTORE (absolute path outside the repo), QUOTA_ALIAS, QUOTA_STORE_PASSWORD and QUOTA_KEY_PASSWORD through a secure environment. Run `./build.sh` and inspect the certificate using `apksigner verify --print-certs`. Never distribute the default development key build as a production release.
2. From the repository root run `node distribution/stage.cjs mobile/android/app/build/outputs/apk/release/app-release.apk build/staging "Release note"`. This creates a versioned APK, site, metadata and schema v1 app-release.json. Check release notes, previous changelog entries, publication timestamp and minimum supported version. Use a fresh staging path.
3. Copy the staged apps/quotabar directory into a clean review checkout of imthor/apps and run `npm run build` there. On subsequent releases preserve existing site edits and append prior changelog entries. Confirm dist/quotabar/v1/app.json and test an upgrade from a lower version signed with the same private key.
4. Publication is a separate authorized operation. The hub expects tag `quotabar-v<version>` and asset `quotabar-v<version>.apk` in imthor/apps. Publish the artifact before updating the hub manifest. That repo deploys Pages from main automatically. This project never pushes there or publishes a release.
