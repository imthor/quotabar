package app.privatequota;

import android.app.*;
import android.appwidget.*;
import android.content.*;
import android.os.SystemClock;
import android.widget.RemoteViews;
import org.json.*;

public class Widget extends AppWidgetProvider {
  static void save(Context c, String data) {
    c.getSharedPreferences("widget", 0)
        .edit()
        .putString("data", data)
        .putLong("time", System.currentTimeMillis())
        .apply();
    AppWidgetManager m = AppWidgetManager.getInstance(c);
    new Widget().onUpdate(c, m, m.getAppWidgetIds(new ComponentName(c, Widget.class)));
  }

  public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
    SharedPreferences p = c.getSharedPreferences("widget", 0);
    long now = System.currentTimeMillis();
    for (int id : ids) {
      RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget);
      String text =
          now - p.getLong("time", 0) > 660000 ? "Stale · tap to refresh" : "Cached quotas";
      long first = Long.MAX_VALUE;
      try {
        JSONArray items = new JSONArray(p.getString("data", "[]"));
        int limit =
            m.getAppWidgetOptions(id).getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH) < 220
                ? 1
                : 4;
        for (int i = 0; i < Math.min(items.length(), limit); i++) {
          JSONObject item = items.getJSONObject(i);
          text += "\n" + item.getString("title");
          long at = item.getLong("time") * 1000;
          if (at > now) first = Math.min(first, at);
        }
      } catch (JSONException ignored) {
      }
      v.setTextViewText(R.id.content, text);
      v.setViewVisibility(R.id.timer, first == Long.MAX_VALUE ? 8 : 0);
      if (first != Long.MAX_VALUE) {
        v.setChronometerCountDown(R.id.timer, true);
        v.setChronometer(
            R.id.timer, SystemClock.elapsedRealtime() + first - now, "Reset · %s", true);
      }
      v.setOnClickPendingIntent(
          R.id.root,
          PendingIntent.getActivity(
              c, 0, new Intent(c, MainActivity.class), PendingIntent.FLAG_IMMUTABLE));
      m.updateAppWidget(id, v);
    }
  }
}
