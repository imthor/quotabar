// Run from repository root with an optional clean, local imthor/apps checkout.
const fs = require("node:fs"),
  os = require("node:os"),
  path = require("node:path");
const { execFileSync } = require("node:child_process");
const assert = require("node:assert/strict");
const { release } = require("../mobile/updates");
const { expo } = require("../mobile/app.json");
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "quota-stage-"));
try {
  const file = path.join(dir, "fixture");
  fs.writeFileSync(file, "abc");
  execFileSync(process.execPath, [
    "distribution/stage.cjs",
    file,
    dir,
    "Test note",
  ]);
  const app = path.join("apps", expo.slug);
  const staged = JSON.parse(
    fs.readFileSync(path.join(dir, app, "app-release.json")),
  );
  assert.equal(
    staged.sha256,
    "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
  );
  assert.equal(staged.versionCode, expo.android.versionCode);
  assert.equal(release(staged, 0).version, expo.version);
  if (process.argv[2]) {
    const hub = path.join(dir, "hub");
    for (const sub of ["apps", "scripts", "site", "package.json"])
      fs.cpSync(path.join(process.argv[2], sub), path.join(hub, sub), {
        recursive: true,
      });
    fs.cpSync(path.join(dir, app), path.join(hub, app), { recursive: true });
    execFileSync(process.execPath, ["scripts/build-apps.mjs"], {
      cwd: hub,
      stdio: "inherit",
    });
    const result = JSON.parse(
      fs.readFileSync(path.join(hub, "dist", expo.slug, "v1", "app.json")),
    );
    assert.equal(release(result, 0).sha256, staged.sha256);
  }
} finally {
  fs.rmSync(dir, { recursive: true, force: true });
}
