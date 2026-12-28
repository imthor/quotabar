package app.privatequota;

import android.app.job.*;
import android.appwidget.AppWidgetManager;
import android.content.*;
import com.facebook.react.*;
import com.facebook.react.bridge.*;
import com.facebook.react.common.LifecycleState;
import com.facebook.react.jstasks.*;
import org.json.*;

/** Fetches quotas about every 30 minutes for the widget and reset notifications. */
public class Refresh extends JobService implements HeadlessJsTaskEventListener {
  private static final int JOB = 1;
  private static final long PERIOD = 30 * 60 * 1000L, TIMEOUT = 40 * 1000L;
  private JobParameters params;
  private ReactInstanceManager react;
  private ReactInstanceEventListener waiting;
  private HeadlessJsTaskContext tasks;
  private int task = -1;

  /** Runs the job only while a widget or a notification needs it. */
  static void update(Context c) {
    boolean needed = false;
    try {
      JSONObject data = Widget.data(c);
      ComponentName widget = new ComponentName(c, Widget.class);
      needed =
          data.optBoolean("reminders")
              || (data.optJSONArray("rows") != null
                  && data.getJSONArray("rows").length() > 0
                  && AppWidgetManager.getInstance(c).getAppWidgetIds(widget).length > 0);
    } catch (JSONException ignored) {
      // Nothing saved yet.
    }
    JobScheduler jobs = c.getSystemService(JobScheduler.class);
    if (!needed) jobs.cancel(JOB);
    else if (jobs.getPendingJob(JOB) == null)
      jobs.schedule(
          new JobInfo.Builder(JOB, new ComponentName(c, Refresh.class))
              .setPeriodic(PERIOD)
              .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
              .setPersisted(true)
              .build());
  }

  public boolean onStartJob(JobParameters p) {
    params = p;
    react = ((ReactApplication) getApplication()).getReactNativeHost().getReactInstanceManager();
    ReactContext context = react.getCurrentReactContext();
    if (context != null) return start(context);
    waiting =
        ready -> {
          react.removeReactInstanceEventListener(waiting);
          waiting = null;
          if (params != null && !start(ready)) finish();
        };
    react.addReactInstanceEventListener(waiting);
    if (!react.hasStartedCreatingInitialContext()) react.createReactContextInBackground();
    return true;
  }

  private boolean start(ReactContext context) {
    // An open app refreshes itself.
    if (context.getLifecycleState() == LifecycleState.RESUMED) return false;
    tasks = HeadlessJsTaskContext.getInstance(context);
    tasks.addTaskEventListener(this);
    task =
        tasks.startTask(
            new HeadlessJsTaskConfig("refresh", Arguments.createMap(), TIMEOUT, true));
    return true;
  }

  public void onHeadlessJsTaskStart(int id) {}

  public void onHeadlessJsTaskFinish(int id) {
    if (id == task) finish();
  }

  private void release() {
    if (waiting != null) react.removeReactInstanceEventListener(waiting);
    if (tasks != null) tasks.removeTaskEventListener(this);
    waiting = null;
    tasks = null;
    task = -1;
  }

  private void finish() {
    release();
    if (params != null) jobFinished(params, false);
    params = null;
  }

  public boolean onStopJob(JobParameters p) {
    release();
    params = null;
    return false;
  }
}
