const { latest, evaluate, summary, burn } = require("../mobile/model.js");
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
assert.equal(summary([blocked, agy]), "blocked");
const ready = evaluate(
  { ...row, windows: [...row.windows, { pool: "other", id: "a", left: 1 }] },
  t,
);
assert.equal(ready.state, "ready");
assert.equal(summary([ready]), "ready");
assert.equal(summary([ready, blocked]), "waiting");
for (const status of ["offline", "stale", "error", "unsupported"]) {
  const r = evaluate({ ...row, status }, t);
  assert.equal(r.state, "unknown");
  assert.equal(summary([blocked, r]), "waiting");
  assert.equal(summary([ready, r]), "unknown");
}
assert.equal(evaluate(row, t + 661).state, "unknown");
assert.equal(
  evaluate({ ...row, observed: t + 187200 }, t + 187200).state,
  "unknown",
);
assert.equal(latest([row, { ...row, observed: t - 1 }])[0], row);
assert.equal(latest([row, { ...row, account: "Other" }]).length, 2);
assert.equal(
  burn([
    { left: 18, reset: 2, time: 0 },
    { left: 12, reset: 2, time: 1 },
    { left: 90, reset: 10, time: 3 },
  ]),
  6,
);
const { mergeBuckets, topModels } = require("../mobile/model.js");
const merged = mergeBuckets([
  row,
  { ...row, observed: t + 1, windows: [{ ...row.windows[0], left: 93 }] },
]);
assert.deepEqual(
  merged[0].windows.map((w) => w.left),
  [93, 0],
);
assert.equal(evaluate(merged[0], t + 1).state, "waiting");
assert.deepEqual(
  topModels([
    { provider: "Claude", model: "Opus" },
    { provider: "Claude", model: "Opus" },
    { provider: "Codex", model: "gpt-5-codex" },
    { provider: "Codex", model: "" },
  ]),
  [
    { provider: "Claude", model: "Opus", count: 2, pct: 67 },
    { provider: "Codex", model: "gpt-5-codex", count: 1, pct: 33 },
  ],
);
