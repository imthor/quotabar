package app.privatequota;

import android.app.AlarmManager;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import androidx.core.content.FileProvider;
import com.facebook.react.bridge.*;
import java.io.*;
import java.net.*;
import java.util.concurrent.*;
import javax.net.ssl.HttpsURLConnection;

public class QuotaModule extends ReactContextBaseJavaModule {
  private final Context app;
  private final ExecutorService io = Executors.newSingleThreadExecutor();

  QuotaModule(ReactApplicationContext context) {
    super(context);
    app = context;
  }

  public String getName() {
    return "Quota";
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

  @ReactMethod
  public void permissions() {
    String action =
        app.getSystemService(AlarmManager.class).canScheduleExactAlarms()
            ? Settings.ACTION_APPLICATION_DETAILS_SETTINGS
            : Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM;
    app.startActivity(
        new Intent(action, Uri.parse("package:" + app.getPackageName()))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
  }

  @ReactMethod
  public void update(String version, int code, int size, String hash, Promise promise) {
    io.execute(
        () -> {
          try {
            PackageManager pm = app.getPackageManager();
            if (!version.matches("[0-9]+[.][0-9]+[.][0-9]+")
                || code <= pm.getPackageInfo(app.getPackageName(), 0).getLongVersionCode())
              throw new IOException("Invalid version");
            if (!pm.canRequestPackageInstalls()) {
              app.startActivity(
                  new Intent(
                          Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                          Uri.parse("package:" + app.getPackageName()))
                      .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
              promise.resolve("Allow installation and tap Download again.");
              return;
            }
            String tag = "ai-usage-tracker-v" + version;
            URL url =
                new URL(
                    "https://github.com/imthor/apps/releases/download/" + tag + "/" + tag + ".apk");
            HttpsURLConnection conn = (HttpsURLConnection) url.openConnection();
            conn.setConnectTimeout(12000);
            conn.setReadTimeout(30000);
            File dir = new File(app.getCacheDir(), "verified");
            dir.mkdirs();
            File file = new File(dir, tag + ".apk");
            try (InputStream in = conn.getInputStream();
                OutputStream out = new FileOutputStream(file)) {
              Verified.copy(in, out, size, hash);
            } finally {
              conn.disconnect();
            }
            PackageInfo apk =
                pm.getPackageArchiveInfo(file.getPath(), PackageManager.GET_SIGNING_CERTIFICATES);
            PackageInfo self =
                pm.getPackageInfo(app.getPackageName(), PackageManager.GET_SIGNING_CERTIFICATES);
            if (apk == null
                || !app.getPackageName().equals(apk.packageName)
                || apk.getLongVersionCode() != code
                || !version.equals(apk.versionName)
                || !java.util.Arrays.equals(
                    apk.signingInfo.getApkContentsSigners(),
                    self.signingInfo.getApkContentsSigners()))
              throw new IOException("Wrong package, version or signing key");
            Uri uri = FileProvider.getUriForFile(app, "app.privatequota.updates", file);
            app.startActivity(
                new Intent(Intent.ACTION_VIEW)
                    .setDataAndType(uri, "application/vnd.android.package-archive")
                    .addFlags(
                        Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_GRANT_READ_URI_PERMISSION));
            promise.resolve("Verified. Confirm installation in Android.");
          } catch (Exception e) {
            promise.reject("UPDATE", "Could not verify or install this release.", e);
          }
        });
  }
}
