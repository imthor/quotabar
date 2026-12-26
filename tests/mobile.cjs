const {
  read,
  sample,
  schedule,
  model,
  activity,
  points,
  parsePairingCode,
} = require("../mobile/data");
const { release } = require("../mobile/updates");
const assert = require("node:assert/strict");
async function run() {
  const t = 10000;
  for (const [mode, state] of Object.entries({
    ready: "ready",
    partial: "waiting",
    blocked: "blocked",
    offline: "unknown",
    stale: "unknown",
  })) {
    const snap = sample(t, mode);
    const m = model([snap], t);
    assert.equal(m.state, state);
    assert.equal(m.windows.length, 5);
    assert.equal(m.windows[0].reset, m.windows[1].reset);
    assert.equal(points([snap, snap], m.windows[0].key, 0).length, 25);
    if (state === "blocked") {
      assert.equal(m.next.provider, "Antigravity");
      assert.equal(m.next.at, t + 2520);
    }
  }
  const snap = sample(t, "blocked");
  const offline = await read(
    { url: "https://host.test.ts.net" },
    "test",
    snap,
    async () => {
      throw Error();
    },
  );
  assert.equal(model([offline], t).state, "unknown");
  assert.equal(activity([snap, offline]).length, snap.events.length);
  const { windows } = model([snap], t);
  const selected = Object.fromEntries(
    windows
      .slice(0, 2)
      .map((w) => [w.key, { id: w.key, time: w.reset, title: w.title }]),
  );
  assert.deepEqual(schedule(selected, windows, t).reminders, selected);
  assert.deepEqual(schedule(selected, [], t).reminders, selected);
  assert.equal(schedule({}, windows, t).pending.length, 0);
  const moved = windows
    .slice(0, 2)
    .map((w, i) => ({ ...w, reset: t + (i ? 5000 : 1000) }));
  assert.deepEqual(
    schedule(selected, moved, t).pending.map((w) => w.time),
    [11000, 15000],
  );
  const confirmed = schedule(
    selected,
    moved.map((w) => ({ ...w, left: 50, observed: t + 2520, reset: t + 8000 })),
    t + 2520,
  );
  assert.equal(confirmed.pending.filter((p) => p.confirmed).length, 2);
  assert.equal(schedule(confirmed.reminders, [], t + 2521).pending.length, 2);
  const releaseInfo = {
    schemaVersion: 1,
    version: "1.0.0",
    versionCode: 3,
    minSupportedVersionCode: 2,
    apkUrl:
      "https://github.com/imthor/apps/releases/download/ai-usage-tracker-v1.0.0/ai-usage-tracker-v1.0.0.apk",
    sha256: "a".repeat(64),
    sizeBytes: 33,
    releaseNotes: [],
  };
  assert.equal(release(releaseInfo, 3), null);
  assert.equal(release(releaseInfo, 1).required, true);
  for (const bad of [
    { versionCode: 0 },
    { sha256: "invalid" },
    { apkUrl: "https://example.org/app.apk" },
    { sizeBytes: -1 },
    { schemaVersion: 2 },
  ])
    assert.throws(() => release({ ...releaseInfo, ...bad }, 1));
  assert.deepEqual(
    parsePairingCode(
      "privatequota://pair?url=https%3A%2F%2FStudio.Tail123.ts.net%2F&token=abc123",
    ),
    { url: "https://studio.tail123.ts.net", token: "abc123" },
  );
  assert.deepEqual(
    parsePairingCode(
      JSON.stringify({ url: "https://mac.tail.ts.net/", token: "tok" }),
    ),
    { url: "https://mac.tail.ts.net", token: "tok" },
  );
  for (const bad of [
    "",
    "https://studio.tail123.ts.net",
    "privatequota://pair?url=http%3A%2F%2Fstudio.tail123.ts.net&token=abc",
    "privatequota://pair?url=https%3A%2F%2Fexample.com&token=abc",
    "privatequota://pair?url=https%3A%2F%2Fstudio.tail123.ts.net&token=",
  ])
    assert.equal(parsePairingCode(bad), null);
}
run().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
