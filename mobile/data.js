const {
  account,
  clock,
  fetchRuns,
  mergeRuns,
  percent,
  sample,
  seriesPath,
} = require("./model");
const ADDRESS = /^https:\/\/[a-z0-9-]+\.[a-z0-9.-]+\.ts\.net$/;
const address = (text) => text.trim().toLowerCase().replace(/\/+$/, "");
const validRow = (r) =>
  typeof r?.provider === "string" &&
  typeof r.account === "string" &&
  Array.isArray(r.windows) &&
  r.windows.every(
    (w) =>
      typeof w.left === "number" &&
      w.left >= 0 &&
      w.left <= 100 &&
      typeof w.label === "string",
  );
async function get(host, token, path, request = fetch) {
  if (host.url === "sample") return sample(path);
  const controller = new AbortController(),
    timeout = setTimeout(() => controller.abort(), 12000);
  try {
    const res = await request(host.url + "/api/v1/" + path, {
      headers: { Authorization: "Bearer " + token },
      signal: controller.signal,
      redirect: "error",
    });
    if (!res.ok) throw Object.assign(Error(), { status: res.status });
    const body = await res.json();
    if (body.schema !== 1 || !Array.isArray(body.data)) throw Error();
    if (path === "snapshot" && !body.data.every(validRow)) throw Error();
    return body;
  } finally {
    clearTimeout(timeout);
  }
}
const problem = (e) => (e.status === 401 ? "denied" : "offline");

// Runs from every device that answers. `sources` keeps what each one sent last.
async function loadRuns(hosts, sources, ask) {
  await Promise.all(
    hosts.map(async (h) => {
      try {
        sources[h.url] = await fetchRuns(
          (path) => ask(h, path),
          hosts.length > 1,
        );
      } catch {
        // Keep what this device sent before.
      }
    }),
  );
  return Object.keys(sources).length ? mergeRuns(sources) : null;
}
// Chart points for one quota window from every device that reports the account.
async function loadSeries(hosts, cache, r, w, days, ask) {
  let error = "";
  const parts = await Promise.all(
    hosts
      .filter((h) =>
        cache[h.url]?.snapshot.data.some((x) => account(x) === account(r)),
      )
      .map(async (h) => {
        try {
          return (await ask(h, seriesPath(r, w, days))).data;
        } catch (e) {
          const name = cache[h.url].snapshot.host;
          error =
            e.status === 404
              ? `Update QuotaBar on ${name} to see its history`
              : `Can't load history from ${name}`;
          return [];
        }
      }),
  );
  return { points: parts.flat().sort((a, b) => a[0] - b[0]), error };
}

// Version 0.1.0 saved full history, offline flags and five kinds of sample device.
function migrate(saved) {
  const hosts = (saved.hosts || []).map((h) =>
      h.mode ? { url: "sample" } : h,
    ),
    cache = {};
  for (const h of hosts) {
    const old = saved.cache?.[h.url];
    if (old?.snapshot) cache[h.url] = old;
    else if (h.url !== "sample" && old?.data && old.time)
      cache[h.url] = {
        snapshot: { host: old.host, time: old.time, data: old.data },
      };
  }
  return {
    hosts,
    cache,
    selected: saved.selected || {},
    runs: saved.runs || null,
    appearance: saved.appearance || "system",
    updateMeta: saved.updateMeta,
  };
}
// One line per tool for the home screen widget. `until` is when that line stops being true.
function glance(rows) {
  return rows.map((r) => {
    if (r.state === "unknown") return { text: `${r.provider}, no recent data` };
    if (r.state === "waiting")
      return isFinite(r.at)
        ? {
            text: `${r.provider} out until ${clock(r.at)}`,
            until: r.at,
            after: `${r.provider} should be back`,
          }
        : { text: `${r.provider} out` };
    // The tightest window decides how much a pool has left. Show the best pool.
    const pools = [...new Set(r.windows.map((w) => w.pool))].filter(
      (p, _, all) => p !== "*" || all.length === 1,
    );
    const left = Math.max(
      ...pools.map((p) =>
        Math.min(
          ...r.windows
            .filter((w) => w.pool === p || w.pool === "*")
            .map((w) => w.left),
        ),
      ),
    );
    return { text: `${r.provider} ${percent(left)} left` };
  });
}
function parsePairingCode(raw) {
  if (typeof raw !== "string") return null;
  const trimmed = raw.trim();
  let url = "",
    token = "";
  if (trimmed.startsWith("privatequota://pair?")) {
    const query = trimmed.slice("privatequota://pair?".length);
    for (const part of query.split("&")) {
      const idx = part.indexOf("=");
      if (idx < 0) continue;
      const key = part.slice(0, idx);
      let val = "";
      try {
        val = decodeURIComponent(part.slice(idx + 1));
      } catch {
        return null;
      }
      if (key === "url") url = val;
      else if (key === "token") token = val;
    }
  } else if (trimmed.startsWith("{")) {
    try {
      const obj = JSON.parse(trimmed);
      if (typeof obj.url === "string") url = obj.url;
      if (typeof obj.token === "string") token = obj.token;
    } catch {
      return null;
    }
  } else {
    return null;
  }
  const base = address(url);
  const cleanToken = token.trim();
  if (!ADDRESS.test(base) || !cleanToken) return null;
  return { url: base, token: cleanToken };
}
module.exports = {
  ADDRESS,
  address,
  get,
  glance,
  loadRuns,
  loadSeries,
  migrate,
  parsePairingCode,
  problem,
};
