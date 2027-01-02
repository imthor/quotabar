const {
  deviceHealth,
  deviceSummary,
  evaluate,
  headline,
  latest,
  level,
  lineStatus,
  columnNames,
  lines,
  mergeBuckets,
  mergeRuns,
  names,
  note,
  now,
  sample,
  schedule,
  span,
  split,
  usage,
  windowFact,
} = require("../mobile/model.js");
const assert = require("node:assert/strict");
const t = 1000;
const row = {
  provider: "Codex",
  account: "Work",
  status: "ok",
  observed: t,
  windows: [
    { pool: "p", id: "short", left: 0, reset: t + 2520 },
    { pool: "p", id: "week", left: 0, reset: t + 187200 },
  ],
};
const blocked = evaluate(row, t);
assert.equal(blocked.at, t + 187200);
const agy = evaluate(
  { ...row, provider: "AGY", windows: row.windows.slice(0, 1) },
  t,
);
assert.equal(agy.at, t + 2520);
const ready = evaluate(
  { ...row, windows: [...row.windows, { pool: "other", id: "a", left: 1 }] },
  t,
);
assert.equal(ready.state, "ready");
for (const status of ["offline", "stale", "error", "unsupported"]) {
  const r = evaluate({ ...row, status }, t);
  assert.equal(r.state, "unknown");
}
assert.equal(evaluate(row, t + 661).state, "unknown");
assert.equal(
  evaluate({ ...row, observed: t + 187200 }, t + 187200).state,
  "unknown",
);
assert.equal(latest([row, { ...row, observed: t - 1 }])[0], row);
assert.equal(latest([row, { ...row, account: "Other" }]).length, 2);
const merged = mergeBuckets([
  row,
  { ...row, observed: t + 1, windows: [{ ...row.windows[0], left: 93 }] },
]);
assert.deepEqual(
  merged[0].windows.map((w) => w.left),
  [93, 0],
);
assert.equal(evaluate(merged[0], t + 1).state, "waiting");

// Headline, notes and names.
const at = now();
const tool = (provider, left, reset = at + 7200, extra = {}) => {
  const windows = [{ pool: "default", id: "short", minutes: 300, left, reset }],
    row = { provider, account: "Work", status: "ok", observed: at, windows };
  return evaluate(mergeBuckets([{ ...row, ...extra }])[0], at);
};
assert.equal(headline([]), "No recent data");
assert.equal(headline([tool("Claude", 5)]), "Claude is ready");
assert.equal(
  headline([tool("Claude", 5), tool("Codex", 9)]),
  "All tools are ready",
);
assert.match(
  headline([tool("Claude", 5), tool("Codex", 0)]),
  /^Codex is out until /,
);
assert.match(
  headline([tool("Claude", 0, at + 60), tool("Codex", 0)]),
  /^All tools are out. Claude is back at /,
);
assert.equal(names([]), "");
assert.equal(
  names(["A", "B", "C"].map((provider) => ({ provider }))),
  "A, B, and C",
);
assert.equal(names([{ provider: "A" }, { provider: "B" }]), "A and B");
assert.equal(span(3600 * 27), "1d 3h");
assert.equal(
  note(tool("Codex", 5, at + 60, { observed: at - 7170 })),
  "Updated 2h 0m ago",
);
assert.deepEqual(
  [0, 20, 21].map((n) => level(tool("Codex", n).windows[0])),
  ["out", "low", ""],
);
assert.equal(level(tool("Codex", 50, at - 1).windows[0]), "old");
assert.equal(lines([ready]).length, 2);
// Shortest limit first, whatever order each tool reports.
const short = { pool: "default", id: "short", minutes: 300, left: 5 },
  week = { pool: "default", id: "weekly", minutes: 10080, left: 5 },
  mixed = lines([
    tool("Grok Build", 5, at, { windows: [week] }),
    tool("Antigravity", 5, at, { windows: [week, short] }),
  ]);
assert.deepEqual(columnNames(mixed), ["5-hour", "Weekly"]);
assert.deepEqual(
  mixed[1].windows.map((w) => w.id),
  ["short", "weekly"],
);
assert.deepEqual(columnNames([]), []);

// Reminders follow a moved reset, survive missing data and confirm a real one.
const before = tool("Codex", 0, at + 60),
  id = before.windows[0].key,
  old = { [id]: { id, title: "Old", time: at + 60 } };
assert.deepEqual(schedule(old, []).reminders, old);
assert.equal(schedule({}, [before]).pending.length, 0);
assert.equal(
  schedule(old, [tool("Codex", 0, at + 90)]).pending[0].time,
  at + 90,
);
const due = { [id]: { id, title: "Old", time: at - 60 } },
  confirmed = schedule(due, [tool("Codex", 50)]);
assert.deepEqual(
  confirmed.pending.map((p) => !!p.confirmed),
  [true, false],
);
assert.equal(confirmed.reminders[id].title, "Codex 5-hour (Work)");

// One switch covers every limit, except muted and unused ones.
const used = tool("Codex", 50, at + 60);
assert.equal(schedule({}, [used], {}).pending.length, 1);
assert.equal(schedule({}, [used], { [id]: true }).pending.length, 0);
assert.equal(schedule({}, [tool("Codex", 100)], {}).pending.length, 0);
assert.deepEqual(
  schedule(due, [tool("Codex", 100)], {}).pending.map((p) => p.confirmed),
  [true],
);

// Runs seen by two devices count once; totals add up.
const event = {
  provider: "Claude",
  account: "Work",
  model: "Opus",
  id: "1",
  time: at,
};
const runs = mergeRuns({
  a: { events: [event] },
  b: { events: [event, { ...event, id: "2" }] },
});
assert.equal(usage(runs, { weeks: 12 }).total, 2);
assert.equal(usage(runs, { weeks: 12 }).models[0].count, 2);
assert.equal(usage(runs, { weeks: 12 }).models[0].model, "Opus");
assert.equal(usage(runs, { weeks: 12 }).dayCount, null);
assert.equal(usage(runs, { weeks: 12, tool: "other" }).total, 0);
assert.equal(/\d+ ready ·/.test(headline([tool("Claude", 76), tool("Codex", 0)])), false);
const slot = Math.floor(at / 900);
assert.equal(
  mergeRuns({
    a: {
      runs: [
        { provider: "Codex", account: "Work", model: "", runs: [slot, 3] },
      ],
    },
  })[0].runs[1],
  3,
);
assert.equal(usage(null, { weeks: 53 }).days.length > 364, true);
assert.deepEqual(
  split([[0], [100], [9000]], 1).map((p) => p.length),
  [2, 1],
);
assert.equal(sample("series?days=1").data.length, 96);
assert.equal(split(sample("series?days=7").data, 7).length, 1);

// Status words follow the measurement. Unknown is never called ready or out.
const fact = (left, reset) => windowFact(tool("Codex", left, reset).windows[0]);
assert.equal(fact(76).kind, "ready");
assert.equal(fact(76).text, "Ready");
assert.match(fact(76).reset, /^Resets at /);
assert.equal(fact(18).text, "Low · usable");
assert.equal(fact(18).kind, "low");
assert.equal(fact(0).text, "Out");
assert.equal(fact(0).percent, "0%");
const passedFact = fact(0, at - 10);
assert.equal(passedFact.text, "Reset since last update");
assert.equal(passedFact.percent, "–");
assert.equal(passedFact.reset, "");
const stale = tool("Codex", 40, at + 3600, { observed: at - 1000 });
assert.equal(windowFact(stale.windows[0]).text, "Unknown");
assert.equal(windowFact(stale.windows[0]).percent, "40%");
assert.equal(windowFact(stale.windows[0]).bar, 40);
assert.equal(windowFact(stale.windows[0]).reset, "");
assert.equal(windowFact({ left: null, state: "unknown", reset: at + 100 }).text, "Not reported");
assert.equal(windowFact({ left: null, state: "unknown", reset: at + 100 }).reset, "");
const codexRow = evaluate(
  mergeBuckets([
    {
      provider: "Codex",
      account: "Work",
      status: "ok",
      observed: at,
      windows: [
        { pool: "default", id: "short", minutes: 300, left: 0, reset: at + 3600 },
        { pool: "default", id: "weekly", minutes: 10080, left: 46, reset: at + 86400 },
      ],
    },
  ])[0],
  at,
);
assert.equal(lineStatus(codexRow.windows).text, "Out");
assert.equal(lineStatus([codexRow.windows[1]]).text, "Ready");
assert.equal(lineStatus([stale.windows[0]]).text, "Unknown");
assert.equal(lineStatus([]).text, "Not reported");
assert.equal(lineStatus([{ left: null, state: "unknown" }]).text, "Not reported");

// A reported expired, empty, or stale limit blocks Ready. An absent column does not.
const mixedRow = (windows) =>
  evaluate(
    {
      provider: "Codex",
      account: "Work",
      status: "ok",
      observed: at,
      windows,
    },
    at,
  );
const expiredReady = mixedRow([
  { pool: "default", id: "short", minutes: 300, left: 80, reset: at - 10 },
  { pool: "default", id: "weekly", minutes: 10080, left: 60, reset: at + 86400 },
]);
assert.equal(expiredReady.state, "unknown");
assert.equal(headline([expiredReady]), "No recent data");
assert.equal(lineStatus(expiredReady.windows).text, "Unknown");
assert.equal(windowFact(expiredReady.windows[0]).text, "Reset since last update");
assert.equal(windowFact(expiredReady.windows[1]).text, "Ready");
const unmeasured = mixedRow([
  { pool: "default", id: "short", minutes: 300, left: null, reset: at + 3600 },
  { pool: "default", id: "weekly", minutes: 10080, left: 60, reset: at + 86400 },
]);
assert.equal(unmeasured.state, "unknown");
assert.equal(lineStatus(unmeasured.windows).text, "Unknown");
assert.equal(
  windowFact(unmeasured.windows.find((w) => w.left == null)).text,
  "Not reported",
);
const staleReady = mixedRow([
  {
    pool: "default",
    id: "short",
    minutes: 300,
    left: 40,
    reset: at + 3600,
    observed: at - 1000,
  },
  { pool: "default", id: "weekly", minutes: 10080, left: 60, reset: at + 86400 },
]);
assert.equal(lineStatus(staleReady.windows).text, "Unknown");
assert.equal(windowFact(staleReady.windows[0]).percent, "40%");
assert.equal(windowFact(staleReady.windows[0]).text, "Unknown");
assert.equal(windowFact(staleReady.windows[0]).reset, "");
assert.equal(windowFact(staleReady.windows[1]).text, "Ready");
const weeklyOnly = mixedRow([
  { pool: "default", id: "weekly", minutes: 10080, left: 60, reset: at + 86400 },
]);
assert.equal(lineStatus(weeklyOnly.windows).text, "Ready");
assert.equal(lineStatus([null, weeklyOnly.windows[0]]).text, "Ready");
assert.equal(headline([weeklyOnly]), "Codex is ready");
const lowAndExpired = mixedRow([
  { pool: "default", id: "short", minutes: 300, left: 10, reset: at + 3600 },
  { pool: "default", id: "weekly", minutes: 10080, left: 60, reset: at - 10 },
]);
assert.equal(lineStatus(lowAndExpired.windows).text, "Low · usable");
const outAndExpired = mixedRow([
  { pool: "default", id: "short", minutes: 300, left: 0, reset: at + 3600 },
  { pool: "default", id: "weekly", minutes: 10080, left: 60, reset: at - 10 },
]);
assert.equal(lineStatus(outAndExpired.windows).text, "Out");

// A "*" window limits every model. The shared line is named when models exist.
const sharedTool = (windows) =>
  evaluate(
    {
      provider: "Antigravity",
      account: "Work",
      status: "ok",
      observed: at,
      windows,
    },
    at,
  );
const model = (pool, left, reset = at + 3600) => ({
  pool,
  id: "short",
  minutes: 300,
  left,
  reset,
});
const star = (left, extra = {}) => ({
  pool: "*",
  id: "weekly",
  minutes: 10080,
  left,
  reset: at + 86400,
  ...extra,
});
const sharedLines = (windows) => lines([sharedTool(windows)]);
const named = (list, name) => list.find((l) => l.name === name);
const spent = sharedLines([
  star(0),
  model("Gemini", 80),
  model("Claude", 70),
]);
assert.deepEqual(
  spent.map((l) => l.name),
  ["Gemini", "Claude", "Shared"],
);
assert.equal(spent[0].repeat, false);
assert.equal(spent[2].repeat, true);
assert.equal(lineStatus(named(spent, "Gemini").windows).text, "Out");
assert.equal(lineStatus(named(spent, "Claude").windows).text, "Out");
assert.equal(lineStatus(named(spent, "Shared").windows).text, "Out");
assert.ok(named(spent, "Gemini").windows.some((w) => w.pool === "*"));
assert.equal(sharedTool([star(0), model("Gemini", 80), model("Claude", 70)]).state, "waiting");
assert.match(
  headline([sharedTool([star(0), model("Gemini", 80), model("Claude", 70)])]),
  /^Antigravity is out until /,
);
const expiredShared = sharedLines([
  star(50, { reset: at - 10 }),
  model("Gemini", 80),
  model("Claude", 70),
]);
assert.equal(lineStatus(named(expiredShared, "Gemini").windows).text, "Unknown");
assert.equal(lineStatus(named(expiredShared, "Claude").windows).text, "Unknown");
assert.equal(
  lineStatus(named(expiredShared, "Shared").windows).text,
  "Reset since last update",
);
assert.equal(
  sharedTool([star(50, { reset: at - 10 }), model("Gemini", 80)]).state,
  "unknown",
);
const unknownShared = sharedLines([
  star(null),
  model("Gemini", 80),
]);
assert.equal(lineStatus(named(unknownShared, "Gemini").windows).text, "Unknown");
assert.equal(lineStatus(named(unknownShared, "Shared").windows).text, "Not reported");
const staleShared = sharedLines([
  star(40, { observed: at - 1000 }),
  model("Gemini", 80),
]);
assert.equal(lineStatus(named(staleShared, "Gemini").windows).text, "Unknown");
assert.equal(lineStatus(named(staleShared, "Shared").windows).text, "Unknown");
assert.equal(windowFact(named(staleShared, "Shared").windows[0]).percent, "40%");
const lowShared = sharedLines([star(10), model("Gemini", 80), model("Claude", 70)]);
assert.equal(lineStatus(named(lowShared, "Gemini").windows).text, "Low · usable");
assert.equal(lineStatus(named(lowShared, "Claude").windows).text, "Low · usable");
assert.equal(lineStatus(named(lowShared, "Shared").windows).text, "Low · usable");
assert.equal(
  headline([sharedTool([star(10), model("Gemini", 80), model("Claude", 70)])]),
  "Antigravity is ready",
);
const readyShared = sharedLines([star(60), model("Gemini", 80), model("Claude", 70)]);
assert.equal(lineStatus(named(readyShared, "Gemini").windows).text, "Ready");
assert.equal(lineStatus(named(readyShared, "Claude").windows).text, "Ready");
assert.equal(lineStatus(named(readyShared, "Shared").windows).text, "Ready");
const mixedShared = sharedLines([
  star(60),
  model("Gemini", 0),
  model("Claude", 80),
]);
assert.equal(lineStatus(named(mixedShared, "Gemini").windows).text, "Out");
assert.equal(lineStatus(named(mixedShared, "Claude").windows).text, "Ready");
assert.equal(lineStatus(named(mixedShared, "Shared").windows).text, "Ready");
assert.equal(
  sharedTool([star(60), model("Gemini", 0), model("Claude", 80)]).state,
  "ready",
);
const onlyShared = lines([
  sharedTool([star(0)]),
]);
assert.equal(onlyShared.length, 1);
assert.equal(onlyShared[0].name, "");
assert.equal(lineStatus(onlyShared[0].windows).text, "Out");

const noon = new Date();
noon.setHours(12, 0, 0, 0);
const today = Math.floor(noon.getTime() / 1000),
  priorDate = new Date(noon);
priorDate.setDate(priorDate.getDate() - 1);
const yesterday = Math.floor(priorDate.getTime() / 1000),
  dayKey = (unix) => {
    const d = new Date(unix * 1000);
    return [d.getFullYear(), d.getMonth() + 1, d.getDate()]
      .map((n) => String(n).padStart(2, "0"))
      .join("-");
  },
  splitRuns = mergeRuns({
    a: {
      events: [
        { provider: "Claude", account: "Work", model: "Opus", id: "t", time: today },
        { provider: "Claude", account: "Work", model: "Opus", id: "y", time: yesterday },
      ],
    },
  }),
  oneDay = usage(splitRuns, { weeks: 12, day: dayKey(today) });
assert.equal(oneDay.total, 2);
assert.equal(oneDay.dayCount, 1);
assert.equal(
  oneDay.hours.reduce((a, b) => a + b, 0),
  oneDay.dayCount,
);
assert.equal(usage(null, { weeks: 2 }).days[0].date.getDay(), 0);
const grok = usage(
  mergeRuns({
    a: {
      runs: [
        {
          provider: "Grok Build",
          account: "Work",
          model: "",
          runs: [Math.floor(today / 900), 4],
        },
      ],
    },
  }),
  { weeks: 12 },
);
assert.equal(grok.models.length, 1);
assert.equal(grok.models[0].model, "");
assert.equal(grok.models[0].count, 4);
assert.equal(grok.models[0].provider, "Grok Build");
assert.equal(grok.total, 4);

assert.equal(deviceHealth("", "offline", true).detail, "Check that QuotaBar is running on this computer.");
assert.equal(deviceHealth("https://laptop.example.ts.net", "offline", true).title, "Offline");
assert.equal(deviceHealth("https://laptop.example.ts.net", "offline", true).detail, "Check Tailscale and the computer.");
assert.equal(deviceHealth("https://laptop.example.ts.net", "denied", false).title, "Token rejected");
assert.equal(deviceHealth("https://laptop.example.ts.net", "denied", false).detail, "Remove this device, then add it again.");
assert.equal(deviceHealth("https://laptop.example.ts.net", undefined, false).title, "Not checked yet");
assert.equal(deviceHealth("https://laptop.example.ts.net", undefined, true).title, "Not checked yet");
assert.equal(deviceHealth("https://laptop.example.ts.net", undefined, "ok").title, "Last check succeeded");
assert.equal(deviceHealth("https://laptop.example.ts.net", undefined, "ok").kind, "ok");
assert.equal(deviceHealth("https://laptop.example.ts.net", undefined, "pending").title, "Checking");
assert.equal(deviceHealth("https://laptop.example.ts.net", undefined, "pending").kind, "pending");
assert.equal(deviceHealth("https://laptop.example.ts.net", "offline", "pending").title, "Offline");
assert.equal(deviceHealth("https://laptop.example.ts.net", "denied", "ok").title, "Token rejected");
assert.equal(deviceHealth("sample", "offline", false).detail, "Sample data is not available.");
assert.equal(deviceSummary(["ok", "offline", "denied"]), "3 devices · 2 need attention");
assert.equal(deviceSummary(["ok"]), "1 device");
assert.equal(deviceSummary(["unknown"]), "1 device · 1 needs attention");
assert.equal(deviceSummary(["ok", "pending"]), "2 devices");
assert.equal(deviceSummary(["pending"]), "1 device");
assert.equal(deviceSummary(["unknown", "pending"]), "2 devices · 1 needs attention");
