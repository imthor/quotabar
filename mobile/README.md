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

**Devices** accepts your Tailscale Serve HTTPS address and dedicated read-only token, either manually or via **Scan QR code** using `quotabar pair https://<device>.<tailnet>.ts.net [client-index]`. Tokens are in Expo SecureStore. Snapshots, run data and selected alarms are in the app's private storage. Android app backups are disabled. The app polls on open, resume, pull-to-refresh and five-minute foreground intervals. Force-stop and OS power policies can interrupt background operation. Opening the app refreshes the widget and reconciles alarms.

**Resets** has a switch per occurrence series, off by default. Allow notifications on Android 13+ and use Alarm permissions to allow Alarms & reminders on Android 12+. Without exact access Android schedules inexact alarms, which can arrive late. Android may also delay alerts while idle, suppress them with notification settings, or cancel them after force-stop or exact-access revocation. See [Android scheduling rules](https://developer.android.com/develop/background-work/services/alarms/schedule). On reboot, clock changes and exact-access grants the receiver restores saved schedules. Each occurrence is identified by provider, alias, pool, window and UTC timestamp. An alarm is never intentionally fired early. At delivery, a reset is expected and unverified unless a fresh later window with available quota confirms it before delivery. A newer snapshot replaces a moved reset. Neither widget nor alarms initiate authenticated background network calls.

## APK distribution

Updates check the public [hub](https://github.com/imthor/apps) manifest at `https://imthor.github.io/apps/quotabar/v1/app.json` automatically every 6 hours and on demand via **Updates → Check for updates**. A missing entry is normal before publication. No collector token, quota or device label is included. There is no Expo OTA channel. A newer version shows notes and size. Download requires an explicit tap. Android may ask to allow installs from this app. Return to the app to launch the installer automatically. The native module only constructs the hub's versioned GitHub release URL, caps the download at 200 MB, verifies byte length, SHA-256, package, version and signing certificates, then passes the file to Android for confirmation. The APK signer must match the installed app. No silent install.

For maintainers preparing a release for review:

1. Bump version (numeric x.y.z) and versionCode in app.json, and align package.json. Use the same privately backed-up signing key every time. Supply QUOTA_KEYSTORE (absolute path outside the repo), QUOTA_ALIAS, QUOTA_STORE_PASSWORD and QUOTA_KEY_PASSWORD through a secure environment. Run `./build.sh` and inspect the certificate using `apksigner verify --print-certs`. Never distribute the default development key build as a production release.
2. From the repository root run `node distribution/stage.cjs mobile/android/app/build/outputs/apk/release/app-release.apk build/staging "Release note"`. This creates a versioned APK, site, metadata and schema v1 app-release.json. Check release notes, previous changelog entries, publication timestamp and minimum supported version. Use a fresh staging path.
3. Copy the staged apps/quotabar directory into a clean review checkout of imthor/apps and run `npm run build` there. On subsequent releases preserve existing site edits and append prior changelog entries. Confirm dist/quotabar/v1/app.json and test an upgrade from a lower version signed with the same private key.
4. Publication is a separate authorized operation. The hub expects tag `quotabar-v<version>` and asset `quotabar-v<version>.apk` in imthor/apps. Publish the artifact before updating the hub manifest. That repo deploys Pages from main automatically. This project never pushes there or publishes a release.
