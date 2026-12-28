package app.privatequota;

import android.app.*;
import android.content.*;
import android.net.Uri;
import java.util.*;
import org.json.*;

public class Alerts extends BroadcastReceiver {
  static SharedPreferences prefs(Context c) {
    return c.getSharedPreferences("alerts", 0);
  }

  public void onReceive(Context c, Intent i) {
    restore(c);
    Refresh.update(c);
  }

  static PendingIntent alarm(Context c, String id) {
    return PendingIntent.getBroadcast(
        c,
        0,
        new Intent(c, Alerts.class).setData(Uri.fromParts("quota", id, null)),
        PendingIntent.FLAG_IMMUTABLE);
  }

  static void restore(Context c) {
    replace(c, prefs(c).getString("pending", "[]"));
  }

  static void replace(Context c, String payload) {
    SharedPreferences p = prefs(c);
    AlarmManager m = c.getSystemService(AlarmManager.class);
    NotificationManager n = c.getSystemService(NotificationManager.class);
    n.createNotificationChannel(
        new NotificationChannel("reset", "Quota resets", NotificationManager.IMPORTANCE_DEFAULT));
    try {
      JSONArray old = new JSONArray(p.getString("pending", "[]")), items = new JSONArray(payload);
      for (int i = 0; i < old.length(); i++)
        m.cancel(alarm(c, old.getJSONObject(i).getString("id")));
      SharedPreferences.Editor edit = p.edit().putString("pending", payload);
      // Forget deliveries of resets that are no longer scheduled.
      Set<String> current = new HashSet<>();
      for (int i = 0; i < items.length(); i++) {
        JSONObject item = items.getJSONObject(i);
        current.add(item.getString("id") + "@" + item.getLong("time") * 1000);
      }
      for (String name : p.getAll().keySet())
        if (!name.equals("pending") && !current.contains(name)) edit.remove(name);
      edit.commit();
      for (int i = 0; i < items.length(); i++) {
        JSONObject item = items.getJSONObject(i);
        long time = item.getLong("time") * 1000;
        String id = item.getString("id"), occurrence = id + "@" + time;
        if (p.getBoolean(occurrence, false)) continue;
        if (Timing.due(System.currentTimeMillis(), time, false)) {
          if (!n.areNotificationsEnabled()) continue;
          // The ID starts with the tool, as in `bucket` in model.js.
          int logo = Widget.logo(new JSONArray(id).getString(0));
          String body =
              item.optBoolean("confirmed")
                  ? "Your quota has reset."
                  : "Your quota should have reset. Open QuotaBar to check.";
          n.notify(
              occurrence,
              1,
              new Notification.Builder(c, "reset")
                  .setSmallIcon(logo != 0 ? logo : R.drawable.notification)
                  .setColor(0xff7c73f6)
                  .setContentTitle(item.getString("title"))
                  .setContentText(body)
                  .setStyle(new Notification.BigTextStyle().bigText(body))
                  .setAutoCancel(true)
                  .setContentIntent(
                      PendingIntent.getActivity(
                          c, 0, new Intent(c, MainActivity.class), PendingIntent.FLAG_IMMUTABLE))
                  .build());
          p.edit().putBoolean(occurrence, true).commit();
        } else {
          PendingIntent op = alarm(c, id);
          try {
            if (m.canScheduleExactAlarms()) {
              m.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, time, op);
              continue;
            }
          } catch (SecurityException denied) {
          }
          m.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, time, op);
        }
      }
    } catch (JSONException invalid) {
      throw new IllegalArgumentException(invalid);
    }
  }
}
