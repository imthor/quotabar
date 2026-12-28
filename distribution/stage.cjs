// Stage for local review. Never contacts GitHub or publishes files.
const fs = require("node:fs"),
  path = require("node:path"),
  { createHash } = require("node:crypto");
const { expo } = require("../mobile/app.json");
const { release } = require("../mobile/updates");
const [apk, out, ...notes] = process.argv.slice(2);
if (!notes.length)
  throw Error("Expected signed.apk output-directory 'release note' ...");
const slug = expo.slug,
  tag = slug + "-v" + expo.version,
  dir = path.join(out, "apps", slug);
const bytes = fs.readFileSync(apk);
const manifest = {
  schemaVersion: 1,
  version: expo.version,
  versionCode: expo.android.versionCode,
  minSupportedVersionCode: 1,
  publishedAt: new Date().toISOString(),
  apkUrl:
    "https://github.com/imthor/apps/releases/download/" +
    tag +
    "/" +
    tag +
    ".apk",
  sizeBytes: bytes.length,
  sha256: createHash("sha256").update(bytes).digest("hex"),
  releaseNotes: notes,
  changelog: [
    { version: expo.version, versionCode: expo.android.versionCode, notes },
  ],
};
release(manifest, 0);
if (fs.existsSync(dir)) throw Error("Use a new staging directory");
fs.mkdirSync(dir, { recursive: true });
fs.writeFileSync(path.join(out, tag + ".apk"), bytes, { flag: "wx" });
fs.cpSync(path.join(__dirname, "site"), path.join(dir, "site"), {
  recursive: true,
});
fs.copyFileSync(
  path.join(__dirname, "../mobile/icon.png"),
  path.join(dir, "site", "icon.png"),
);
function write(name, obj) {
  fs.writeFileSync(path.join(dir, name), JSON.stringify(obj, null, 2) + "\n");
}
write("app-release.json", manifest);
write("meta.json", {
  name: expo.name,
  slug,
  category: "Productivity",
  tagline: "Private quota tracking and reset reminders on Android.",
  summary:
    "Check remaining quotas for Claude Code, Codex, Grok Build, and Antigravity across your computers, with a home-screen widget, reset reminders, and verified in-app updates. Connects to the quotabar CLI over Tailscale.",
  platform: "android",
  releaseUrl: "https://github.com/imthor/apps/releases/tag/" + tag,
  links: [
    {
      label: "CLI",
      href: "./quotabar-cli/",
    },
    {
      label: "Privacy Policy",
      href: "./" + slug + "/privacy-policy.html",
    },
  ],
});
console.log("Staged", tag, manifest.sha256);
