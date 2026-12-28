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
function summary(rows) {
  if (!rows.length) return "unknown";
  if (rows.every((r) => r.state === "waiting")) return "blocked";
  if (rows.some((r) => r.state === "waiting")) return "waiting";
  return rows.every((r) => r.state === "ready") ? "ready" : "unknown";
}
function burn(points) {
  let total = null;
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1],
      b = points[i];
    if (a.reset && a.reset === b.reset && b.time < a.reset)
      total = (total || 0) + Math.max(0, a.left - b.left);
  }
  return total;
}
function topModels(events) {
  const counts = new Map();
  let total = 0;
  for (const e of events) {
    const model = typeof e.model === "string" ? e.model.trim() : "";
    if (!model) continue;
    const provider = typeof e.provider === "string" ? e.provider : "";
    const k = key(provider, model);
    const prev = counts.get(k);
    counts.set(k, {
      provider,
      model,
      count: (prev ? prev.count : 0) + 1,
    });
    total++;
  }
  return [...counts.values()]
    .sort((a, b) => b.count - a.count || a.model.localeCompare(b.model))
    .map((m) => ({
      ...m,
      pct: total ? Math.round((m.count * 100) / total) : 0,
    }));
}
if (typeof module !== "undefined")
  module.exports = {
    mergeBuckets,
    latest,
    evaluate,
    summary,
    burn,
    bucket,
    topModels,
  };
