const { evaluate, mergeBuckets, summary, bucket } = require("./model");
const second = () => Math.floor(Date.now() / 1000);
function sample(start, mode) {
  const t = start - (mode === "stale" ? 1800 : 0);
  const data = ["Codex", "Antigravity", "Grok Build"].map((provider, i) => {
    const waiting = mode !== "ready" && (mode !== "partial" || i !== 2);
    return {
      provider,
      account: "Demo",
      observed: t,
      status: "ok",
      windows: [
        ...(i === 2
          ? []
          : [
              {
                id: "short",
                pool: "default",
                left: waiting ? 0 : [64, 82][i],
                label: "5-hour",
                reset: t + 2520,
              },
            ]),
        {
          id: "weekly",
          pool: "default",
          left: waiting && i !== 1 ? 0 : [38, 46, 18][i],
          label: "Weekly",
          reset: t + [187200, 212400, 352800][i],
        },
      ],
    };
  });
  return {
    host: "Studio",
    demo: mode,
    data,
    history: Array.from({ length: 25 }, (_, n) =>
      data.map((r) => ({
        ...r,
        observed: t - 300 * n,
        windows: r.windows.map((w) => ({
          ...w,
          left: Math.min(100, w.left + n),
        })),
      })),
    ).flat(),
    events: Array.from({ length: 1200 }, (_, id) => ({
      id,
      time: t - id * 25237,
      provider: data[id % 3].provider,
      account: "Demo",
      model: ["gpt-5-codex", "gemini-3-pro", "grok-4"][id % 3],
    })),
    offline: mode === "offline",
  };
}
async function read(host, token, previous, request = fetch) {
  if (host.mode) return sample(host.start, host.mode);
  async function get(route) {
    const controller = new AbortController(),
      timeout = setTimeout(() => controller.abort(), 12000);
    try {
      const res = await request(host.url + "/api/v1/" + route, {
        headers: { Authorization: "Bearer " + token },
        signal: controller.signal,
        redirect: "error",
      });
      if (!res.ok) throw Error();
      const body = await res.json();
      if (body.schema !== 1 || !Array.isArray(body.data)) throw Error();
      return body;
    } finally {
      clearTimeout(timeout);
    }
  }
  try {
    const snapshot = await get("snapshot");
    if (
      !snapshot.data.every(
        (r) =>
          Array.isArray(r.windows) &&
          typeof r.provider === "string" &&
          typeof r.account === "string" &&
          r.windows.every(
            (w) =>
              typeof w.left === "number" &&
              w.left >= 0 &&
              w.left <= 100 &&
              typeof w.label === "string",
          ),
      )
    )
      throw Error();
    const [events, history] = await Promise.all(
      ["activity", "history"].map((k) =>
        get(k)
          .then((r) => r.data)
          .catch(() => []),
      ),
    );
    return {
      ...snapshot,
      offline: snapshot.demo === "offline",
      events,
      history,
    };
  } catch {
    return {
      ...(previous || {
        host: host.url,
        data: [
          { provider: "Unknown", account: host.url, observed: 0, windows: [] },
        ],
        events: [],
        history: [],
      }),
      offline: true,
    };
  }
}
function model(sources, now) {
  const rows = mergeBuckets(
    sources.flatMap((s) =>
      s.data.map((r) => ({
        ...r,
        host: s.host,
        status: s.offline ? "offline" : r.status,
      })),
    ),
  ).map((r) => evaluate(r, now));
  const windows = rows
    .flatMap((r) =>
      r.windows.map((w) => ({
        ...w,
        provider: r.provider,
        account: r.account,
        title: [
          r.provider,
          ...(["codex", "default", "*"].includes(w.pool) ? [] : [w.pool]),
          w.label,
          r.account,
        ].join(" · "),
      })),
    )
    .sort((a, b) => (a.reset || Infinity) - (b.reset || Infinity));
  const next = rows
    .filter((r) => r.state === "waiting" && Number.isFinite(r.at))
    .sort((a, b) => a.at - b.at)[0];
  return { rows, windows, next, state: summary(rows) };
}
function schedule(selected, windows, now) {
  const reminders = { ...selected },
    due = [];
  for (const w of windows) {
    const old = selected[w.key];
    if (!old || w.state === "unknown" || !(w.reset > now)) continue;
    if (old.time <= now)
      due.push({ ...old, confirmed: w.observed >= old.time && w.left > 0 });
    reminders[w.key] = { id: w.key, title: w.title, time: w.reset };
  }
  return { reminders, pending: [...due, ...Object.values(reminders)] };
}
function activity(sources) {
  return [
    ...new Map(
      sources.flatMap((s) =>
        s.events.map((e) => [
          JSON.stringify([e.provider, e.account, e.id]),
          { ...e, host: s.host },
        ]),
      ),
    ).values(),
  ];
}
function points(sources, key, from) {
  const out = new Map();
  for (const s of sources)
    for (const r of s.history)
      if (r.observed >= from)
        for (const w of r.windows)
          if (bucket(r, w) === key)
            out.set(r.observed, { ...w, time: r.observed });
  return [...out.values()].sort((a, b) => a.time - b.time);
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
  const base = url.trim().toLowerCase().replace(/\/$/, "");
  const cleanToken = token.trim();
  if (
    !/^https:\/\/[a-z0-9-]+\.[a-z0-9.-]+\.ts\.net$/.test(base) ||
    !cleanToken
  )
    return null;
  return { url: base, token: cleanToken };
}
module.exports = {
  model,
  read,
  second,
  schedule,
  activity,
  points,
  sample,
  parsePairingCode,
};
