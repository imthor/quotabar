package app.privatequota;

import android.app.PendingIntent;
import android.appwidget.*;
import android.content.*;
import android.content.res.ColorStateList;
import android.net.Uri;
import android.text.format.DateUtils;
import android.util.SizeF;
import android.view.View;
import android.widget.RemoteViews;
import java.text.DateFormat;
import java.util.*;
import org.json.*;

public class Widget extends AppWidgetProvider {
  // Light and dark, as in ui.js.
  private static final int[] BG = {0xffffffff, 0xff111416},
      INK = {0xff1c282d, 0xfff5f6f7},
      SUB = {0xff59666e, 0xffabb4b9},
      LINE = {0xffe6eaec, 0xff2b3135},
      GREEN = {0xff097746, 0xff7cdeb1},
      AMBER = {0xff8a5a00, 0xfff0c14a},
      RED = {0xffbc333d, 0xffff8689};
  // Heights in dp, as in the layouts. Android accepts at most 16 sizes.
  private static final int EDGES = 38, LINE_HEIGHT = 16, SMALL = 30, LARGE = 62, WIDE = 200, MOST = 7;

  static JSONObject data(Context c) throws JSONException {
    return new JSONObject(c.getSharedPreferences("widget", 0).getString("data", "{}"));
  }

  static void save(Context c, String data) {
    c.getSharedPreferences("widget", 0).edit().putString("data", data).apply();
    AppWidgetManager m = AppWidgetManager.getInstance(c);
    new Widget().onUpdate(c, m, m.getAppWidgetIds(new ComponentName(c, Widget.class)));
    Refresh.update(c);
  }

  public void onEnabled(Context c) {
    Refresh.update(c);
  }

  public void onDisabled(Context c) {
    Refresh.update(c);
  }

  public void onUpdate(Context c, AppWidgetManager m, int[] ids) {
    if (ids.length == 0) return;
    RemoteViews v;
    try {
      v = new Drawing(c, data(c)).sizes();
    } catch (JSONException e) {
      // Nothing saved yet, or saved by an older version.
      v = new RemoteViews(c.getPackageName(), R.layout.widget);
      v.setOnClickPendingIntent(android.R.id.background, open(c, null));
    }
    m.updateAppWidget(ids, v);
  }

  private static PendingIntent open(Context c, String tool) {
    Intent i = new Intent(c, MainActivity.class);
    if (tool != null)
      i.setAction(Intent.ACTION_VIEW)
          .setData(
              new Uri.Builder()
                  .scheme("privatequota")
                  .authority("tool")
                  .appendQueryParameter("key", tool)
                  .build());
    return PendingIntent.getActivity(
        c, 0, i, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
  }

  static int logo(String provider) {
    switch (provider) {
      case "Claude":
        return R.drawable.tool_claude;
      case "Codex":
        return R.drawable.tool_codex;
      case "Grok Build":
        return R.drawable.tool_grok;
      case "Antigravity":
        return R.drawable.tool_antigravity;
      default:
        return 0;
    }
  }

  private static class Drawing {
    final Context c;
    final JSONArray rows;
    final String appearance, updated;
    final long now = System.currentTimeMillis();

    Drawing(Context c, JSONObject data) throws JSONException {
      this.c = c;
      rows = data.getJSONArray("rows");
      if (rows.length() == 0) throw new JSONException("No tools");
      appearance = data.getString("appearance");
      updated =
          "Updated "
              + DateUtils.formatSameDayTime(
                  data.getLong("updated") * 1000, now, DateFormat.MEDIUM, DateFormat.SHORT);
    }

    // The launcher shows the largest of these that fits.
    RemoteViews sizes() throws JSONException {
      Map<SizeF, RemoteViews> all = new HashMap<>();
      int most = Math.min(rows.length(), MOST);
      for (int n = 1; n <= most; n++) {
        float height = n == 1 ? 40 : EDGES + n * SMALL;
        all.put(new SizeF(40, n == 1 ? height : height + LINE_HEIGHT), draw(n, false, false));
        all.put(new SizeF(WIDE, height), draw(n, true, false));
      }
      all.put(new SizeF(WIDE, EDGES + most * LARGE), draw(most, true, true));
      return new RemoteViews(all);
    }

    RemoteViews draw(int n, boolean wide, boolean large) throws JSONException {
      RemoteViews v = new RemoteViews(c.getPackageName(), R.layout.widget);
      color(v, android.R.id.background, "setBackgroundColor", BG);
      v.setOnClickPendingIntent(android.R.id.background, open(c, null));
      v.removeAllViews(R.id.rows);
      for (int i = 0; i < n; i++) v.addView(R.id.rows, row(rows.getJSONObject(i), wide, large));
      int more = rows.length() - n;
      // One row fills the smallest size.
      v.setViewVisibility(R.id.updated, n > 1 || large ? View.VISIBLE : View.GONE);
      if (!wide) v.setInt(R.id.updated, "setMaxLines", 2);
      v.setTextViewText(R.id.updated, more > 0 ? more + " more" : updated);
      color(v, R.id.updated, "setTextColor", SUB);
      return v;
    }

    RemoteViews row(JSONObject data, boolean wide, boolean large) throws JSONException {
      RemoteViews v =
          new RemoteViews(c.getPackageName(), large ? R.layout.widget_large : R.layout.widget_small);
      String tool = data.getString("tool"),
          name = data.getString("name"),
          percent = data.getString("percent"),
          detail = data.getString("detail"),
          level = data.getString("level");
      int left = data.getInt("left");
      if (data.has("until") && data.getLong("until") * 1000 <= now) {
        percent = "–";
        detail = "Reset since last update";
        level = "old";
        left = 0;
      }
      int[] tone =
          level.equals("old")
              ? SUB
              : level.equals("low") ? AMBER : level.isEmpty() ? GREEN : RED;
      int logo = logo(data.getString("provider"));
      if (logo != 0) v.setImageViewResource(R.id.logo, logo);
      color(v, R.id.logo, "setColorFilter", INK);
      v.setTextViewText(R.id.name, name);
      color(v, R.id.name, "setTextColor", INK);
      if (!wide) v.setViewVisibility(R.id.name, View.GONE);
      v.setTextViewText(R.id.percent, percent);
      color(v, R.id.percent, "setTextColor", tone);
      v.setContentDescription(R.id.row, name + ", " + percent + " left, " + detail);
      if (large) {
        v.setProgressBar(R.id.bar, 100, left, false);
        tint(v, "setProgressTintList", tone);
        tint(v, "setProgressBackgroundTintList", LINE);
        v.setTextViewText(R.id.detail, detail);
        color(v, R.id.detail, "setTextColor", SUB);
      }
      v.setOnClickPendingIntent(R.id.row, open(c, tool));
      return v;
    }

    // Follows the phone unless the app is set to light or dark.
    int pick(int[] pair, int mode) {
      return pair[appearance.equals("light") ? 0 : appearance.equals("dark") ? 1 : mode];
    }

    void color(RemoteViews v, int id, String method, int[] pair) {
      v.setColorInt(id, method, pick(pair, 0), pick(pair, 1));
    }

    void tint(RemoteViews v, String method, int[] pair) {
      v.setColorStateList(
          R.id.bar,
          method,
          ColorStateList.valueOf(pick(pair, 0)),
          ColorStateList.valueOf(pick(pair, 1)));
    }
  }
}
