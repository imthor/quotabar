const {
  get,
  glance,
  loadRuns,
  loadSeries,
  migrate,
  parsePairingCode,
  problem,
} = require("../mobile/data");
const { collect, now } = require("../mobile/model");
const { release } = require("../mobile/updates");
const assert = require("node:assert/strict");
async function run() {
  const url = "https://host.test.ts.net",
    host = { url },
    other = { url: "https://other.test.ts.net" };
  const reply =
    (body, status = 200) =>
    async () => ({
      ok: status === 200,
      status,
      json: async () => ({ schema: 1, host: "Studio", ...body }),
    });
  const fails = async (request, expected) => {
    const e = await get(host, "t", "snapshot", request).then(
      () => assert.fail("should fail"),
      (e) => e,
    );
    assert.equal(problem(e), expected);
  };
  await fails(reply({}, 401), "denied");
  await fails(reply({}, 500), "offline");
  await fails(reply({ data: [{ provider: "Codex" }] }), "offline");
  await fails(reply({ schema: 2, data: [] }), "offline");

  // Sample data, and the widget lines made from it.
  const snapshot = await get({ url: "sample" }, "", "snapshot"),
    cache = { [url]: { snapshot }, [other.url]: { snapshot } },
    rows = collect([host], cache, {});
  assert.deepEqual(
    rows.map((r) => r.state),
    ["ready", "waiting", "ready"],
  );
  const lines = glance(rows);
  assert.equal(lines[0].name, "Claude");
  assert.equal(lines[0].percent, "70%");
  assert.match(lines[0].detail, /^Weekly resets /);
  assert.equal(lines[1].level, "out");
  assert.match(lines[1].detail, /^Back /);
  assert.ok(lines[1].until > now());
  assert.equal(lines[2].level, "low");
  const offline = glance(collect([host], cache, { [url]: "offline" }))[0];
  assert.equal(offline.level, "old");
  assert.match(offline.detail, /^Updated /);
  const none = { ...rows[0], windows: [], state: "unknown", observed: 0 };
  assert.equal(glance([none])[0].percent, "–");
  assert.equal(
    glance([rows[0], { ...rows[0], account: "Work" }])[1].name,
    "Claude (Work)",
  );

  // One device sends totals. Two send events, to match runs both report.
  const asked = [];
  const missing = Object.assign(Error(), { status: 404 });
  const event = { provider: "Codex", account: "sample", id: "1", time: now() };
  const ask = async (h, path) => {
    asked.push(path);
    return { data: path === "activity" ? [event] : [] };
  };
  await loadRuns([host], {}, ask);
  assert.deepEqual(asked.splice(0), ["runs"]);
  assert.equal((await loadRuns([host, other], {}, ask))[0].runs[1], 1);
  assert.deepEqual(asked.splice(0), ["activity", "activity"]);
  const old = async (h, path) => {
    if (path !== "activity") throw missing;
    return ask(h, path);
  };
  assert.equal((await loadRuns([host], {}, old))[0].runs[1], 1);
  const down = async () => {
    throw Error();
  };
  assert.equal(await loadRuns([host], {}, down), null);
  assert.equal(
    (await loadRuns([host], { [url]: { events: [event] } }, down)).length,
    1,
  );
  const [r] = rows,
    [w] = r.windows;
  assert.equal(
    (await loadSeries([host], cache, r, w, 7, old)).error,
    "Update QuotaBar on Sample device to see its history",
  );
  assert.match(
    (await loadSeries([host], cache, r, w, 7, down)).error,
    /^Can't load/,
  );
  const both = await loadSeries(
    [host, other],
    cache,
    r,
    w,
    7,
    async (h, path) => {
      assert.match(
        path,
        /provider=Claude&account=sample&pool=default&bucket=short&days=7$/,
      );
      return { data: [[h === host ? 2 : 1, 50, 9]] };
    },
  );
  assert.deepEqual(both, {
    points: [
      [1, 50, 9],
      [2, 50, 9],
    ],
    error: "",
  });

  // Data saved by version 0.1.0 keeps devices, reminders and the last snapshot only.
  const saved = migrate({
    hosts: [host, { url: "sample", mode: "blocked", start: 1 }],
    cache: {
      [url]: {
        host: "Studio",
        time: 5,
        data: [],
        events: [1],
        history: [1],
        offline: true,
      },
      sample: { host: "Studio", data: [] },
    },
    selected: { a: { id: "a", title: "A", time: 1 } },
  });
  assert.deepEqual(saved.hosts, [host, { url: "sample" }]);
  assert.deepEqual(saved.cache, {
    [url]: { snapshot: { host: "Studio", time: 5, data: [] } },
  });
  assert.equal(saved.selected.a.time, 1);
  assert.deepEqual(migrate(saved), saved);
  assert.deepEqual(migrate({}).hosts, []);

  const releaseInfo = {
    schemaVersion: 1,
    version: "1.0.0",
    versionCode: 3,
    minSupportedVersionCode: 2,
    apkUrl:
      "https://github.com/imthor/apps/releases/download/quotabar-v1.0.0/quotabar-v1.0.0.apk",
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
  const at = (port) =>
    parsePairingCode(
      `privatequota://pair?url=https%3A%2F%2Fmac.tail.ts.net${port}&token=tok`,
    )?.url;
  assert.equal(at("%3A8787"), "https://mac.tail.ts.net:8787");
  assert.equal(at("%3A443%2F"), "https://mac.tail.ts.net");
  assert.equal(at("%3A8787%2Fx"), undefined);
  assert.equal(at("%3Aevil.com"), undefined);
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
