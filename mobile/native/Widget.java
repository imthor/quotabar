package app.privatequota;

import android.app.*;
import android.appwidget.*;
import android.content.*;
import android.text.format.DateUtils;
import android.view.View;
import android.widget.RemoteViews;
import java.text.DateFormat;
import org.json.*;

public class Widget extends AppWidgetProvider {
  static void save(Context c, String data) {
    c.getSharedPreferences("widget", 0).edit().putString("data", data).apply();
    AppWidgetManager m = AppWidgetManager.getInstance(c);
    new Widget().onUpdate(c, m, m.getAppWidgetIds(new ComponentName(c, Widget.class)));
  }

  public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
    if (ids.length == 0) return;
    long now = System.currentTimeMillis(), updated = 0;
    StringBuilder text = new StringBuilder();
    try {
      JSONObject data =
          new JSONObject(c.getSharedPreferences("widget", 0).getString("data", "{}"));
      JSONArray rows = data.getJSONArray("rows");
      for (int i = 0; i < rows.length(); i++) {
        JSONObject row = rows.getJSONObject(i);
        boolean over = row.has("until") && row.getLong("until") * 1000 <= now;
        if (i > 0) text.append('\n');
        text.append(row.getString(over ? "after" : "text"));
      }
      updated = data.getLong("updated") * 1000;
    } catch (JSONException ignored) {
      // Nothing saved yet, or saved by version 0.1.0.
    }
    boolean empty = text.length() == 0 || updated == 0;
    RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget);
    v.setTextViewText(R.id.content, empty ? "Open QuotaBar to see your quotas" : text);
    v.setViewVisibility(R.id.updated, empty ? View.GONE : View.VISIBLE);
    if (!empty)
      v.setTextViewText(
          R.id.updated,
          "Updated "
              + DateUtils.formatSameDayTime(updated, now, DateFormat.MEDIUM, DateFormat.SHORT));
    v.setOnClickPendingIntent(
        android.R.id.background,
        PendingIntent.getActivity(
            c, 0, new Intent(c, MainActivity.class), PendingIntent.FLAG_IMMUTABLE));
    m.updateAppWidget(ids, v);
  }
}
