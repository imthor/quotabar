const endpoint = "https://imthor.github.io/apps/ai-usage-tracker/v1/app.json";
function release(m, current) {
  const tag = "ai-usage-tracker-v" + m.version;
  if (
    m.schemaVersion !== 1 ||
    !/^\d+\.\d+\.\d+$/.test(m.version) ||
    !Number.isInteger(m.versionCode) ||
    m.versionCode <= 0 ||
    m.versionCode > 2100000000 ||
    !Number.isInteger(m.minSupportedVersionCode) ||
    m.minSupportedVersionCode < 1 ||
    m.minSupportedVersionCode > m.versionCode ||
    !Number.isInteger(m.sizeBytes) ||
    m.sizeBytes <= 0 ||
    m.sizeBytes > 200000000 ||
    !Array.isArray(m.releaseNotes) ||
    !m.releaseNotes.every((n) => typeof n === "string") ||
    !/^[a-f0-9]{64}$/i.test(m.sha256) ||
    m.apkUrl !==
      "https://github.com/imthor/apps/releases/download/" +
        tag +
        "/" +
        tag +
        ".apk"
  )
    throw Error("Invalid update manifest");
  return m.versionCode > current
    ? { ...m, required: m.minSupportedVersionCode > current }
    : null;
}
module.exports = { endpoint, release };
