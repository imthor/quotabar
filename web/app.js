"use strict";
{
  const $ = (s) => document.querySelector(s),
    esc = (s) =>
      String(s)
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
        .replaceAll('"', "&quot;");
  const native = window.Quota || window.webkit?.messageHandlers?.quota;
  const load = (k, d) =>
      JSON.parse(localStorage.getItem(k) || JSON.stringify(d)),
    save = (k, v) => localStorage.setItem(k, JSON.stringify(v));
  let hosts = load("hosts", []),
    cache = load("cache", {}),
    alerts = load("alerts", {}),
    online = new Set(),
    tab = hosts.length ? 0 : 3,
    filter = "",
    device = "",
    detail = "",
    year = false,
    day = "",
    used = false,
    week = true,
    busy = false,
    all = [],
    windows = [],
    events = [],
    history = [];
  const now = () => Math.floor(Date.now() / 1000),
    date = (t) => new Date(t * 1000),
    stamp = (t) =>
      date(t).toLocaleString([], {
        month: "short",
        day: "numeric",
        hour: "numeric",
        minute: "2-digit",
      });
  function countdown(t) {
    let m = Math.ceil((t - now()) / 60);
    if (m <= 0) return "Due · unverified";
    return m >= 1440
      ? Math.floor(m / 1440) + "d " + Math.floor((m % 1440) / 60) + "h"
      : m >= 60
        ? Math.floor(m / 60) + "h " + (m % 60) + "m"
        : m + "m";
  }
  const pct = (n) => Number(n.toFixed(2)) + "%";
  const name = (w) =>
    w.provider +
    " · " +
    (["codex", "default", "*"].includes(w.pool) ? "" : w.pool + " · ") +
    w.label;
  const display = (s) =>
    ({ waiting: "Waiting", ready: "Ready", unknown: "Unknown" })[s];
  function sample(h, route) {
    const t = h.start;
    const rows = ["Codex", "Antigravity", "Grok Build"].map((provider, i) => ({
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
                left: 0,
                label: "5-hour",
                reset: t + 2520,
              },
            ]),
        {
          id: "week",
          pool: "default",
          left: [0, 46, 18][i],
          label: "Weekly",
          reset: t + 187200 + i * 36000,
        },
      ],
    }));
    const data =
      route === "activity"
        ? Array.from({ length: 360 }, (_, id) => ({
            id,
            time: t - id * 19711,
            provider: rows[id % 3].provider,
            account: "Demo",
          }))
        : rows;
    return { schema: 1, demo: "partial", host: "Sample device", time: t, data };
  }
  function reconcile() {
    if (!native) return;
    const pending = [];
    for (const w of windows) {
      if (!alerts[w.key]) continue;
      const old = alerts[w.key];
      if (w.reset > now() && w.state !== "unknown") {
        if (old.time <= now())
          pending.push({
            ...old,
            confirmed: w.observed >= old.time && w.left > 0,
          });
        alerts[w.key] = {
          id: w.key,
          time: w.reset,
          title: name(w) + " · " + w.account,
        };
      }
      pending.push(alerts[w.key]);
    }
    save("alerts", alerts);
    const payload = JSON.stringify(pending);
    if (window.Quota) {
      Quota.sync(payload);
      Quota.widget(
        JSON.stringify(
          all.map((r) => ({
            title: r.provider + " · " + display(r.state),
            time:
              r.windows
                .map((w) => w.reset)
                .filter((t) => t > now())
                .sort((a, b) => a - b)[0] || 0,
          })),
        ),
      );
    } else native.postMessage(payload);
  }
  function collect() {
    const list = hosts.flatMap((h) => {
      const c = cache[h.url];
      return c
        ? c.snapshot.data.map((r) => ({
            ...r,
            url: h.url,
            host: c.snapshot.host,
            status: online.has(h.url) ? r.status : "offline",
          }))
        : [
            {
              provider: "Unreachable device",
              account: h.url,
              host: h.url,
              url: h.url,
              observed: 0,
              status: "offline",
              windows: [],
            },
          ];
    });
    all = mergeBuckets(list).map((r) => evaluate(r, now()));
    windows = all
      .flatMap((r) =>
        r.windows.map((w) => ({
          ...w,
          provider: r.provider,
          account: r.account,
          observed: w.observed ?? r.observed,
        })),
      )
      .sort((a, b) => (a.reset || Infinity) - (b.reset || Infinity));
    events = [
      ...new Map(
        hosts.flatMap((h) =>
          (cache[h.url]?.activity?.data || []).map((e) => [
            key(account(e), e.id),
            { ...e, url: h.url, host: cache[h.url].snapshot.host },
          ]),
        ),
      ).values(),
    ];
    history = hosts.flatMap((h) => cache[h.url]?.history?.data || []);
  }
  async function refresh() {
    if (busy) return;
    busy = true;
    await Promise.all(
      hosts.map(async (h) => {
        const get = async (route) => {
          if (h.url === "sample") return sample(h, route);
          const res = await fetch(h.url + "/api/v1/" + route, {
            headers: { Authorization: "Bearer " + h.token },
            redirect: "error",
            signal: AbortSignal.timeout(10000),
          });
          if (!res.ok) throw Error();
          const x = await res.json();
          if (x.schema !== 1 || !Array.isArray(x.data)) throw Error();
          return x;
        };
        try {
          const snapshot = await get("snapshot");
          if (!hosts.includes(h)) return;
          cache[h.url] = { ...cache[h.url], snapshot };
          if (snapshot.demo === "offline") online.delete(h.url);
          else online.add(h.url);
          const c = cache[h.url];
          await Promise.all(
            ["history", "activity"].map(async (k) => {
              try {
                c[k] = await get(k);
              } catch {
                delete c[k];
              }
            }),
          );
        } catch {
          online.delete(h.url);
        }
      }),
    );
    busy = false;
    try {
      save("cache", cache);
    } catch {
      $("#status").textContent = "Cache full";
    }
    collect();
    reconcile();
    render();
  }
  function card(r) {
    return `<article><span class="chip ${r.state}">● ${display(r.state)}</span><b class="icon">${{ Codex: "‹›", Antigravity: "✧" }[r.provider] || "↗"}</b><b>${esc(r.provider)}</b><small>${esc(r.host)} · ${esc(r.account)} · ${r.status === "ok" ? (now() - r.observed > 660 ? "stale" : Math.max(0, Math.floor((now() - r.observed) / 60)) + "m ago") : esc(r.status)}</small><div class="windows">${r.windows.map((w) => `<button class="window ${w.state}" data-detail="${esc(w.key)}"><strong class="right">${w.state === "unknown" ? "Unknown" : pct(w.left) + " left"}</strong>${esc(w.label)}${["*", "default", "codex"].includes(w.pool) ? "" : " · " + esc(w.pool)}<meter max="100" value="${w.left}"></meter><small>${w.reset ? "Resets in " + countdown(w.reset) : "No reset reported"}</small></button>`).join("")}</div>${r.state === "waiting" && isFinite(r.at) ? '<small class="tone waiting">Expected to resume in ' + countdown(r.at) + "</small>" : ""}</article>`;
  }
  function resets(preview = false) {
    return `<h2>${preview ? '<button class="right" data-tab="1">View all ›</button>' : ""}Upcoming resets</h2><section>${
      windows
        .slice(0, preview ? 2 : undefined)
        .map(
          (w) =>
            `<div class="row ${w.state}"><span class="tone">◷</span><div><b>${esc(w.provider)}</b><small>${esc(w.account + " · " + name(w).split(" · ").slice(1).join(" · "))} · ${display(w.state)}</small>${!preview && w.reset ? "<small>" + stamp(w.reset) + "</small>" : ""}</div><strong>${w.reset ? countdown(w.reset) : "Unknown"}</strong>${!preview && native && w.reset && (w.reset > now() || alerts[w.key]) ? '<label>Alert<input type="checkbox" data-alert="' + esc(w.key) + '" ' + (alerts[w.key] ? "checked" : "") + "></label>" : ""}</div>`,
        )
        .join("") || "No reported windows"
    }</section>`;
  }
  const local = (d) =>
    [d.getFullYear(), d.getMonth() + 1, d.getDate()].join("-");
  function activity(compact = false) {
    const selected = events.filter(
      (e) =>
        (!filter || account(e) === filter) &&
        (!device || device === (e.url || "local")),
    );
    const days = {},
      hours = Array(24).fill(0),
      pattern = Array(168).fill(0),
      parts = new Map();
    for (const e of selected) {
      const d = date(e.time),
        k = local(d),
        h = d.getHours();
      days[k] = (days[k] || 0) + 1;
      if (!day || day === k) {
        hours[h]++;
        const label = e.provider + " · " + e.host;
        parts.set(label, (parts.get(label) || 0) + 1);
      }
      if (now() - e.time <= 28 * 86400) pattern[h * 7 + d.getDay()]++;
    }
    let current = 0,
      longest = 0,
      cells = "",
      count = 0;
    const color = (n) =>
      n
        ? "background:color-mix(in srgb,var(--green) " +
          Math.min(100, 25 + 15 * n) +
          "%,var(--line))"
        : "";
    for (let i = (year && !compact ? 365 : 84) - 1; i >= 0; i--) {
      const d = new Date();
      d.setDate(d.getDate() - i);
      const k = local(d),
        n = days[k] || 0;
      current = n ? current + 1 : 0;
      longest = Math.max(current, longest);
      count += n;
      cells += `<button data-day="${k}" style="${color(n)}" title="${k} · ${n || "No recorded"} runs" aria-label="${k}"></button>`;
    }
    const busiest = Object.entries(days).sort((a, b) => b[1] - a[1])[0];
    const peak = (a) => a.indexOf(Math.max(...a));
    const models = topModels(
      selected.filter((e) => !day || day === local(date(e.time))),
    );
    const modelsHtml = models.length
      ? `<h2>Top models</h2>` +
        models
          .slice(0, 8)
          .map(
            (m) =>
              `<div class="row"><div><b>${esc(m.model)}</b><small>${esc(m.provider)} · ${m.count} ${m.count === 1 ? "run" : "runs"}</small></div><strong>${m.pct}%</strong></div>`,
          )
          .join("")
      : "";
    return `<section><h3>Cooking activity</h3><small>${compact || !year ? "Last 12 weeks" : "Last year"} · ${count ? count + " recorded runs" : "Run data unavailable"}</small><div class="grid">${cells}</div><small>Gray · no data　Light → dark · more runs</small><p>Streak ${current} days · Best ${longest} days</p><p>${busiest ? "Busiest day · " + busiest[0] + " · " + busiest[1] + " runs" : ""}</p>${compact ? "" : `<button id="year">${year ? "12 weeks" : "Full year"}</button><button id="clear">All days</button>${modelsHtml}<h2>${day || "Hourly pattern"} · ${hours.reduce((a, b) => a + b)} runs</h2>${bars(hours)}<small>00:00 → 23:00 · Local time</small><p>${Math.max(...hours) ? "Busiest hour " + peak(hours) + ":00" : ""}</p>${[...parts].map(([p, n]) => esc(p) + " · " + n + " runs").join("<br>")}<h2>Last four weeks</h2><div class="grid">${pattern.map((n, i) => '<button style="' + color(n) + '" title="' + ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][i % 7] + " " + Math.floor(i / 7) + ":00 · " + n + '"></button>').join("")}</div><small>Sunday–Saturday ↓ · 00–23 →</small>`}</section>`;
  }
  function bars(values) {
    const max = Math.max(1, ...values);
    return (
      '<div class="bars">' +
      values
        .map(
          (v) =>
            '<i title="' +
            Number(v) +
            '" style="height:' +
            (Number(v) / max) * 100 +
            '%"></i>',
        )
        .join("") +
      "</div>"
    );
  }
  function trends(w) {
    const series = new Map();
    for (const r of history) {
      if (now() - r.observed > (week ? 7 : 1) * 86400) continue;
      for (const b of r.windows)
        if (bucket(r, b) === w.key)
          series.set(r.observed, { ...b, time: r.observed });
    }
    const points = [...series.values()].sort((a, b) => a.time - b.time),
      delta = burn(points);
    let elapsed = 0;
    for (let i = 1; i < points.length; i++)
      if (
        points[i].reset &&
        points[i].reset === points[i - 1].reset &&
        points[i].time < points[i].reset
      )
        elapsed += points[i].time - points[i - 1].time;
    return `<section><button data-tab="0">‹ Back</button><h2>${esc(name(w))}</h2><button id="period">${week ? "7 days" : "24 hours"} ⇄</button><button id="used">${used ? "Used" : "Remaining"} ⇄</button>${bars(points.map((p) => (used ? 100 - p.left : p.left)))}<p>Estimated quota burn · ${delta == null ? "Unknown" : delta.toFixed(1) + " percentage points"}</p><p>${elapsed ? ((delta * 3600) / elapsed).toFixed(2) + " points/hour observed" : ""}</p><small>${points.length} samples · ${points
      .filter((p, i) => i && p.reset !== points[i - 1].reset)
      .map((p) => "↻ " + stamp(p.time))
      .join(", ")}</small></section>`;
  }
  function devices() {
    return (
      hosts
        .map(
          (h, i) =>
            `<section><button data-remove="${i}" class="right">Forget</button><b>${esc(cache[h.url]?.snapshot.host || "Collector")}</b><small>${esc(h.url || "This server")} · ${online.has(h.url) ? "Connected" : "Offline or unauthorized"}</small></section>`,
        )
        .join("") +
      (!hosts.length && native
        ? '<button id="sample">Explore sample data</button>'
        : "") +
      `<form><h2>Add collector</h2><input type="url" placeholder="${native ? "https://device.tailnet.ts.net" : "Leave blank for this server, or https://device.tailnet.ts.net"}" ${native ? "required" : ""} id="url"><input type="password" id="token" autocomplete="off" required placeholder="Read-only token"><button type="submit">Add device</button></form><small>Stored on this device. Leave URL blank for this local server, or use a private Tailscale Serve address.</small>${window.Quota ? '<button id="exact">Alarm permissions</button>' : ""}`
    );
  }
  function render() {
    const s = summary(all),
      next = all
        .filter((r) => r.state === "waiting" && isFinite(r.at))
        .sort((a, b) => a.at - b.at)[0],
      w = windows.find((w) => w.key === detail);
    $("nav").innerHTML = ["Quotas", "Resets", "Activity", "Devices"]
      .map(
        (v, i) =>
          `<button class="${tab === i ? "selected" : ""}" data-tab="${i}"><b>${["⊞", "◷", "⌁", "▣"][i]}</b>${v}</button>`,
      )
      .join("");
    $("#status").textContent =
      (Object.values(cache).some((c) => c.snapshot.demo)
        ? "SAMPLE DATA · "
        : "") +
      (online.size ? online.size + " connected" : "Offline") +
      " · " +
      (hosts.length - online.size) +
      " unavailable";
    const options = (id, list, value) =>
      '<select id="' +
      id +
      '"><option value="">All ' +
      id +
      "</option>" +
      list
        .map(
          ([k, v]) =>
            '<option value="' +
            esc(k) +
            '" ' +
            (value === k ? "selected" : "") +
            ">" +
            esc(v) +
            "</option>",
        )
        .join("") +
      "</select>";
    const filters =
      options(
        "accounts",
        all.map((r) => [account(r), r.provider + " · " + r.account]),
        filter,
      ) +
      options(
        "devices",
        hosts.map((h) => [
          h.url || "local",
          cache[h.url]?.snapshot.host || h.url,
        ]),
        device,
      );
    const first = windows.find((w) => w.reset > now());
    $("#view").innerHTML =
      tab === 3
        ? devices()
        : tab === 2
          ? filters + activity()
          : tab === 1
            ? resets() +
              (!native
                ? "<small>Use the native app for offline reset alerts.</small>"
                : "<small>Alerts use expected times and can arrive late.</small>")
            : w
              ? trends(w)
              : `<div class="columns"><div><section class="hero ${s}"><h3>${{ ready: "✓ Ready to cook", waiting: "◷ Some tools waiting", blocked: "⊘ All tools waiting", unknown: "? Availability uncertain" }[s]}</h3><p>${esc(
                  all
                    .filter((r) => r.state === "ready")
                    .map((r) => r.provider)
                    .join(", ") || "No confirmed ready tools",
                )}${all.some((r) => r.state === "ready") ? " ready to use." : ""}</p><div><b class="right">${next ? esc(next.provider) + " · " + countdown(next.at) : s === "ready" && first ? esc(first.provider) + " · " + countdown(first.reset) : "Unknown"}</b>${s === "ready" ? "Next reset" : "Next expected availability"}</div></section><details><summary>Filter tools</summary>${filters}</details><h2>Your tools</h2>${all
                  .filter(
                    (r) =>
                      (!filter || account(r) === filter) &&
                      (!device || (r.url || "local") === device),
                  )
                  .map(card)
                  .join(
                    "",
                  )}</div><aside><section class="tablet"><small>Cooking this week</small><h1>${events.filter((e) => now() - e.time < 604800).length || "—"} runs</h1></section><div class="phone">${resets(true)}</div><div class="tablet">${resets()}${activity(true)}</div></aside></div>`;
  }
  document.onclick = (e) => {
    const b = e.target.closest("button");
    if (!b) return;
    const d = b.dataset;
    if (b.id === "sample") {
      hosts.push({ url: "sample", start: now() });
      save("hosts", hosts);
      tab = 0;
      return refresh();
    }
    if (b.id === "refresh") return refresh();
    if (b.id === "exact") return Quota.permissions();
    if (d.tab) {
      tab = +d.tab;
      detail = "";
    } else if (d.detail) detail = d.detail;
    else if (d.day) {
      tab = 2;
      day = d.day;
    } else if (b.id === "year") year = !year;
    else if (b.id === "clear") day = "";
    else if (b.id === "used") used = !used;
    else if (b.id === "period") week = !week;
    else if (d.remove) {
      const h = hosts.splice(+d.remove, 1)[0];
      delete cache[h.url];
      online.delete(h.url);
      save("hosts", hosts);
      save("cache", cache);
      filter = device = "";
      collect();
      for (const id of Object.keys(alerts))
        if (!windows.some((w) => w.key === id)) delete alerts[id];
      reconcile();
    } else return;
    render();
  };
  document.onchange = (e) => {
    const b = e.target,
      id = b.dataset.alert;
    if (id) {
      const w = windows.find((w) => w.key === id);
      if (b.checked)
        alerts[id] = { id, time: w.reset, title: name(w) + " · " + w.account };
      else delete alerts[id];
      reconcile();
    } else if (b.id === "accounts") filter = b.value;
    else if (b.id === "devices") device = b.value;
    else return;
    render();
  };
  document.onsubmit = (e) => {
    e.preventDefault();
    let url = $("#url").value.trim().replace(/\/$/, "");
    if (!native && url && url === location.origin) url = "";
    const token = $("#token").value.trim();
    if (
      (url && !/^https:\/\/[a-z0-9.-]+\.ts\.net$/i.test(url)) ||
      hosts.some((h) => h.url === url)
    ) {
      alert("Use a unique Tailscale HTTPS origin (or leave blank for this server)");
      return;
    }
    if (!token) {
      alert("Enter a read-only token.");
      return;
    }
    if (hosts.some((h) => h.url === "sample")) {
      alert("Forget the sample device first.");
      return;
    }
    hosts.push({ url, token });
    save("hosts", hosts);
    tab = 0;
    render();
    refresh();
  };
  collect();
  render();
  refresh();
  setInterval(() => {
    if (tab !== 3) {
      collect();
      render();
    }
  }, 30000);
  setInterval(refresh, 300000);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) refresh();
  });
  if (!native && "serviceWorker" in navigator)
    navigator.serviceWorker.register("/sw.js");
}
