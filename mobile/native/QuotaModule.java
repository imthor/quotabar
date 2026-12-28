package app.privatequota;

import android.app.Activity;
import android.app.AlarmManager;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.Window;
import androidx.core.content.FileProvider;
import androidx.core.view.WindowCompat;
import com.facebook.react.bridge.*;
import com.facebook.react.modules.core.DeviceEventManagerModule;
import java.io.*;
import java.net.*;
import java.security.MessageDigest;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicBoolean;
import javax.net.ssl.HttpsURLConnection;

public class QuotaModule extends ReactContextBaseJavaModule {
  private final ReactApplicationContext app;
  private final ExecutorService io = Executors.newSingleThreadExecutor();
  private final AtomicBoolean cancelled = new AtomicBoolean(false);
  private final AtomicBoolean downloading = new AtomicBoolean(false);

  QuotaModule(ReactApplicationContext context) {
    super(context);
    app = context;
  }

  public String getName() {
    return "Quota";
  }

  private File updatesDir() {
    File dir = new File(app.getCacheDir(), "verified");
    if (!dir.exists()) dir.mkdirs();
    return dir;
  }

  private void emitProgress(int bytesWritten, int totalBytes) {
    if (!app.hasActiveReactInstance()) return;
    WritableMap params = Arguments.createMap();
    params.putDouble("bytesWritten", bytesWritten);
    params.putDouble("totalBytes", totalBytes);
    double progress =
        totalBytes > 0
            ? Math.max(0.0, Math.min(1.0, (double) bytesWritten / (double) totalBytes))
            : -1.0;
    params.putDouble("progress", progress);
    app.getJSModule(DeviceEventManagerModule.RCTDeviceEventEmitter.class)
        .emit("AppUpdaterProgress", params);
  }

  private HttpsURLConnection openHttpsFollowingRedirects(String urlString) throws IOException {
    String current = urlString;
    for (int redirects = 0; redirects <= 5; redirects++) {
      URL parsed = new URL(current);
      if (!"https".equals(parsed.getProtocol()))
        throw new IOException("Only HTTPS downloads are allowed.");
      HttpsURLConnection conn = (HttpsURLConnection) parsed.openConnection();
      conn.setInstanceFollowRedirects(false);
      conn.setConnectTimeout(20000);
      conn.setReadTimeout(30000);
      conn.setRequestMethod("GET");
      conn.setRequestProperty(
          "Accept", "application/vnd.android.package-archive, application/octet-stream, */*");
      int status = conn.getResponseCode();
      if (status == 301 || status == 302 || status == 303 || status == 307 || status == 308) {
        String location = conn.getHeaderField("Location");
        conn.disconnect();
        if (location == null || location.isEmpty() || redirects == 5)
          throw new IOException("Too many redirects while downloading update.");
        current = new URL(parsed, location).toString();
        continue;
      }
      if (status < 200 || status >= 300) {
        conn.disconnect();
        throw new IOException("Download failed with HTTP " + status);
      }
      return conn;
    }
    throw new IOException("Too many redirects while downloading update.");
  }

  private void verifyApkMetadata(File file, String version, int code) throws Exception {
    PackageManager pm = app.getPackageManager();
    PackageInfo apk =
        pm.getPackageArchiveInfo(file.getPath(), PackageManager.GET_SIGNING_CERTIFICATES);
    PackageInfo self =
        pm.getPackageInfo(app.getPackageName(), PackageManager.GET_SIGNING_CERTIFICATES);
    if (apk == null
        || apk.signingInfo == null
        || self.signingInfo == null
        || !app.getPackageName().equals(apk.packageName)
        || apk.getLongVersionCode() != code
        || !version.equals(apk.versionName)
        || !java.util.Arrays.equals(
            apk.signingInfo.getApkContentsSigners(), self.signingInfo.getApkContentsSigners()))
      throw new IOException("Wrong package, version or signing key");
  }

  private String sha256OfFile(File file) throws Exception {
    MessageDigest digest = MessageDigest.getInstance("SHA-256");
    byte[] buffer = new byte[32768];
    try (InputStream in = new FileInputStream(file)) {
      int n;
      while ((n = in.read(buffer)) != -1) digest.update(buffer, 0, n);
    }
    StringBuilder hex = new StringBuilder();
    for (byte b : digest.digest()) hex.append(String.format("%02x", b & 255));
    return hex.toString();
  }

  @ReactMethod
  public void load(Promise result) {
    result.resolve(app.getSharedPreferences("snapshot", 0).getString("data", "{}"));
  }

  @ReactMethod
  public void save(String json) {
    app.getSharedPreferences("snapshot", 0).edit().putString("data", json).apply();
  }

  @ReactMethod
  public void sync(String pending, String widget) {
    new Handler(Looper.getMainLooper())
        .post(
            () -> {
              Alerts.replace(app, pending);
              Widget.save(app, widget);
            });
  }

  /** Matches the system navigation bar to the app's theme. Android sets it only at launch. */
  @ReactMethod
  public void setDarkBars(boolean dark) {
    UiThreadUtil.runOnUiThread(
        () -> {
          Activity activity = getCurrentActivity();
          if (activity == null) return;
          Window window = activity.getWindow();
          WindowCompat.getInsetsController(window, window.getDecorView())
              .setAppearanceLightNavigationBars(!dark);
        });
  }

  @ReactMethod
  public void canScheduleExactAlarms(Promise promise) {
    promise.resolve(app.getSystemService(AlarmManager.class).canScheduleExactAlarms());
  }

  @ReactMethod
  public void openAlarmSettings() {
    app.startActivity(
        new Intent(
                Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM,
                Uri.parse("package:" + app.getPackageName()))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
  }

  @ReactMethod
  public void canRequestPackageInstalls(Promise promise) {
    promise.resolve(app.getPackageManager().canRequestPackageInstalls());
  }

  @ReactMethod
  public void openInstallPermissionSettings(Promise promise) {
    try {
      app.startActivity(
          new Intent(
                  Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                  Uri.parse("package:" + app.getPackageName()))
              .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
      promise.resolve(true);
    } catch (Exception e) {
      promise.reject("E_SETTINGS", "Could not open install permission settings.", e);
    }
  }

  @ReactMethod
  public void cancelDownload() {
    cancelled.set(true);
  }

  @ReactMethod
  public void downloadApk(String version, int code, int size, String hash, Promise promise) {
    if (!downloading.compareAndSet(false, true)) {
      promise.reject("E_IN_PROGRESS", "An update download is already in progress.");
      return;
    }
    cancelled.set(false);
    io.execute(
        () -> {
          File dir = updatesDir();
          String tag = "quotabar-v" + version;
          File target = new File(dir, tag + ".apk");
          File tmp = new File(dir, tag + ".apk.tmp");
          HttpsURLConnection conn = null;
          try {
            PackageManager pm = app.getPackageManager();
            if (!version.matches("[0-9]+[.][0-9]+[.][0-9]+")
                || code <= pm.getPackageInfo(app.getPackageName(), 0).getLongVersionCode())
              throw new IOException("Invalid version");
            if (target.exists()
                && target.length() == size
                && sha256OfFile(target).equalsIgnoreCase(hash)) {
              try {
                verifyApkMetadata(target, version, code);
                emitProgress(size, size);
                promise.resolve(target.getAbsolutePath());
                return;
              } catch (Exception ignored) {
                target.delete();
              }
            }
            if (tmp.exists()) tmp.delete();
            String url =
                "https://github.com/imthor/apps/releases/download/" + tag + "/" + tag + ".apk";
            conn = openHttpsFollowingRedirects(url);
            try (InputStream in = conn.getInputStream();
                FileOutputStream out = new FileOutputStream(tmp)) {
              Verified.copy(in, out, size, hash, this::emitProgress, cancelled);
              out.getFD().sync();
            }
            verifyApkMetadata(tmp, version, code);
            if (target.exists()) target.delete();
            if (!tmp.renameTo(target)) throw new IOException("Could not finalize verified APK");
            promise.resolve(target.getAbsolutePath());
          } catch (Exception e) {
            tmp.delete();
            if ("CANCELLED".equals(e.getMessage()) || cancelled.get()) {
              promise.reject("E_CANCELLED", "Download cancelled.");
            } else {
              promise.reject("E_DOWNLOAD", "Could not download or verify this release.", e);
            }
          } finally {
            if (conn != null) conn.disconnect();
            downloading.set(false);
          }
        });
  }

  @ReactMethod
  public void installApk(String filePath, Promise promise) {
    try {
      File dir = updatesDir().getCanonicalFile();
      File file = new File(filePath).getCanonicalFile();
      if (!file.getPath().startsWith(dir.getPath() + File.separator) || !file.exists()) {
        promise.reject("E_NOT_FOUND", "Verified update APK was not found.");
        return;
      }
      Uri uri = FileProvider.getUriForFile(app, "app.privatequota.updates", file);
      app.startActivity(
          new Intent(Intent.ACTION_VIEW)
              .setDataAndType(uri, "application/vnd.android.package-archive")
              .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_GRANT_READ_URI_PERMISSION));
      promise.resolve(true);
    } catch (Exception e) {
      promise.reject("E_INSTALL", "Could not launch the Android installer.", e);
    }
  }

  @ReactMethod
  public void cleanupOldApks(String keepFileName, Promise promise) {
    io.execute(
        () -> {
          try {
            File[] files = updatesDir().listFiles();
            if (files != null) {
              for (File f : files) {
                if (keepFileName == null || !f.getName().equals(keepFileName)) f.delete();
              }
            }
            promise.resolve(true);
          } catch (Exception e) {
            promise.reject("E_CLEANUP", e.getMessage(), e);
          }
        });
  }

  @ReactMethod
  public void addListener(String eventName) {}

  @ReactMethod
  public void removeListeners(int count) {}
}
