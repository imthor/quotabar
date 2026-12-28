"use strict";
{
  // Logo paths from @lobehub/icons-static-svg (MIT licence).
  const LOGOS = {
    Claude:
      "M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z",
    Codex:
      "M8.086.457a6.105 6.105 0 013.046-.415c1.333.153 2.521.72 3.564 1.7a.117.117 0 00.107.029c1.408-.346 2.762-.224 4.061.366l.063.03.154.076c1.357.703 2.33 1.77 2.918 3.198.278.679.418 1.388.421 2.126a5.655 5.655 0 01-.18 1.631.167.167 0 00.04.155 5.982 5.982 0 011.578 2.891c.385 1.901-.01 3.615-1.183 5.14l-.182.22a6.063 6.063 0 01-2.934 1.851.162.162 0 00-.108.102c-.255.736-.511 1.364-.987 1.992-1.199 1.582-2.962 2.462-4.948 2.451-1.583-.008-2.986-.587-4.21-1.736a.145.145 0 00-.14-.032c-.518.167-1.04.191-1.604.185a5.924 5.924 0 01-2.595-.622 6.058 6.058 0 01-2.146-1.781c-.203-.269-.404-.522-.551-.821a7.74 7.74 0 01-.495-1.283 6.11 6.11 0 01-.017-3.064.166.166 0 00.008-.074.115.115 0 00-.037-.064 5.958 5.958 0 01-1.38-2.202 5.196 5.196 0 01-.333-1.589 6.915 6.915 0 01.188-2.132c.45-1.484 1.309-2.648 2.577-3.493.282-.188.55-.334.802-.438.286-.12.573-.22.861-.304a.129.129 0 00.087-.087A6.016 6.016 0 015.635 2.31C6.315 1.464 7.132.846 8.086.457zm-.804 7.85a.848.848 0 00-1.473.842l1.694 2.965-1.688 2.848a.849.849 0 001.46.864l1.94-3.272a.849.849 0 00.007-.854l-1.94-3.393zm5.446 6.24a.849.849 0 000 1.695h4.848a.849.849 0 000-1.696h-4.848z",
    "Grok Build":
      "M9.27 15.29l7.978-5.897c.391-.29.95-.177 1.137.272.98 2.369.542 5.215-1.41 7.169-1.951 1.954-4.667 2.382-7.149 1.406l-2.711 1.257c3.889 2.661 8.611 2.003 11.562-.953 2.341-2.344 3.066-5.539 2.388-8.42l.006.007c-.983-4.232.242-5.924 2.75-9.383.06-.082.12-.164.179-.248l-3.301 3.305v-.01L9.267 15.292M7.623 16.723c-2.792-2.67-2.31-6.801.071-9.184 1.761-1.763 4.647-2.483 7.166-1.425l2.705-1.25a7.808 7.808 0 00-1.829-1A8.975 8.975 0 005.984 5.83c-2.533 2.536-3.33 6.436-1.962 9.764 1.022 2.487-.653 4.246-2.34 6.022-.599.63-1.199 1.259-1.682 1.925l7.62-6.815",
    Antigravity:
      "M21.751 22.607c1.34 1.005 3.35.335 1.508-1.508C17.73 15.74 18.904 1 12.037 1 5.17 1 6.342 15.74.815 21.1c-2.01 2.009.167 2.511 1.507 1.506 5.192-3.517 4.857-9.714 9.715-9.714 4.857 0 4.522 6.197 9.714 9.715z",
  };
  const DAY = 86400,
    MAX_AGE = 300; // The collector polls this often, in seconds.
  const $ = (s) => document.querySelector(s),
    esc = (s) =>
      String(s)
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
        .replaceAll('"', "&quot;");
  const native = window.webkit?.messageHandlers?.quota;
  const load = (k, d) => {
      try {
        return JSON.parse(localStorage.getItem(k)) ?? d;
      } catch {
        return d;
      }
    },
    save = (k, v) => {
      try {
        localStorage.setItem(k, JSON.stringify(v));
      } catch {
        // Offline copies are optional. The page still has the data in memory.
      }
    };
  const hosts = load("hosts", []),
    alerts = load("alerts", {}),
    cache = {}, // Last snapshot per device address.
    problems = {}, // "offline" or "denied" per device address.
    sources = {}, // Runs per device address, before merging.
    series = new Map(), // Chart points per window and range.
    charts = new Map(); // Drawn charts, for hover.
  // Older versions also cached full history here, which could exceed the storage limit.
  for (const [url, c] of Object.entries(load("cache", {})))
    if (c?.snapshot) cache[url] = { snapshot: c.snapshot };
  let runs = load("runs", null),
    all = [],
    refreshed = 0,
    runsAt = 0,
    busy = false,
    shown = "";

  const now = () => Math.floor(Date.now() / 1000),
    plural = (n, word) =>
      n.toLocaleString() + " " + word + (n === 1 ? "" : "s"),
    providers = (rows) => [...new Set(rows.map((r) => r.provider))],
    names = (rows) => new Intl.ListFormat("en").format(providers(rows));
  function clock(t) {
    const d = new Date(t * 1000),
      opts = { hour: "numeric", minute: "2-digit" };
    if (d.toDateString() !== new Date().toDateString())
      Object.assign(
        opts,
        Math.abs(t - now()) < 6 * DAY
          ? { weekday: "short" }
          : { month: "short", day: "numeric" },
      );
    return d.toLocaleString([], opts);
  }
  function span(seconds) {
    const m = Math.max(1, Math.ceil(seconds / 60));
    return m >= 1440
      ? Math.floor(m / 1440) + "d " + Math.floor((m % 1440) / 60) + "h"
      : m >= 60
        ? Math.floor(m / 60) + "h " + (m % 60) + "m"
        : m + "m";
  }
  const percent = (n) => (n > 0 && n < 1 ? 1 : Math.round(n)) + "%";
  const plain = (pool) => ["codex", "default", "*"].includes(pool);
  const label = (w) =>
    ({ 300: "5-hour", 1440: "Daily", 10080: "Weekly" })[w.minutes] || w.label;
  const passed = (w) => w.reset && w.reset <= now();
  const icon = (path, cls) =>
    `<svg class="${cls}" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="${path}"/></svg>`;
  const logo = (provider) =>
    LOGOS[provider]
      ? `<svg class="logo" viewBox="0 0 24 24" aria-hidden="true"><path fill-rule="evenodd" d="${LOGOS[provider]}"/></svg>`
      : '<span class="logo"></span>';

  // The page, tool, range and day live in the URL hash.
  function route() {
    const [page, query] = location.hash.slice(1).split("?");
    return {
      ...Object.fromEntries(new URLSearchParams(query)),
      page: !hosts.length
        ? "devices"
        : ["activity", "devices"].includes(page)
          ? page
          : "quotas",
    };
  }
  function hash({ page, ...params }) {
    const query = new URLSearchParams(
      Object.entries(params).filter(([, v]) => v),
    ).toString();
    return "#" + page + (query ? "?" + query : "");
  }
  const link = (at) => esc(hash(at));
  const ranges = (items) =>
    `<div class="choices" role="group" aria-label="Range">${items
      .map(
        ([text, at, on]) =>
          `<a href="${link(at)}"${on ? ' aria-current="true"' : ""}>${text}</a>`,
      )
      .join("")}</div>`;

  function sample(path) {
    const [name, query] = path.split("?"),
      t = now(),
      next = (length) => t - (t % length) + length;
    const row = (provider, short, weekly) => ({
      provider,
      account: "sample",
      observed: t,
      status: "ok",
      windows: [
        { id: "short", minutes: 300, left: short, reset: next(18000) },
        { id: "weekly", minutes: 10080, left: weekly, reset: next(7 * DAY) },
      ]
        .filter((w) => w.left != null)
        .map((w) => ({ ...w, pool: "default", label: w.id })),
    });
    const data = {
      snapshot: () => [
        row("Claude", 76, 70),
        row("Codex", 0, 46),
        row("Grok Build", null, 18),
      ],
      runs: () =>
        [
          ["Claude", "Opus"],
          ["Codex", "gpt-5-codex"],
        ].map(([provider, model], i) => ({
          provider,
          account: "sample",
          model,
          runs: Array.from({ length: 150 }, (_, n) => [
            Math.floor((t - n * (41000 + i * 9000)) / 900),
            1 + ((n * 7) % 5),
          ]).flat(),
        })),
      series: () => {
        const step = +new URLSearchParams(query).get("days") * 1200;
        return Array.from({ length: 72 }, (_, n) => {
          const at = t - (71 - n) * step,
            reset = at - (at % (2 * DAY)) + 2 * DAY;
          return [at, Math.round(((reset - at) / (2 * DAY)) * 100), reset];
        });
      },
    }[name]();
    return { schema: 1, host: "Sample device", time: t, data };
  }
  async function get(h, path) {
    if (h.url === "sample") return sample(path);
    const res = await fetch(h.url + "/api/v1/" + path, {
      headers: { Authorization: "Bearer " + h.token },
      redirect: "error",
      signal: AbortSignal.timeout(10000),
    });
    if (!res.ok) throw Object.assign(Error(), { status: res.status });
    const body = await res.json();
    if (body.schema !== 1 || !Array.isArray(body.data)) throw Error();
    return body;
  }
  const problem = (e) => (e.status === 401 ? "denied" : "offline");
  const hostName = (h) =>
    cache[h.url]?.snapshot.host || h.url || "This computer";

  function collect() {
    const rows = hosts.flatMap((h) =>
      (cache[h.url]?.snapshot.data || []).map((r) => ({
        ...r,
        status: problems[h.url] ? "offline" : r.status,
      })),
    );
    all = mergeBuckets(rows).map((r) => evaluate(r, now()));
  }
  const reminder = (r, w) => ({
    id: w.key,
    time: w.reset,
    title: `${r.provider} ${plain(w.pool) ? "" : w.pool + " "}${label(w)} (${r.account})`,
  });
  // Keep the native app's reminders pointing at each window's next reset.
  function reconcile() {
    if (!native) return;
    const pending = [];
    for (const r of all)
      for (const w of r.windows) {
        const old = alerts[w.key];
        if (!old) continue;
        if (w.reset > now() && w.state !== "unknown") {
          if (old.time <= now())
            pending.push({
              ...old,
              confirmed: w.observed >= old.time && w.left > 0,
            });
          alerts[w.key] = reminder(r, w);
        }
        pending.push(alerts[w.key]);
      }
    save("alerts", alerts);
    native.postMessage(JSON.stringify(pending));
  }

  async function refresh() {
    if (busy) return;
    busy = true;
    $("#refresh").disabled = true;
    await Promise.all(
      hosts.map(async (h) => {
        try {
          const snapshot = await get(h, "snapshot");
          if (!hosts.includes(h)) return;
          cache[h.url] = { snapshot };
          delete problems[h.url];
        } catch (e) {
          if (hosts.includes(h)) problems[h.url] = problem(e);
        }
      }),
    );
    busy = false;
    $("#refresh").disabled = false;
    refreshed = now();
    save("cache", cache);
    collect();
    reconcile();
    render();
    loadPage();
  }
  // Fetch only what the open page needs.
  function loadPage() {
    const at = route();
    if (at.page === "activity") loadRuns();
    if (at.page === "quotas" && at.tool) loadSeries(at);
  }
  async function loadRuns() {
    if (now() - runsAt < MAX_AGE) return;
    runsAt = now();
    await Promise.all(
      hosts.map(async (h) => {
        const events = async () => ({ events: (await get(h, "activity")).data });
        const totals = async () => ({ runs: (await get(h, "runs")).data });
        try {
          // Two devices can report the same run, and only full events carry the ID to match them.
          const source = await (hosts.length > 1 ? events() : totals()).catch(
            (e) => {
              if (e.status !== 404) throw e;
              return events(); // Collector older than v0.1.6.
            },
          );
          if (hosts.includes(h)) sources[h.url] = source;
        } catch {
          // Keep what this device sent before.
        }
      }),
    );
    if (Object.keys(sources).length) {
      runs = mergeRuns();
      save("runs", runs);
    } else runsAt = 0;
    render();
  }
  function mergeRuns() {
    const groups = new Map(),
      seen = new Set();
    const add = ({ provider, account, model = "" }, slot, n) => {
      const k = key(provider, account, model);
      if (!groups.has(k))
        groups.set(k, { provider, account, model, slots: new Map() });
      const { slots } = groups.get(k);
      slots.set(slot, (slots.get(slot) || 0) + n);
    };
    for (const s of Object.values(sources)) {
      for (const r of s.runs || [])
        for (let i = 0; i < r.runs.length; i += 2)
          add(r, +r.runs[i], +r.runs[i + 1]);
      for (const e of s.events || []) {
        const id = key(e.provider, e.account, e.id);
        if (!seen.has(id)) add(e, Math.floor(e.time / 900), 1);
        seen.add(id);
      }
    }
    return [...groups.values()].map(({ slots, ...group }) => ({
      ...group,
      runs: [...slots].flat(),
    }));
  }
  const seriesKey = (w, days) => key(w.key, days);
  async function loadSeries(at) {
    const line = lines().find((l) => l.key === at.tool),
      days = at.range === "day" ? 1 : 7;
    if (!line) return;
    const { r } = line,
      from = hosts.filter((h) =>
        cache[h.url]?.snapshot.data.some((x) => account(x) === account(r)),
      );
    await Promise.all(
      line.windows.map(async (w) => {
        const k = seriesKey(w, days),
          old = series.get(k);
        if (old && now() - old.at < MAX_AGE) return;
        const query = new URLSearchParams({
          provider: r.provider,
          account: r.account,
          pool: w.pool,
          bucket: w.id,
          days,
        });
        let error = "";
        const parts = await Promise.all(
          from.map((h) =>
            get(h, "series?" + query).then(
              (x) => x.data,
              (e) => {
                error =
                  e.status === 404
                    ? `Update QuotaBar on ${hostName(h)} to see its history`
                    : `Can't load history from ${hostName(h)}`;
                return [];
              },
            ),
          ),
        );
        const points = parts.flat().sort((a, b) => a[0] - b[0]);
        if (error && !points.length && old?.points.length) return;
        series.set(k, { at: error ? 0 : now(), points, error });
      }),
    );
    render();
  }

  // One line per tool, or per model pool when a tool reports several.
  function lines() {
    return all.flatMap((r) => {
      const pools = [...new Set(r.windows.map((w) => w.pool))];
      if (!pools.length) return { r, windows: [], name: "", key: "" };
      return pools.map((pool, i) => ({
        r,
        windows: r.windows.filter((w) => w.pool === pool),
        name: pools.length > 1 && !plain(pool) ? pool : "",
        repeat: i > 0,
        key: key(r.provider, r.account, pool),
      }));
    });
  }
  function headline() {
    const out = all.filter((r) => r.state === "waiting"),
      ready = all.filter((r) => r.state === "ready"),
      be = (rows) => (providers(rows).length > 1 ? " are " : " is ");
    if (out.length) {
      const next = out
          .filter((r) => isFinite(r.at))
          .sort((a, b) => a.at - b.at)[0],
        many = providers(out).length > 1,
        who = many && out.length === all.length ? "All tools" : names(out);
      if (!next) return who + be(out) + "out";
      return many
        ? `${who} are out. ${next.provider} is back at ${clock(next.at)}.`
        : `${who} is out until ${clock(next.at)}`;
    }
    if (!ready.length) return "No recent data";
    return ready.length === all.length && providers(ready).length > 1
      ? "All tools are ready"
      : names(ready) + be(ready) + "ready";
  }
  const troubles = () =>
    hosts
      .filter((h) => problems[h.url])
      .map(
        (h) =>
          `<p class="note">${esc(hostName(h))} ${problems[h.url] === "denied" ? 'rejected its token. <a href="#devices">Open Devices</a>' : "is offline"}</p>`,
      )
      .join("");
  function note(r) {
    if (r.status === "unsupported") return "Not supported";
    if (r.status === "error") return "Last check failed";
    if (!r.observed)
      return r.provider === "Claude"
        ? "Shows after your next Claude Code session"
        : "No data yet";
    const age = now() - r.observed;
    return age > 660 ? `Updated ${span(age)} ago` : "";
  }
  function cell(w) {
    const level =
      passed(w) || w.state === "unknown"
        ? "old"
        : w.left <= 0
          ? "out"
          : w.left <= 20
            ? "low"
            : "";
    return `<span class="cell ${level}"><span class="label">${esc(label(w))} left</span><strong>${passed(w) ? "–" : percent(w.left)}</strong><span class="bar"><i style="width:${passed(w) ? 0 : +w.left}%"></i></span><small${w.reset ? ` title="${esc(clock(w.reset))}"` : ""}>${passed(w) ? "Reset since last update" : w.reset ? "Resets in " + span(w.reset - now()) : ""}</small></span>`;
  }
  function quotas() {
    if (!all.length)
      return refreshed
        ? `<h1>No quotas yet</h1>${troubles()}`
        : `<h1 class="skeleton">Loading</h1><div class="table">${'<div class="row"></div>'.repeat(4)}</div>`;
    const list = lines(),
      order = { "5-hour": 300, Daily: 1440, Weekly: 10080 },
      minutes = (c) => order[c] || Infinity;
    for (const w of list.flatMap((l) => l.windows))
      if (w.minutes) order[label(w)] = w.minutes;
    const columns = [
      ...new Set(list.flatMap((l) => l.windows.map(label))),
    ].sort((a, b) => (minutes(a) < minutes(b) ? -1 : 1));
    const several = (r) =>
      all.filter((x) => x.provider === r.provider).length > 1;
    const rows = list.map((l) => {
      const { r } = l,
        details = l.repeat
          ? [l.name]
          : [several(r) ? r.account : "", l.name, note(r)];
      const inner = `<span class="tool">${l.repeat ? '<span class="logo"></span>' : logo(r.provider)}<span>${l.repeat ? "" : `<b>${esc(r.provider)}</b>`}${details
        .filter(Boolean)
        .map((s) => `<small>${esc(s)}</small>`)
        .join("")}</span></span>${columns
        .map((c) => {
          const cells = l.windows.filter((w) => label(w) === c);
          return `<span>${cells.map(cell).join("")}</span>`;
        })
        .join("")}`;
      return l.key
        ? `<a class="row" href="${link({ page: "quotas", tool: l.key })}">${inner}${icon("m9 5 7 7-7 7", "chevron")}</a>`
        : `<div class="row">${inner}</div>`;
    });
    return `<h1>${esc(headline())}</h1>${troubles()}<div class="table" style="--columns:${columns.length || 1}"><div class="head" aria-hidden="true"><span></span>${columns.map((c) => `<span>${esc(c)} left</span>`).join("")}</div>${rows.join("")}</div>`;
  }

  function readout(w) {
    if (passed(w)) return "Reset since last update";
    return `${percent(w.left)} left${w.reset ? ", resets in " + span(w.reset - now()) : ""}`;
  }
  function chart(id, w, data, days, width) {
    const height = 170,
      left = 44,
      bottom = 26,
      top = 8,
      end = now(),
      start = end - days * DAY,
      x = (t) => left + ((t - start) / (end - start)) * (width - left - 4),
      y = (n) => top + (1 - n / 100) * (height - top - bottom),
      points = (data?.points || []).filter((p) => p[0] >= start),
      gap = days === 1 ? 1800 : 7200,
      parts = [];
    for (const p of points) {
      const part = parts.at(-1);
      if (part && p[0] - part.at(-1)[0] <= gap) part.push(p);
      else parts.push([p]);
    }
    let ticks = "";
    const tick = new Date(start * 1000);
    tick.setHours(0, 0, 0, 0);
    while (tick / 1000 < end) {
      const at = x(tick / 1000);
      if (at > left + 20 && at < width - 24)
        ticks += `<text x="${at.toFixed(1)}" y="${height - 6}" text-anchor="middle">${tick.toLocaleString([], days === 1 ? { hour: "numeric" } : { weekday: "short" })}</text>`;
      if (days === 1) tick.setHours(tick.getHours() + 6);
      else tick.setDate(tick.getDate() + 1);
    }
    const grid = [0, 50, 100]
      .map(
        (n) =>
          `<line x1="${left}" x2="${width}" y1="${y(n)}" y2="${y(n)}"/><text x="${left - 8}" y="${y(n) + 4}" text-anchor="end">${n}%</text>`,
      )
      .join("");
    const marks = parts
      .map((part) =>
        part.length > 1
          ? `<polyline points="${part.map((p) => x(p[0]).toFixed(1) + "," + y(p[1]).toFixed(1)).join(" ")}"/>`
          : `<rect x="${(x(part[0][0]) - 3).toFixed(1)}" y="${(y(part[0][1]) - 3).toFixed(1)}" width="6" height="6"/>`,
      )
      .join("");
    charts.set(id, { points, x, y, rest: readout(w) });
    return `<svg class="chart" id="${id}" width="${width}" height="${height}" role="img" aria-label="${esc(label(w))} quota left over the last ${days === 1 ? "24 hours" : "7 days"}">${grid}${ticks}${marks}<g class="cursor" visibility="hidden"><line y1="${top}" y2="${y(0)}"/><rect width="8" height="8"/></g></svg>`;
  }
  function tool(l, at) {
    const day = at.range === "day",
      days = day ? 1 : 7,
      view = $("#view"),
      width = view.clientWidth - 2 * parseFloat(getComputedStyle(view).paddingLeft);
    charts.clear();
    const sections = l.windows.map((w, i) => {
      const data = series.get(seriesKey(w, days)),
        empty =
          data && !data.points.length
            ? `<p>${esc(data.error || "No history in this range")}</p>`
            : "",
        alert =
          native && (w.reset > now() || alerts[w.key])
            ? `<label class="check"><input type="checkbox" data-alert="${esc(w.key)}"${alerts[w.key] ? " checked" : ""}>Notify me when it resets</label>`
            : "";
      return `<section><div class="title"><h2>${esc(label(w))}</h2><p id="read-${i}">${readout(w)}</p></div><div class="plot">${chart("chart-" + i, w, data, days, width)}${empty}</div>${alert}</section>`;
    });
    return `<a class="back" href="#quotas">${icon("m15 5-7 7 7 7", "")}Quotas</a><div class="title"><h1>${logo(l.r.provider)}${esc(l.r.provider + (l.name ? " " + l.name : ""))}</h1>${ranges(
      [
        ["24 hours", { ...at, range: "day" }, day],
        ["7 days", { ...at, range: "" }, !day],
      ],
    )}</div>${sections.join("")}`;
  }

  const local = (d) =>
    [d.getFullYear(), d.getMonth() + 1, d.getDate()]
      .map((n) => String(n).padStart(2, "0"))
      .join("-");
  const monthDay = (d) =>
    d.toLocaleDateString([], { month: "short", day: "numeric" });
  function activity(at) {
    const year = at.range === "year",
      weeks = year ? 53 : 12,
      today = new Date(),
      first = new Date(
        today.getFullYear(),
        today.getMonth(),
        today.getDate() - today.getDay() - (weeks - 1) * 7,
      ),
      byDay = {},
      hours = Array(24).fill(0),
      models = new Map(),
      tools = new Map((runs || []).map((r) => [account(r), r]));
    let total = 0;
    for (const r of runs || []) {
      if (at.tool && at.tool !== account(r)) continue;
      const m = key(r.provider, r.model);
      for (let i = 0; i < r.runs.length; i += 2) {
        const d = new Date(r.runs[i] * 900000),
          n = r.runs[i + 1];
        if (d < first) continue;
        const k = local(d);
        total += n;
        byDay[k] = (byDay[k] || 0) + n;
        if (at.day && at.day !== k) continue;
        hours[d.getHours()] += n;
        if (r.model)
          models.set(m, { ...r, count: (models.get(m)?.count || 0) + n });
      }
    }
    if (runs && !total && !at.tool)
      return `<h1>No runs yet</h1><p class="note">See when you use each tool and which models you use most. Run <code>quotabar setup</code> to start recording.</p>`;

    const option = ([k, r]) => {
      const several =
        [...tools.values()].filter((x) => x.provider === r.provider).length > 1;
      return `<option value="${esc(k)}"${at.tool === k ? " selected" : ""}>${esc(r.provider + (several ? ` (${r.account})` : ""))}</option>`;
    };
    const filter =
      tools.size > 1
        ? `<select id="tool" aria-label="Tool"><option value="">All tools</option>${[...tools].map(option).join("")}</select>`
        : "";
    // Compare with a busy day rather than the busiest, so one outlier does not fade the rest.
    const counts = Object.values(byDay).sort((a, b) => a - b),
      high = counts[Math.floor(counts.length * 0.95)] || 1;
    let cells = "",
      months = "",
      month = -1;
    for (let i = 0; i < weeks * 7; i++) {
      const d = new Date(first);
      d.setDate(d.getDate() + i);
      if (d > today) break;
      if (i % 7 === 0 && d.getMonth() !== month) {
        // A month that is nearly over in the first column has no room for its name.
        if (i || d.getDate() < 15)
          months += `<span style="grid-column:${i / 7 + 1}">${d.toLocaleString([], { month: "short" })}</span>`;
        month = d.getMonth();
      }
      const k = local(d),
        n = byDay[k] || 0,
        on = at.day === k,
        text = `${plural(n, "run")} on ${monthDay(d)}`;
      cells += `<a href="${link({ ...at, day: on ? "" : k })}" class="l${n && Math.min(4, Math.ceil((4 * n) / high))}"${on ? ' aria-current="true"' : ""} title="${text}" aria-label="${text}"></a>`;
    }
    const most = Math.max(1, ...hours),
      hour = (h) =>
        new Date(2000, 0, 1, h).toLocaleString([], { hour: "numeric" }),
      ranked = [...models.values()].sort(
        (a, b) => b.count - a.count || a.model.localeCompare(b.model),
      ),
      visible = at.models ? ranked : ranked.slice(0, 6),
      on = at.day ? " on " + monthDay(new Date(at.day + "T00:00")) : "";
    const byModel = ranked.length
      ? `<section><h2>By model${esc(on)}</h2><ul class="models">${visible.map((m) => `<li>${logo(m.provider)}<span>${esc(m.model)}</span><span>${plural(m.count, "run")}</span></li>`).join("")}</ul>${ranked.length > visible.length ? `<a href="${link({ ...at, models: "all" })}">Show ${ranked.length - visible.length} more</a>` : ""}</section>`
      : "";
    return `<div class="title"><h1>${runs ? `${plural(total, "run")} in the last ${year ? "year" : "12 weeks"}` : "Loading runs"}</h1><div class="controls">${filter}${ranges(
      [
        ["12 weeks", { ...at, range: "" }, !year],
        ["1 year", { ...at, range: "year" }, year],
      ],
    )}</div></div><div class="activity${year ? " year" : ""}"><section class="days"><div class="months">${months}</div><div class="cells">${cells}</div></section><section class="hours"><div class="title"><h2>By hour${esc(on)}</h2>${at.day ? `<a href="${link({ ...at, day: "" })}">Show all days</a>` : ""}</div><div class="bars">${hours
      .map(
        (n, h) =>
          `<span title="${plural(n, "run")} at ${hour(h)}"><i style="height:${(n / most) * 100}%"></i></span>`,
      )
      .join("")}</div><div class="axis">${[0, 6, 12, 18].map((h) => `<small>${hour(h)}</small>`).join("")}</div></section></div>${byModel}`;
  }

  function devices() {
    const list = hosts.map((h, i) => {
      const state = {
        denied: "Token rejected. Remove this device and add it again.",
        offline: "Offline",
      }[problems[h.url]];
      const where =
        h.url === "sample" ? "Sample data" : h.url || "This computer";
      return `<li><span><b>${esc(hostName(h))}</b>${where === hostName(h) ? "" : `<small>${esc(where)}</small>`}${state ? `<small class="error">${state}</small>` : ""}</span><button data-remove="${i}" aria-label="Remove ${esc(hostName(h))}">Remove</button></li>`;
    });
    const here = !native && !hosts.some((h) => h.url === "");
    return `${hosts.length ? `<h1>Devices</h1><ul class="devices">${list.join("")}</ul>` : ""}<form novalidate>${hosts.length ? "<h2>Add a device</h2>" : "<h1>Connect to QuotaBar</h1>"}<label for="url">Address</label><input type="url" id="url" autocomplete="off" placeholder="https://device.tailnet.ts.net" value="${here ? esc(location.origin) : ""}"><label for="token">Token from <code>quotabar token</code></label><input type="password" id="token" autocomplete="off"><p class="error" id="error" role="alert"></p><button type="submit" class="primary">Add device</button>${!hosts.length && native ? '<button type="button" id="sample">Explore sample data</button>' : ""}</form>`;
  }

  function render() {
    const at = route(),
      pages = { quotas: "Quotas", activity: "Activity", devices: "Devices" };
    $("nav").innerHTML = hosts.length
      ? Object.entries(pages)
          .map(
            ([page, text]) =>
              `<a href="#${page}"${at.page === page ? ' aria-current="page"' : ""}>${text}</a>`,
          )
          .join("")
      : "";
    $("#refresh").hidden = !hosts.length;
    const line = at.tool && lines().find((l) => l.key === at.tool);
    const html =
      at.page === "devices"
        ? devices()
        : at.page === "activity"
          ? activity(at)
          : line
            ? tool(line, at)
            : quotas();
    if (html === shown) return;
    shown = html;
    // Keep the focused control and anything typed across a refresh.
    const view = $("#view"),
      active = view.contains(document.activeElement) && document.activeElement,
      focus = active && (active.id || active.getAttribute("href")),
      typed = [...view.querySelectorAll("input[id]")].map((i) => [
        i.id,
        i.value,
      ]),
      scroll = view.querySelector(".year .days")?.scrollLeft;
    view.innerHTML = html;
    for (const [id, value] of typed) {
      const input = document.getElementById(id);
      if (input) input.value = value;
    }
    const days = view.querySelector(".days");
    if (days) days.scrollLeft = scroll ?? days.scrollWidth;
    if (focus)
      [...view.querySelectorAll("a,input,select,button")]
        .find((e) => e.id === focus || e.getAttribute("href") === focus)
        ?.focus({ preventScroll: true });
  }

  document.addEventListener("click", (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    if (b.id === "refresh") {
      runsAt = 0;
      for (const s of series.values()) s.at = 0;
      refresh();
    } else if (b.id === "sample") {
      hosts.push({ url: "sample" });
      save("hosts", hosts);
      location.hash = "quotas";
      refresh();
    } else if (b.dataset.remove) {
      const [h] = hosts.splice(+b.dataset.remove, 1);
      for (const map of [cache, problems, sources]) delete map[h.url];
      runs = Object.keys(sources).length ? mergeRuns() : null;
      runsAt = 0;
      save("hosts", hosts);
      save("cache", cache);
      save("runs", runs);
      collect();
      const keys = new Set(all.flatMap((r) => r.windows.map((w) => w.key)));
      for (const id of Object.keys(alerts))
        if (!keys.has(id)) delete alerts[id];
      reconcile();
      render();
    }
  });
  document.addEventListener("change", (e) => {
    const id = e.target.dataset.alert;
    if (id) {
      const r = all.find((r) => r.windows.some((w) => w.key === id));
      if (e.target.checked)
        alerts[id] = reminder(
          r,
          r.windows.find((w) => w.key === id),
        );
      else delete alerts[id];
      reconcile();
      render();
    } else if (e.target.id === "tool")
      location.hash = hash({ ...route(), tool: e.target.value });
  });
  document.addEventListener("submit", async (e) => {
    e.preventDefault();
    const fail = (text) => {
        const error = $("#error");
        if (error) error.textContent = text;
      },
      button = e.target.querySelector(".primary");
    let url = $("#url").value.trim().replace(/\/+$/, "");
    if (!native && url === location.origin) url = "";
    else if (!/^https:\/\/[a-z0-9.-]+\.ts\.net$/i.test(url))
      return fail("Enter an address like https://device.tailnet.ts.net");
    if (hosts.some((h) => h.url === url))
      return fail("This device is already added");
    const token = $("#token").value.trim();
    if (!token) return fail("Enter a token");
    fail("");
    button.disabled = true;
    const h = { url, token };
    try {
      const snapshot = await get(h, "snapshot");
      if (hosts.some((x) => x.url === url)) return;
      cache[url] = { snapshot };
    } catch (error) {
      return fail(
        problem(error) === "denied"
          ? "Token rejected"
          : url && !native
            ? `Can't reach this address. Check that it is online and has ${location.origin} under origins in its config.json.`
            : "Can't reach this address",
      );
    } finally {
      button.disabled = false;
    }
    const example = hosts.findIndex((x) => x.url === "sample");
    if (example >= 0) {
      hosts.splice(example, 1);
      for (const map of [cache, sources]) delete map.sample;
      runs = null;
    }
    hosts.push(h);
    save("hosts", hosts);
    runsAt = 0;
    collect();
    location.hash = "quotas";
    render();
    refresh();
  });

  function hover(e) {
    const svg = e.target.closest?.(".chart"),
      c = svg && charts.get(svg.id);
    for (const [id, other] of charts) {
      const read = $("#" + id.replace("chart", "read"));
      if (other === c || !read) continue;
      $(`#${id} .cursor`).setAttribute("visibility", "hidden");
      read.textContent = other.rest;
    }
    if (!c?.points.length) return;
    const at = e.clientX - svg.getBoundingClientRect().left,
      p = c.points.reduce((a, b) =>
        Math.abs(c.x(b[0]) - at) < Math.abs(c.x(a[0]) - at) ? b : a,
      ),
      [line, mark] = svg.querySelector(".cursor").children,
      x = c.x(p[0]);
    line.parentNode.setAttribute("visibility", "visible");
    line.setAttribute("x1", x);
    line.setAttribute("x2", x);
    mark.setAttribute("x", x - 4);
    mark.setAttribute("y", c.y(p[1]) - 4);
    $("#" + svg.id.replace("chart", "read")).textContent =
      `${percent(p[1])} left at ${clock(p[0])}`;
  }
  document.addEventListener("pointermove", hover);
  document.addEventListener("pointerdown", hover);

  addEventListener("hashchange", () => {
    render();
    loadPage();
  });
  addEventListener("resize", render);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden && now() - refreshed > 60) refresh();
  });
  setInterval(() => {
    if (document.hidden) return;
    collect();
    render();
  }, 30000);
  setInterval(() => {
    // The native app refreshes in the background too, to move its reminders.
    if (native || !document.hidden) refresh();
  }, MAX_AGE * 1000);
  collect();
  render();
  refresh();
  if (!native && "serviceWorker" in navigator)
    navigator.serviceWorker.register("/sw.js");
}
