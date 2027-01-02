"use strict";
const key = (...args) => JSON.stringify(args);
const account = (r) => key(r.provider, r.account);
const bucket = (r, w) => key(r.provider, r.account, w.pool, w.id);
function latest(rows) {
  const map = new Map();
  for (const r of rows) {
    const old = map.get(account(r));
    if (
      !old ||
      old.observed < r.observed ||
      (old.observed === r.observed && old.status !== "ok")
    )
      map.set(account(r), r);
  }
  return [...map.values()];
}
// A device may report only a subset of the account's model pools.
function mergeBuckets(rows) {
  return latest(rows).map((r) => {
    const buckets = new Map();
    for (const source of rows
      .filter((x) => account(x) === account(r))
      .sort(
        (a, b) =>
          a.observed - b.observed ||
          Number(a.status === "ok") - Number(b.status === "ok"),
      )) {
      for (const w of source.windows)
        buckets.set(bucket(source, w), {
          ...w,
          observed: source.observed,
          status: source.status,
          host: source.host,
        });
    }
    return { ...r, windows: [...buckets.values()] };
  });
}
function evaluate(r, t) {
  const windows = r.windows.map((w) => ({
    ...w,
    key: bucket(r, w),
    state:
      (w.status ?? r.status) !== "ok" ||
      t - (w.observed ?? r.observed) > 660 ||
      (w.observed ?? r.observed) > t + 60 ||
      w.left == null ||
      (w.reset && w.reset <= t)
        ? "unknown"
        : w.left > 0
          ? "ready"
          : "waiting",
  }));
  const pools = [
    ...new Set(windows.map((w) => w.pool).filter((p) => p !== "*")),
  ];
  if (!pools.length) pools.push("*");
  const states = pools.map((p) => {
    const relevant = windows.filter((w) => w.pool === p || w.pool === "*");
    const blocked = relevant.filter((w) => w.state === "waiting");
    const uncertain =
      !relevant.length || relevant.some((w) => w.state === "unknown");
    return {
      state: blocked.length ? "waiting" : uncertain ? "unknown" : "ready",
      at:
        blocked.length && !uncertain
          ? Math.max(...blocked.map((w) => w.reset || Infinity))
          : Infinity,
    };
  });
  return {
    ...r,
    windows,
    state: states.some((s) => s.state === "ready")
      ? "ready"
      : states.every((s) => s.state === "waiting")
        ? "waiting"
        : "unknown",
    at: Math.min(...states.map((s) => s.at)),
  };
}

const DAY = 86400;
const now = () => Math.floor(Date.now() / 1000);
const plural = (n, word) =>
  n.toLocaleString() + " " + word + (n === 1 ? "" : "s");
const providers = (rows) => [...new Set(rows.map((r) => r.provider))];
// Android's JavaScript engine has no Intl.ListFormat.
function names(rows) {
  const all = providers(rows),
    last = all.pop();
  if (!all.length) return last || "";
  return all.join(", ") + (all.length > 1 ? "," : "") + " and " + last;
}
function clock(t) {
  const d = new Date(t * 1000),
    opts = { hour: "numeric", minute: "2-digit" };
  if (d.toDateString() !== new Date().toDateString())
    Object.assign(
      opts,
      Math.abs(t - now()) < 6 * DAY
        ? { weekday: "short" }
        : { month: "short", day: "numeric" },
    );
  return d.toLocaleString([], opts);
}
function span(seconds) {
  const m = Math.max(1, Math.ceil(seconds / 60));
  return m >= 1440
    ? Math.floor(m / 1440) + "d " + Math.floor((m % 1440) / 60) + "h"
    : m >= 60
      ? Math.floor(m / 60) + "h " + (m % 60) + "m"
      : m + "m";
}
const percent = (n) => (n > 0 && n < 1 ? 1 : Math.round(n)) + "%";
const plain = (pool) => ["codex", "default", "*"].includes(pool);
const label = (w) =>
  ({ 300: "5-hour", 1440: "Daily", 10080: "Weekly" })[w.minutes] || w.label;
const passed = (w) => !!w.reset && w.reset <= now();
const level = (w) =>
  passed(w) || w.state === "unknown"
    ? "old"
    : w.left <= 0
      ? "out"
      : w.left <= 20
        ? "low"
        : "";
const resets = (w) =>
  passed(w)
    ? "Reset since last update"
    : w.reset
      ? "Resets in " + span(w.reset - now())
      : "";
// What one limit can honestly say. A missing number is not availability.
// A stored number from an unknown check stays visible and is not called current.
function windowFact(w) {
  if (!w)
    return {
      kind: "unknown",
      text: "Not reported",
      percent: "–",
      bar: null,
      reset: "",
    };
  if (passed(w))
    return {
      kind: "old",
      text: "Reset since last update",
      percent: "–",
      bar: null,
      reset: "",
    };
  if (w.left == null)
    return {
      kind: "unknown",
      text: "Not reported",
      percent: "–",
      bar: null,
      reset: "",
    };
  if (w.state === "unknown")
    return {
      kind: "unknown",
      text: "Unknown",
      percent: percent(w.left),
      bar: w.left,
      reset: "",
    };
  // Exact clock only while this measurement is still current.
  const reset = w.reset ? "Resets at " + clock(w.reset) : "";
  if (w.left <= 0)
    return { kind: "out", text: "Out", percent: percent(w.left), bar: 0, reset };
  if (w.left <= 20)
    return {
      kind: "low",
      text: "Low · usable",
      percent: percent(w.left),
      bar: w.left,
      reset,
    };
  return {
    kind: "ready",
    text: "Ready",
    percent: percent(w.left),
    bar: w.left,
    reset,
  };
}
// Worst known limit on the row. Out, then low, then anything reported that is
// expired or unknown. A column this tool does not report is absent and ignored.
function lineStatus(windows) {
  const facts = (windows || []).filter((w) => w).map(windowFact);
  if (!facts.length) return { kind: "unknown", text: "Not reported" };
  if (facts.some((f) => f.kind === "out")) return { kind: "out", text: "Out" };
  if (facts.some((f) => f.kind === "low"))
    return { kind: "low", text: "Low · usable" };
  const unsettled = facts.some(
    (f) => f.kind === "old" || f.kind === "unknown",
  );
  if (facts.some((f) => f.kind === "ready") && !unsettled)
    return { kind: "ready", text: "Ready" };
  if (facts.every((f) => f.text === "Not reported"))
    return { kind: "unknown", text: "Not reported" };
  if (
    facts.some((f) => f.kind === "old") &&
    facts.every((f) => f.kind === "old" || f.text === "Not reported")
  )
    return { kind: "old", text: "Reset since last update" };
  return { kind: "unknown", text: "Unknown" };
}
function readout(w) {
  const f = windowFact(w);
  if (f.kind === "old" || f.percent === "–") return f.text;
  if (f.kind === "unknown") return f.percent + " last reported, " + f.text;
  return [f.percent + " left", f.text, f.reset].filter(Boolean).join(", ");
}

// Every tool on every device, from the last snapshot of each.
function collect(hosts, cache, problems) {
  const rows = hosts.flatMap((h) =>
    (cache[h.url]?.snapshot.data || []).map((r) => ({
      ...r,
      status: problems[h.url] ? "offline" : r.status,
    })),
  );
  return mergeBuckets(rows).map((r) => evaluate(r, now()));
}
// Shortest first, as in `quotabar status`. A window can come without its length.
const minutes = (w) =>
  w.minutes || { "5-hour": 300, Daily: 1440, Weekly: 10080 }[label(w)] || 1e9;
// The column names every line shares, so a limit is always in the same place.
const columnNames = (list) => [
  ...new Set(
    list
      .flatMap((l) => l.windows)
      .sort((a, b) => minutes(a) - minutes(b))
      .map(label),
  ),
];
// One line per model pool. A "*" window limits every pool, as in evaluate() and
// the CLI, so each model line includes it. The shared line is named when models
// are listed too.
function lines(rows) {
  return rows.flatMap((r) => {
    const seen = [...new Set(r.windows.map((w) => w.pool))];
    if (!seen.length) return { r, windows: [], name: "", key: "" };
    const pools = [
      ...seen.filter((p) => p !== "*"),
      ...seen.filter((p) => p === "*"),
    ];
    const shared = r.windows.filter((w) => w.pool === "*");
    const named = pools.length > 1;
    return pools.map((pool, i) => {
      const own = r.windows
        .filter((w) => w.pool === pool)
        .sort((a, b) => minutes(a) - minutes(b));
      return {
        r,
        windows:
          pool === "*"
            ? own
            : [...own, ...shared].sort((a, b) => minutes(a) - minutes(b)),
        name: pool === "*" && named ? "Shared" : named && !plain(pool) ? pool : "",
        repeat: i > 0,
        key: key(r.provider, r.account, pool),
      };
    });
  });
}
function headline(rows) {
  const out = rows.filter((r) => r.state === "waiting"),
    ready = rows.filter((r) => r.state === "ready"),
    be = (some) => (providers(some).length > 1 ? " are " : " is ");
  if (out.length) {
    const next = out
        .filter((r) => isFinite(r.at))
        .sort((a, b) => a.at - b.at)[0],
      many = providers(out).length > 1,
      who = many && out.length === rows.length ? "All tools" : names(out);
    if (!next) return who + be(out) + "out";
    return many
      ? `${who} are out. ${next.provider} is back at ${clock(next.at)}.`
      : `${who} is out until ${clock(next.at)}`;
  }
  if (!ready.length) return "No recent data";
  return ready.length === rows.length && providers(ready).length > 1
    ? "All tools are ready"
    : names(ready) + be(ready) + "ready";
}
function note(r) {
  if (r.status === "unsupported") return "Not supported";
  if (r.status === "error") return "Last check failed";
  if (!r.observed)
    return r.provider === "Claude"
      ? "Shows after your next Claude Code session"
      : "No data yet";
  const age = now() - r.observed;
  return age > 660 ? `Updated ${span(age)} ago` : "";
}
// Health of one paired device for this session. `phase` is "ok" only after a
// check succeeded in this session, or "pending" while that check is still running.
// A snapshot kept from an earlier session is not a successful check.
function deviceHealth(url, problem, phase) {
  if (problem === "denied")
    return {
      kind: "denied",
      title: "Token rejected",
      detail: "Remove this device, then add it again.",
    };
  if (problem === "offline")
    return {
      kind: "offline",
      title: "Offline",
      detail:
        url === "sample"
          ? "Sample data is not available."
          : url
            ? "Check Tailscale and the computer."
            : "Check that QuotaBar is running on this computer.",
    };
  if (phase === "ok")
    return { kind: "ok", title: "Last check succeeded", detail: "" };
  if (phase === "pending")
    return { kind: "pending", title: "Checking", detail: "" };
  return { kind: "unknown", title: "Not checked yet", detail: "" };
}
function deviceSummary(kinds) {
  const n = kinds.length,
    attention = kinds.filter((k) => k !== "ok" && k !== "pending").length,
    count = plural(n, "device");
  if (!attention) return count;
  return (
    count +
    " · " +
    (attention === 1 ? "1 needs attention" : attention + " need attention")
  );
}
// Move each reminder to its window's next reset, and list the alarms to set.
// With `muted`, every used window not in it gets a reminder.
function schedule(selected, rows, muted) {
  const reminders = { ...selected },
    due = [];
  for (const r of rows)
    for (const w of r.windows) {
      const old = selected[w.key];
      if (w.state === "unknown" || !(w.reset > now())) continue;
      if (old && old.time <= now())
        due.push({ ...old, confirmed: w.observed >= old.time && w.left > 0 });
      if (muted ? !muted[w.key] && Math.round(w.left) < 100 : old)
        reminders[w.key] = reminder(r, w);
      else delete reminders[w.key];
    }
  return { reminders, pending: [...due, ...Object.values(reminders)] };
}
const reminder = (r, w) => ({
  id: w.key,
  time: w.reset,
  title: `${r.provider} ${plain(w.pool) ? "" : w.pool + " "}${label(w)} (${r.account})`,
});

const seriesPath = (r, w, days) =>
  "series?" +
  Object.entries({
    provider: r.provider,
    account: r.account,
    pool: w.pool,
    bucket: w.id,
    days,
  })
    .map(([k, v]) => k + "=" + encodeURIComponent(v))
    .join("&");
// Lines break where the device was off, so split the points at those gaps.
function split(points, days) {
  const gap = days === 1 ? 1800 : 7200,
    parts = [];
  for (const p of points) {
    const part = parts[parts.length - 1];
    if (part && p[0] - part[part.length - 1][0] <= gap) part.push(p);
    else parts.push([p]);
  }
  return parts;
}
function ticks(start, days) {
  const list = [],
    end = start + days * DAY,
    tick = new Date(start * 1000);
  tick.setHours(0, 0, 0, 0);
  while (tick / 1000 < end) {
    if (tick / 1000 >= start)
      list.push([
        tick / 1000,
        tick.toLocaleString(
          [],
          days === 1 ? { hour: "numeric" } : { weekday: "short" },
        ),
      ]);
    if (days === 1) tick.setHours(tick.getHours() + 6);
    else tick.setDate(tick.getDate() + 1);
  }
  return list;
}

async function fetchRuns(get, several) {
  const events = async () => ({ events: (await get("activity")).data });
  // Two devices can report the same run, and only full events carry the ID to match them.
  if (several) return events();
  try {
    return { runs: (await get("runs")).data };
  } catch (e) {
    if (e.status !== 404) throw e;
    return events(); // Collector older than v0.1.6.
  }
}
function mergeRuns(sources) {
  const groups = new Map(),
    seen = new Set();
  const add = ({ provider, account, model = "" }, slot, n) => {
    const k = key(provider, account, model);
    if (!groups.has(k))
      groups.set(k, { provider, account, model, slots: new Map() });
    const { slots } = groups.get(k);
    slots.set(slot, (slots.get(slot) || 0) + n);
  };
  for (const s of Object.values(sources)) {
    for (const r of s.runs || [])
      for (let i = 0; i < r.runs.length; i += 2)
        add(r, +r.runs[i], +r.runs[i + 1]);
    for (const e of s.events || []) {
      const id = key(e.provider, e.account, e.id);
      if (!seen.has(id)) add(e, Math.floor(e.time / 900), 1);
      seen.add(id);
    }
  }
  return [...groups.values()].map(({ slots, ...group }) => ({
    ...group,
    runs: [...slots].flat(),
  }));
}
const local = (d) =>
  [d.getFullYear(), d.getMonth() + 1, d.getDate()]
    .map((n) => String(n).padStart(2, "0"))
    .join("-");
const monthDay = (d) =>
  d.toLocaleDateString([], { month: "short", day: "numeric" });
const hourName = (h) =>
  new Date(2000, 0, 1, h).toLocaleString([], { hour: "numeric" });
// Totals for the calendar, which starts on a Sunday, and for one day or all of them.
function usage(runs, { weeks, tool, day }) {
  const today = new Date(),
    first = new Date(
      today.getFullYear(),
      today.getMonth(),
      today.getDate() - today.getDay() - (weeks - 1) * 7,
    ),
    byDay = {},
    hours = Array(24).fill(0),
    models = new Map();
  let total = 0,
    dayCount = day ? 0 : null;
  for (const r of runs || []) {
    if (tool && tool !== account(r)) continue;
    const name = r.model || "",
      m = key(r.provider, name);
    for (let i = 0; i < r.runs.length; i += 2) {
      const d = new Date(r.runs[i] * 900000),
        n = r.runs[i + 1];
      if (d < first) continue;
      const k = local(d);
      total += n;
      byDay[k] = (byDay[k] || 0) + n;
      if (day && day !== k) continue;
      if (day) dayCount += n;
      hours[d.getHours()] += n;
      // An empty model is still a recorded run. Grok often has no model name.
      models.set(m, {
        ...r,
        model: name,
        count: (models.get(m)?.count || 0) + n,
      });
    }
  }
  // Compare with a busy day rather than the busiest, so one outlier does not fade the rest.
  const counts = Object.values(byDay).sort((a, b) => a - b),
    high = counts[Math.floor(counts.length * 0.95)] || 1,
    days = [];
  for (let i = 0; i < weeks * 7; i++) {
    const d = new Date(first);
    d.setDate(d.getDate() + i);
    if (d > today) break;
    const k = local(d),
      n = byDay[k] || 0;
    days.push({
      key: k,
      date: d,
      shade: n && Math.min(4, Math.ceil((4 * n) / high)),
      text: `${plural(n, "run")} on ${d.toLocaleDateString([], { weekday: "long", month: "short", day: "numeric" })}`,
    });
  }
  return {
    total,
    dayCount,
    days,
    hours,
    models: [...models.values()].sort(
      (a, b) =>
        b.count - a.count ||
        String(a.model).localeCompare(String(b.model)),
    ),
  };
}
// The columns where a month's name goes, above the calendar.
function monthNames(days) {
  const list = [];
  let month = -1;
  for (let i = 0; i < days.length; i += 7) {
    const { date } = days[i];
    if (date.getMonth() === month) continue;
    // A month that is nearly over in the first column has no room for its name.
    if (i || date.getDate() < 15)
      list.push([i / 7, date.toLocaleString([], { month: "short" })]);
    month = date.getMonth();
  }
  return list;
}

function sample(path) {
  const [name, query] = path.split("?"),
    t = now(),
    next = (length) => t - (t % length) + length;
  const row = (provider, short, weekly) => ({
    provider,
    account: "sample",
    observed: t,
    status: "ok",
    windows: [
      { id: "short", minutes: 300, left: short, reset: next(18000) },
      { id: "weekly", minutes: 10080, left: weekly, reset: next(7 * DAY) },
    ]
      .filter((w) => w.left != null)
      .map((w) => ({ ...w, pool: "default", label: w.id })),
  });
  const data = {
    snapshot: () => [
      row("Claude", 76, 70),
      row("Codex", 0, 46),
      row("Grok Build", null, 18),
    ],
    runs: () =>
      [
        ["Claude", "Opus"],
        ["Codex", "gpt-5-codex"],
      ].map(([provider, model], i) => ({
        provider,
        account: "sample",
        model,
        runs: Array.from({ length: 150 }, (_, n) => [
          Math.floor((t - n * (41000 + i * 9000)) / 900),
          1 + ((n * 7) % 5),
        ]).flat(),
      })),
    series: () => {
      const step = +query.match(/days=(\d+)/)[1] * 900;
      return Array.from({ length: 96 }, (_, n) => {
        const at = t - (95 - n) * step,
          reset = at - (at % (2 * DAY)) + 2 * DAY;
        return [at, Math.round(((reset - at) / (2 * DAY)) * 100), reset];
      });
    },
  }[name]();
  return { schema: 1, host: "Sample device", time: t, data };
}

if (typeof module !== "undefined")
  module.exports = {
    DAY,
    account,
    clock,
    collect,
    columnNames,
    deviceHealth,
    deviceSummary,
    evaluate,
    fetchRuns,
    headline,
    hourName,
    key,
    label,
    latest,
    level,
    lineStatus,
    lines,
    mergeBuckets,
    mergeRuns,
    monthDay,
    monthNames,
    names,
    note,
    now,
    passed,
    percent,
    plural,
    readout,
    reminder,
    resets,
    sample,
    schedule,
    seriesPath,
    span,
    split,
    ticks,
    usage,
    windowFact,
  };
