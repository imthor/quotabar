import React, { useState, useRef, useEffect, useMemo } from "react";
import {
  View,
  Text,
  Pressable,
  ScrollView,
  Switch,
  TextInput,
  useColorScheme,
  NativeModules,
  NativeEventEmitter,
  RefreshControl,
  PermissionsAndroid,
  Platform,
  AppState,
  Alert,
} from "react-native";
import { SafeAreaProvider, SafeAreaView } from "react-native-safe-area-context";
import * as SecureStore from "expo-secure-store";
import { CameraView, useCameraPermissions } from "expo-camera";
import { StatusBar } from "expo-status-bar";
import {
  model,
  schedule,
  read,
  second,
  activity,
  points,
  parsePairingCode,
} from "./data";
import { burn, topModels } from "./model";
import { endpoint, release } from "./updates";
import config from "./app.json";

const native = NativeModules.Quota;
const row = { flexDirection: "row", alignItems: "center", gap: 10 };
const tabs = ["Quotas", "Resets", "Activity", "Devices", "Updates"];
const tones = { ready: "Ready", waiting: "Waiting", unknown: "Unknown" };
const date = (t) => new Date(t * 1000);
function duration(t, now) {
  if (!t) return "Unknown";
  const m = Math.ceil((t - now) / 60);
  if (m <= 0) return "Due · unverified";
  return m >= 1440
    ? Math.floor(m / 1440) + "d " + Math.floor((m % 1440) / 60) + "h"
    : m >= 60
      ? Math.floor(m / 60) + "h " + (m % 60) + "m"
      : m + "m";
}
export default function App() {
  return (
    <SafeAreaProvider>
      <Dashboard />
    </SafeAreaProvider>
  );
}
function Dashboard() {
  const dark = useColorScheme() === "dark";
  const c = dark
    ? {
        bg: "#111416",
        card: "#1d2124",
        text: "#f5f6f7",
        sub: "#abb4b9",
        line: "#34383a",
        accent: "#b79be9",
        ready: "#7cdeb1",
        waiting: "#ffc365",
        blocked: "#ff8689",
      }
    : {
        bg: "#f6f8f8",
        card: "#ffffff",
        text: "#1c282d",
        sub: "#59666e",
        line: "#e6eaec",
        accent: "#7250af",
        ready: "#097746",
        waiting: "#945600",
        blocked: "#bc333d",
      };
  c.unknown = c.sub;
  const card = {
    padding: 15,
    borderWidth: 1,
    borderRadius: 18,
    borderColor: c.line,
    backgroundColor: c.card,
    gap: 9,
  };
  const text = (
    value,
    size = 14,
    color = c.text,
    weight = "400",
    extra = {},
  ) => (
    <Text style={{ fontSize: size, color, fontWeight: weight, ...extra }}>
      {value}
    </Text>
  );
  const small = (v) => text(v, 12, c.sub);
  const button = (label, fn, selected = false) => (
    <Pressable
      key={label}
      accessibilityRole="button"
      onPress={fn}
      style={{
        paddingVertical: 10,
        paddingHorizontal: 8,
        borderRadius: 12,
        backgroundColor: selected ? c.accent + "22" : "transparent",
      }}
    >
      {text(label, 13, c.accent, "600")}
    </Pressable>
  );
  const title = (v) => text(v, 18, c.text, "700");
  const [tab, setTab] = useState(0),
    [now, tick] = useState(second),
    [store, setStore] = useState({ hosts: [], cache: {}, selected: {} }),
    [busy, setBusy] = useState(false),
    [url, setUrl] = useState(""),
    [token, setToken] = useState(""),
    [scanning, setScanning] = useState(false),
    [cameraPerm, requestCameraPerm] = useCameraPermissions(),
    [info, setInfo] = useState(""),
    [update, setUpdate] = useState(null),
    [checking, setChecking] = useState(false),
    [downloading, setDownloading] = useState(false),
    [progress, setProgress] = useState(null),
    [apkPath, setApkPath] = useState(null),
    [awaitingInstall, setAwaitingInstall] = useState(false),
    [lastChecked, setLastChecked] = useState(null),
    [detail, setDetail] = useState(null),
    [week, setWeek] = useState(true),
    [used, setUsed] = useState(false),
    [year, setYear] = useState(false),
    [day, setDay] = useState(""),
    [agent, setAgent] = useState(""),
    [device, setDevice] = useState("");
  const current = useRef(store),
    job = useRef(0),
    scroll = useRef(null),
    scanLock = useRef(false),
    updateMeta = useRef({ etag: null, lastChecked: null, manifest: null }),
    awaitingRef = useRef(false),
    apkPathRef = useRef(null);
  useEffect(() => {
    awaitingRef.current = awaitingInstall;
  }, [awaitingInstall]);
  useEffect(() => {
    apkPathRef.current = apkPath;
  }, [apkPath]);
  function navigate(i) {
    setTab(i);
    setDetail(null);
    setScanning(false);
    scanLock.current = false;
    scroll.current?.scrollTo({ y: 0, animated: false });
  }
  const sources = Object.values(store.cache);
  const { rows, windows, next, state } = model(sources, now);
  function persist(s) {
    const m = model(Object.values(s.cache), second());
    const { reminders, pending } = schedule(s.selected, m.windows, second());
    const value = { ...s, selected: reminders };
    current.current = value;
    setStore(value);
    native.save(JSON.stringify(value));
    native.sync(
      JSON.stringify(pending),
      JSON.stringify(
        m.rows.map((r) => ({
          title: r.provider + " · " + tones[r.state],
          time:
            m.windows.find(
              (w) =>
                w.provider === r.provider &&
                w.account === r.account &&
                w.reset > second(),
            )?.reset || 0,
        })),
      ),
    );
  }
  async function refresh() {
    const seq = ++job.current;
    setBusy(true);
    try {
      const { hosts, cache } = current.current;
      const pairs = await Promise.all(
        hosts.map(async (h) => [
          h.url,
          await read(
            h,
            h.mode ? "" : await SecureStore.getItemAsync(h.id),
            cache[h.url],
          ),
        ]),
      );
      if (seq === job.current) {
        tick(second());
        persist({ ...current.current, cache: Object.fromEntries(pairs) });
      }
    } catch {
      Alert.alert(
        "Couldn't refresh",
        "Check the device credentials and connection.",
      );
    } finally {
      if (seq === job.current) setBusy(false);
    }
  }
  useEffect(() => {
    if (!native) return;
    let emitterSub;
    if (typeof native.addListener === "function") {
      emitterSub = new NativeEventEmitter(native).addListener(
        "AppUpdaterProgress",
        (ev) => {
          if (ev && typeof ev.progress === "number") setProgress(ev);
        },
      );
    }
    native.cleanupOldApks?.(null)?.catch?.(() => {});
    native.load().then((raw) => {
      const saved = JSON.parse(raw);
      if (saved.updateMeta) {
        updateMeta.current = saved.updateMeta;
        current.current = { ...current.current, updateMeta: saved.updateMeta };
        setLastChecked(saved.updateMeta.lastChecked || null);
        if (saved.updateMeta.manifest) {
          try {
            setUpdate(
              release(
                saved.updateMeta.manifest,
                config.expo.android.versionCode,
              ),
            );
          } catch {}
        }
      }
      if (saved.hosts?.length) {
        for (const source of Object.values(saved.cache)) source.offline = true;
        current.current = saved;
        setStore(saved);
        refresh();
      } else setTab(3);
      check(false);
    });
    const clock = setInterval(() => tick(second()), 15000),
      poll = setInterval(refresh, 300000);
    const sub = AppState.addEventListener("change", (v) => {
      if (v !== "active") return;
      if (
        awaitingRef.current &&
        apkPathRef.current &&
        native.canRequestPackageInstalls
      ) {
        native
          .canRequestPackageInstalls()
          .then((allowed) => {
            if (allowed && apkPathRef.current) {
              awaitingRef.current = false;
              setAwaitingInstall(false);
              setInfo("Verified. Confirm installation in Android.");
              return native.installApk(apkPathRef.current);
            }
          })
          .catch(() => setInfo("Could not launch the Android installer."));
      } else {
        refresh();
        check(false);
      }
    });
    return () => {
      clearInterval(clock);
      clearInterval(poll);
      sub.remove();
      emitterSub?.remove?.();
    };
  }, []);
  async function add(mode, pair) {
    let h;
    if (mode) h = { url: "sample", mode, start: second() };
    else {
      const rawUrl = pair ? pair.url : url;
      const rawToken = pair ? pair.token : token;
      const base = rawUrl.trim().toLowerCase().replace(/\/$/, "");
      if (
        !/^https:\/\/[a-z0-9-]+\.[a-z0-9.-]+\.ts\.net$/.test(base) ||
        !rawToken.trim() ||
        current.current.hosts.some((x) => x.url === base || x.mode)
      ) {
        setScanning(false);
        scanLock.current = false;
        return Alert.alert(
          "Use a unique Tailscale HTTPS address and token. Remove sample data first.",
        );
      }
      h = { url: base, id: "quota." + Date.now() };
      await SecureStore.setItemAsync(h.id, rawToken.trim());
      setToken("");
      setUrl("");
      setScanning(false);
      scanLock.current = false;
    }
    persist({ ...current.current, hosts: [...current.current.hosts, h] });
    navigate(0);
    refresh();
  }
  async function startScan() {
    if (!cameraPerm?.granted) {
      const res = await requestCameraPerm();
      if (!res?.granted)
        return Alert.alert(
          "Camera permission required",
          "Allow camera access to scan the QR code from `quotabar pair`.",
        );
    }
    scanLock.current = false;
    setScanning(true);
  }
  function onQrScanned(event) {
    if (scanLock.current) return;
    scanLock.current = true;
    setScanning(false);
    const parsed = parsePairingCode(event?.data);
    if (!parsed) {
      scanLock.current = false;
      Alert.alert(
        "Invalid QR code",
        "Scan the QR code generated by `quotabar pair https://<device>.<tailnet>.ts.net`.",
      );
      return;
    }
    add(undefined, parsed).finally(() => {
      scanLock.current = false;
    });
  }
  async function forget(h) {
    job.current++;
    const cur = current.current;
    const cache = { ...cur.cache };
    delete cache[h.url];
    const keys = new Set(
      model(Object.values(cache), second()).windows.map((w) => w.key),
    );
    persist({
      ...cur,
      hosts: cur.hosts.filter((x) => x.url !== h.url),
      cache,
      selected: Object.fromEntries(
        Object.entries(cur.selected).filter(([k]) => keys.has(k)),
      ),
    });
    setAgent("");
    setDevice("");
    setBusy(false);
    if (h.id) await SecureStore.deleteItemAsync(h.id);
  }
  async function toggle(w, on) {
    if (
      on &&
      Platform.Version >= 33 &&
      (await PermissionsAndroid.request(
        PermissionsAndroid.PERMISSIONS.POST_NOTIFICATIONS,
      )) !== "granted"
    )
      return Alert.alert("Enable notifications first");
    const selected = { ...current.current.selected };
    if (on) selected[w.key] = { id: w.key, title: w.title, time: w.reset };
    else delete selected[w.key];
    persist({ ...current.current, selected });
  }
  async function check(force = true) {
    const meta = { ...updateMeta.current };
    const lastMs = meta.lastChecked ? Date.parse(meta.lastChecked) : 0;
    const stale = !lastMs || Date.now() - lastMs >= 6 * 60 * 60 * 1000;
    if (!force && !stale && meta.manifest) return;
    if (force) {
      setChecking(true);
      setUpdate(null);
    }
    const ctl = new AbortController(),
      timer = setTimeout(() => ctl.abort(), 12000);
    try {
      const headers = { Accept: "application/json" };
      if (meta.etag && !force) headers["If-None-Match"] = meta.etag;
      const target = force ? endpoint + "?t=" + Date.now() : endpoint;
      const result = await fetch(target, { headers, signal: ctl.signal });
      if (result.status === 304) {
        meta.lastChecked = new Date().toISOString();
      } else if (result.status === 404) {
        meta.lastChecked = new Date().toISOString();
        if (force) setInfo("No release published yet.");
      } else if (!result.ok) {
        throw Error();
      } else {
        const parsed = await result.json();
        const newer = release(parsed, config.expo.android.versionCode);
        if (meta.manifest && meta.manifest.sha256 !== parsed.sha256) {
          apkPathRef.current = null;
          setApkPath(null);
          setProgress(null);
        }
        meta.manifest = parsed;
        meta.etag = result.headers?.get?.("etag") ?? meta.etag;
        meta.lastChecked = new Date().toISOString();
        setUpdate(newer);
        if (force) {
          setInfo(
            newer
              ? newer.required
                ? "Below the supported version"
                : "Update available"
              : "Up to date",
          );
        }
      }
      updateMeta.current = meta;
      setLastChecked(meta.lastChecked);
      const nextStore = { ...current.current, updateMeta: meta };
      current.current = nextStore;
      native.save(JSON.stringify(nextStore));
    } catch {
      if (force) setInfo("Unable to verify the release manifest.");
    } finally {
      clearTimeout(timer);
      if (force) setChecking(false);
    }
  }
  async function tryInstall(path) {
    if (native.canRequestPackageInstalls) {
      const allowed = await native.canRequestPackageInstalls();
      if (!allowed) {
        awaitingRef.current = true;
        setAwaitingInstall(true);
        setInfo(
          'Allow "Install unknown apps" for QuotaBar, then return here to finish updating.',
        );
        await native.openInstallPermissionSettings();
        return;
      }
    }
    awaitingRef.current = false;
    setAwaitingInstall(false);
    await native.installApk(path);
    setInfo("Verified. Confirm installation in Android.");
  }
  async function install() {
    if (!update || downloading) return;
    setDownloading(true);
    try {
      let path = apkPathRef.current;
      if (!path) {
        setProgress({
          bytesWritten: 0,
          totalBytes: update.sizeBytes,
          progress: 0,
        });
        path = await native.downloadApk(
          update.version,
          update.versionCode,
          update.sizeBytes,
          update.sha256,
        );
        setApkPath(path);
        apkPathRef.current = path;
      }
      setDownloading(false);
      await tryInstall(path);
    } catch (err) {
      setDownloading(false);
      if (err?.code === "E_CANCELLED") {
        setProgress(null);
        setInfo("Download cancelled.");
      } else {
        setInfo("Download or verification failed. Nothing installed.");
      }
    }
  }
  const reset = (w) => (
    <View key={w.key} style={{ ...row, paddingVertical: 7 }}>
      {text("◷", 19, c[w.state])}
      <View style={{ flex: 1 }}>
        {text(w.title, 14, c.text, "600")}
        {small(
          tones[w.state] +
            " · " +
            (w.reset ? date(w.reset).toLocaleString() : "No reported reset"),
        )}
      </View>
      {text(duration(w.reset, now), 13, c.text, "600")}
      {tab === 1 && (w.reset > now || !!store.selected[w.key]) && (
        <Switch
          accessibilityLabel={"Notify " + w.title}
          value={!!store.selected[w.key]}
          onValueChange={(on) => toggle(w, on)}
        />
      )}
    </View>
  );
  const filters = (
    <ScrollView horizontal showsHorizontalScrollIndicator={false}>
      {button(
        "All tools",
        () => {
          setAgent("");
          setDevice("");
        },
        !agent && !device,
      )}
      {[...new Set(rows.map((r) => r.provider + " · " + r.account))].map((a) =>
        button(a, () => setAgent(a === agent ? "" : a), agent === a),
      )}
      {[...new Set(sources.map((s) => s.host))].map((h) =>
        button(h, () => setDevice(h === device ? "" : h), device === h),
      )}
    </ScrollView>
  );
  const first = windows.find((w) => w.reset > now);
  const ready = rows.filter((r) => r.state === "ready").map((r) => r.provider);
  function quotas() {
    return (
      <>
        <View
          style={{ ...card, backgroundColor: c[state] + "19", borderWidth: 0 }}
        >
          {text(
            {
              ready: "✓  Ready to cook",
              waiting: "◷  Some tools waiting",
              blocked: "⊘  All tools waiting",
              unknown: "?  Availability uncertain",
            }[state],
            18,
            c[state],
            "700",
          )}
          {text(
            ready.length
              ? ready.join(", ") + " ready to use."
              : "No confirmed ready tools.",
          )}
          <View
            style={{
              ...row,
              borderTopWidth: 1,
              borderColor: c[state] + "33",
              paddingTop: 10,
              justifyContent: "space-between",
            }}
          >
            {small(
              state === "ready" ? "Next reset" : "Next expected availability",
            )}
            {text(
              next
                ? next.provider + " · " + duration(next.at, now)
                : state === "ready" && first
                  ? first.provider + " · " + duration(first.reset, now)
                  : "Unknown",
              13,
              c[state],
              "700",
              { flexShrink: 1 },
            )}
          </View>
        </View>
        {title("Your tools")}
        {(rows.length > 3 || sources.length > 1) && filters}
        {rows
          .filter(
            (r) =>
              (!agent || agent === r.provider + " · " + r.account) &&
              (!device || device === r.host),
          )
          .map((r) => (
            <View key={JSON.stringify([r.provider, r.account])} style={card}>
              <View style={row}>
                {text(
                  r.provider === "Codex" ? "‹›" : "✧",
                  21,
                  c.accent,
                  "600",
                  {
                    backgroundColor: c.accent + "18",
                    paddingHorizontal: 10,
                    paddingVertical: 4,
                    borderRadius: 10,
                  },
                )}
                <View style={{ flex: 1 }}>
                  {text(r.provider, 16, c.text, "700")}
                  {small(
                    r.host +
                      " · " +
                      r.account +
                      " · " +
                      (r.status === "ok"
                        ? now - r.observed > 660
                          ? "stale"
                          : Math.max(0, Math.floor((now - r.observed) / 60)) +
                            "m ago"
                        : r.status),
                  )}
                </View>
                {text("● " + tones[r.state], 12, c[r.state], "600", {
                  backgroundColor: c[r.state] + "18",
                  borderRadius: 16,
                  padding: 6,
                })}
              </View>
              <View style={{ ...row, flexWrap: "wrap" }}>
                {r.windows.map((w) => (
                  <Pressable
                    key={w.key}
                    style={{ width: "47%", gap: 6 }}
                    onPress={() => {
                      setDetail(w.key);
                      scroll.current?.scrollTo({ y: 0 });
                    }}
                  >
                    {!["default", "codex", "*"].includes(w.pool) &&
                      small(w.pool)}
                    <View
                      style={{
                        ...row,
                        justifyContent: "space-between",
                        gap: 3,
                      }}
                    >
                      {small(w.label)}
                      {text(
                        w.state === "unknown"
                          ? "Unknown"
                          : Number(w.left.toFixed(2)) + "% left",
                        12,
                        c[w.state],
                        "600",
                      )}
                    </View>
                    <View
                      style={{
                        height: 5,
                        borderRadius: 4,
                        backgroundColor: c.line,
                      }}
                    >
                      <View
                        style={{
                          height: 5,
                          borderRadius: 4,
                          backgroundColor: c[w.state],
                          width: w.left + "%",
                        }}
                      />
                    </View>
                    {small(
                      w.reset
                        ? "Reset · " + duration(w.reset, now)
                        : "No reset time",
                    )}
                  </Pressable>
                ))}
              </View>
              {r.state === "waiting" &&
                Number.isFinite(r.at) &&
                text(
                  "Expected to resume in " + duration(r.at, now),
                  12,
                  c.waiting,
                )}
            </View>
          ))}
        <View style={{ ...row, justifyContent: "space-between" }}>
          {title("Upcoming resets")}
          {button("View all ›", () => navigate(1))}
        </View>
        <View style={card}>{windows.slice(0, 2).map(reset)}</View>
      </>
    );
  }
  function bars(values) {
    const high = Math.max(1, ...values);
    return (
      <View style={{ ...row, height: 90, alignItems: "flex-end", gap: 1 }}>
        {values.map((v, i) => (
          <View
            key={i}
            style={{
              height: (88 * v) / high,
              flex: 1,
              backgroundColor: c.ready,
            }}
          />
        ))}
      </View>
    );
  }
  function trend() {
    const p = points(sources, detail, now - (week ? 7 : 1) * 86400);
    const delta = burn(p);
    const elapsed = p.reduce(
      (sum, w, i) =>
        i && w.reset && w.reset === p[i - 1].reset && w.time < w.reset
          ? sum + w.time - p[i - 1].time
          : sum,
      0,
    );
    return (
      <View style={card}>
        {button("‹ Back", () => setDetail(null))}
        {title(windows.find((w) => w.key === detail)?.title)}
        <View style={row}>
          {button(week ? "7 days ⇄" : "24 hours ⇄", () => setWeek(!week))}
          {button(used ? "Used ⇄" : "Remaining ⇄", () => setUsed(!used))}
        </View>
        <ScrollView horizontal>
          <View style={{ width: Math.max(290, p.length * 2) }}>
            {bars(p.map((w) => (used ? 100 - w.left : w.left)))}
          </View>
        </ScrollView>
        {text(
          "Estimated quota burn · " +
            (delta == null
              ? "Unknown"
              : delta.toFixed(1) + " percentage points"),
        )}
        {elapsed > 0 &&
          small(
            ((delta * 3600) / elapsed).toFixed(2) +
              " percentage points/hour observed",
          )}
        {small(
          p.length +
            " samples · " +
            p
              .filter((w, i) => i && w.reset !== p[i - 1].reset)
              .map((w) => "↻ " + date(w.time).toLocaleDateString())
              .join(", "),
        )}
      </View>
    );
  }
  const events = useMemo(() => activity(sources), [store]);
  function cooking() {
    const days = {},
      hours = Array(24).fill(0),
      pattern = Array(168).fill(0),
      parts = new Map();
    const local = (d) => d.toLocaleDateString();
    for (const e of events) {
      if (
        (device && e.host !== device) ||
        (agent && agent !== e.provider + " · " + e.account)
      )
        continue;
      const d = date(e.time),
        key = local(d),
        hour = d.getHours();
      days[key] = (days[key] || 0) + 1;
      if (!day || day === key) {
        hours[hour]++;
        const label = e.provider + " · " + e.host;
        parts.set(label, (parts.get(label) || 0) + 1);
      }
      if (now - e.time < 28 * 86400) pattern[hour * 7 + d.getDay()]++;
    }
    const color = (n) =>
      n ? c.ready + ["", "40", "70", "99", "bb", "ff"][Math.min(5, n)] : c.line;
    let streak = 0,
      longest = 0,
      total = 0;
    const cells = [];
    for (let i = year ? 364 : 83; i >= 0; i--) {
      const d = new Date();
      d.setDate(d.getDate() - i);
      const key = local(d),
        n = days[key] || 0;
      streak = n ? streak + 1 : 0;
      longest = Math.max(streak, longest);
      total += n;
      cells.push(
        <Pressable
          key={key}
          accessibilityLabel={key + " · " + n + " recorded"}
          onPress={() => setDay(key)}
          style={{
            backgroundColor: color(n),
            width: 20,
            height: 17,
            borderRadius: 3,
            margin: 2,
          }}
        />,
      );
    }
    const high = Math.max(...hours);
    const models = topModels(
      events.filter(
        (e) =>
          (!device || e.host === device) &&
          (!agent || agent === e.provider + " · " + e.account) &&
          (!day || day === local(date(e.time))),
      ),
    );
    return (
      <>
        {filters}
        <View style={card}>
          {title("Cooking activity")}
          {button(year ? "Full year ⇄" : "12 weeks ⇄", () => setYear(!year))}
          {text(total ? total + " recorded runs" : "Run data unavailable")}
          <ScrollView horizontal>
            <View
              style={{
                flexWrap: "wrap",
                height: 148,
                width: year ? 1248 : 288,
              }}
            >
              {cells}
            </View>
          </ScrollView>
          {small("Gray · no data     Light → dark · more runs")}
          {text("Streak " + streak + " days · Best " + longest + " days")}
          {small(
            "Busiest day · " +
              (Object.entries(days).sort((a, b) => b[1] - a[1])[0]?.[0] || "—"),
          )}
        </View>
        {models.length > 0 && (
          <View style={card}>
            {title("Top models")}
            {models.slice(0, 8).map((m) => (
              <View
                key={m.provider + ":" + m.model}
                style={{ ...row, marginVertical: 4 }}
              >
                <View style={{ flex: 1 }}>
                  {text(m.model, { fontWeight: "600" })}
                  {small(
                    m.provider +
                      " · " +
                      m.count +
                      (m.count === 1 ? " run" : " runs"),
                  )}
                </View>
                {text(m.pct + "%", { fontWeight: "700" })}
              </View>
            ))}
          </View>
        )}
        <View style={card}>
          {title(day || "Hourly pattern")}
          {day !== "" && button("All days", () => setDay(""))}
          {bars(hours)}
          {small(
            "00:00 – 23:00 local · Peak " +
              (high ? hours.indexOf(high) + ":00" : "—"),
          )}
          {[...parts].map(([label, n]) => (
            <Text key={label} style={{ color: c.text }}>
              {label} · {n} runs
            </Text>
          ))}
          {title("Last four weeks")}
          {small("Sun–Sat ↓ · 00–23 →")}
          <View style={{ flexDirection: "row" }}>
            {hours.map((_, h) => (
              <View key={h} style={{ flex: 1 }}>
                {pattern.slice(h * 7, h * 7 + 7).map((n, j) => (
                  <View
                    key={j}
                    style={{ backgroundColor: color(n), height: 12, margin: 1 }}
                  />
                ))}
              </View>
            ))}
          </View>
        </View>
      </>
    );
  }
  const input = {
    color: c.text,
    padding: 12,
    borderRadius: 10,
    borderColor: c.line,
    borderWidth: 1,
  };
  if (!native)
    return (
      <SafeAreaView>
        {text(
          "Build the Android app with Expo prebuild. Expo Go lacks the native alarm and updater modules.",
        )}
      </SafeAreaView>
    );
  return (
    <SafeAreaView style={{ flex: 1, backgroundColor: c.bg }}>
      <StatusBar style={dark ? "light" : "dark"} />
      <ScrollView
        ref={scroll}
        contentContainerStyle={{ padding: 16, gap: 12 }}
        refreshControl={
          <RefreshControl refreshing={busy} onRefresh={refresh} />
        }
      >
        <View style={row}>
          <View style={{ flex: 1 }}>
            {text(tab ? tabs[tab] : "QuotaBar", 27, c.text, "700")}
            {small(
              (sources.some((s) => s.demo) ? "SAMPLE DATA · " : "") +
                (sources.length
                  ? sources.filter((s) => !s.offline).length +
                    " connected · " +
                    sources.filter((s) => s.offline).length +
                    " offline"
                  : "No device connected"),
            )}
          </View>
          {button("↻ Refresh", refresh)}
        </View>
        {tab === 0 && (detail ? trend() : quotas())}
        {tab === 1 && (
          <View style={card}>
            {title("Upcoming resets")}
            {small(
              "Alerts fire at the expected reset. Android may delay delivery.",
            )}
            {button("Alarm permissions", () => native.permissions())}
            {windows.map(reset)}
          </View>
        )}
        {tab === 2 && cooking()}
        {tab === 3 && (
          <>
            {store.hosts.map((h) => (
              <View key={h.url} style={card}>
                {title(store.cache[h.url]?.host || "Connecting")}
                {small(
                  h.url +
                    " · " +
                    (store.cache[h.url]?.offline
                      ? "Offline or unauthorized"
                      : "Connected"),
                )}
                {button("Forget device", () => forget(h))}
              </View>
            ))}
            {!store.hosts.some((h) => h.mode) && (
              <View style={card}>
                {title("Add collector")}
                {scanning ? (
                  <>
                    {small(
                      "Point the camera at the QR code from `quotabar pair`.",
                    )}
                    <View
                      style={{
                        height: 260,
                        borderRadius: 14,
                        overflow: "hidden",
                        backgroundColor: "#000",
                      }}
                    >
                      <CameraView
                        style={{ flex: 1 }}
                        facing="back"
                        barcodeScannerSettings={{ barcodeTypes: ["qr"] }}
                        onBarcodeScanned={onQrScanned}
                      />
                    </View>
                    {button("Cancel scan", () => {
                      setScanning(false);
                      scanLock.current = false;
                    })}
                  </>
                ) : (
                  <>
                    {button("Scan QR code", startScan)}
                    <TextInput
                      accessibilityLabel="Private HTTPS address"
                      placeholderTextColor={c.sub}
                      placeholder="https://device.tailnet.ts.net"
                      style={input}
                      autoCapitalize="none"
                      value={url}
                      onChangeText={setUrl}
                    />
                    <TextInput
                      accessibilityLabel="Read-only token"
                      placeholderTextColor={c.sub}
                      style={input}
                      secureTextEntry
                      placeholder="Read-only token"
                      value={token}
                      onChangeText={setToken}
                    />
                    {button("Add device", () => add())}
                  </>
                )}
              </View>
            )}
            {!store.hosts.length && (
              <View style={card}>
                {title("Explore sample data")}
                {["partial", "ready", "blocked", "offline", "stale"].map(
                  (mode) => button(mode, () => add(mode)),
                )}
              </View>
            )}
          </>
        )}
        {tab === 4 && (
          <View style={card}>
            {title("QuotaBar · " + config.expo.version)}
            {small("Checks imthor/apps on GitHub. No quota data is sent.")}
            {lastChecked &&
              small("Last checked · " + new Date(lastChecked).toLocaleString())}
            {checking || downloading
              ? text(
                  downloading && progress && progress.progress >= 0
                    ? "Downloading… " + Math.round(progress.progress * 100) + "%"
                    : "Working…",
                )
              : button("Check for updates", () => check(true))}
            {downloading && progress && progress.progress >= 0 && (
              <View
                style={{
                  height: 6,
                  borderRadius: 99,
                  backgroundColor: c.line,
                  overflow: "hidden",
                }}
              >
                <View
                  style={{
                    height: 6,
                    width: Math.round(progress.progress * 100) + "%",
                    backgroundColor: c.accent,
                  }}
                />
              </View>
            )}
            {downloading &&
              button("Cancel download", () => native.cancelDownload?.())}
            {!!info && text(info)}
            {update && (
              <>
                {title("Version " + update.version)}
                {text(update.releaseNotes.join("\n"))}
                {small(
                  (update.sizeBytes / 1048576).toFixed(1) +
                    " MB · SHA-256 and signing key checked before installation",
                )}
                {!checking &&
                  !downloading &&
                  button(
                    apkPath ? "Install verified APK" : "Download & verify APK",
                    install,
                  )}
              </>
            )}
          </View>
        )}
      </ScrollView>
      <View
        style={{ ...row, gap: 1, backgroundColor: c.card, paddingVertical: 7 }}
      >
        {tabs.map((name, i) => (
          <Pressable
            key={name}
            onPress={() => navigate(i)}
            style={{
              flex: 1,
              alignItems: "center",
              paddingVertical: 5,
              borderRadius: 16,
              backgroundColor: tab === i ? c.accent + "18" : "transparent",
            }}
          >
            {text(
              ["⊞", "◷", "⌁", "▣", update ? "●" : "↓"][i],
              21,
              tab === i ? c.accent : c.sub,
            )}
            {text(name, 11, tab === i ? c.accent : c.sub, "600")}
          </Pressable>
        ))}
      </View>
    </SafeAreaView>
  );
}
