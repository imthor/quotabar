const {
  evaluate,
  headline,
  latest,
  level,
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
assert.equal(usage(runs, { weeks: 12, tool: "other" }).total, 0);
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
