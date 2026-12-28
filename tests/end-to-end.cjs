const assert = require("node:assert/strict");
const { read, model, second, activity } = require("../mobile/data");

(async function client() {
  const url = process.env.QUOTABAR_TEST_URL || "http://127.0.0.1:18787";
  const token =
    process.env.QUOTABAR_TEST_TOKEN ||
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
  const host = { url };
  const source = await read(host, token);
  assert.equal(source.offline, false);
  const other = { ...source, host: "Second" };
  const m = model([source, other], second());
  assert.equal(m.state, "blocked");
  assert.equal(m.windows.length, 5);
  assert.equal(m.next.provider, "Antigravity");
  assert.equal(m.next.at, m.windows[0].reset);
  assert.equal(activity([source, other]).length, 4200);
  const denied = await read(host, "revoked", source);
  assert.equal(denied.offline, true);
  const stale = model([denied], second());
  assert.equal(stale.state, "unknown");
  assert.equal(stale.windows[0].reset, m.windows[0].reset);
  assert.equal(model([denied, source], second()).state, "blocked");
})().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
