const assert = require("node:assert/strict");
const { get, loadRuns, loadSeries, problem } = require("../mobile/data");
const { collect, headline, usage } = require("../mobile/model");

(async function client() {
  const url = process.env.QUOTABAR_TEST_URL || "http://127.0.0.1:18787";
  const token =
    process.env.QUOTABAR_TEST_TOKEN ||
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
  const host = { url },
    second = { url: url + "/" }, // The same collector, as if it were another device.
    ask = (_, path) => get(host, token, path);
  const snapshot = await get(host, token, "snapshot"),
    cache = { [url]: { snapshot }, [second.url]: { snapshot } };
  const rows = collect([host, second], cache, {});
  assert.match(headline(rows), /^All tools are out. Antigravity is back at /);
  assert.equal(rows.flatMap((r) => r.windows).length, 5);

  // Runs total the same from one device as from two that report the same runs.
  const count = async (hosts) =>
    usage(await loadRuns(hosts, {}, ask), { weeks: 53 }).total;
  const single = await count([host]);
  assert.ok(single > 4000, String(single));
  assert.equal(await count([host, second]), single);
  const r = rows[0],
    series = await loadSeries([host], cache, r, r.windows[0], 1, ask);
  assert.equal(series.error, "");
  assert.equal(series.points.length, 25);

  const denied = await get(host, "revoked", "snapshot").catch(problem);
  assert.equal(denied, "denied");
  const stale = collect([host], cache, { [url]: denied });
  assert.equal(headline(stale), "No recent data");
  assert.equal(stale[0].windows[0].reset, r.windows[0].reset);
})().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
