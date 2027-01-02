import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Alert,
  AppState,
  Appearance,
  BackHandler,
  KeyboardAvoidingView,
  Linking,
  NativeModules,
  PermissionsAndroid,
  Platform,
  Pressable,
  RefreshControl,
  ScrollView,
  View,
  useColorScheme,
} from "react-native";
import { SafeAreaProvider, SafeAreaView } from "react-native-safe-area-context";
import * as SecureStore from "expo-secure-store";
import { StatusBar } from "expo-status-bar";
import {
  ADDRESS,
  address,
  get,
  loadRuns,
  loadSeries,
  migrate,
  problem,
} from "./data";
import { collect, key, lines, mergeRuns, now, reminder } from "./model";
import { ask, forgetToken, publish, setOpen, snapshots } from "./refresh";
import { Activity } from "./Activity";
import { Devices } from "./Devices";
import { Quotas, Tool } from "./Quotas";
import { Settings } from "./Settings";
import { useUpdates } from "./useUpdates";
import {
  Icon,
  Link,
  PADDING,
  Small,
  Theme,
  Txt,
  palettes,
  row,
  useTheme,
} from "./ui";
import config from "./app.json";

const native = NativeModules.Quota;
const { version, android } = config.expo;
const MAX_AGE = 300; // The collector polls this often, in seconds.
const tabs = {
  quotas: "Quotas",
  activity: "Activity",
  devices: "Devices",
  settings: "Settings",
};
// Applies to the whole app, including Android's own dialogs.
const applyAppearance = (value) =>
  Appearance.setColorScheme(value === "system" ? null : value);

export default function App() {
  const dark = useColorScheme() === "dark";
  useEffect(() => {
    native?.setDarkBars(dark);
  }, [dark]);
  return (
    <SafeAreaProvider>
      <Theme.Provider value={dark ? palettes.dark : palettes.light}>
        <StatusBar style={dark ? "light" : "dark"} />
        {native ? (
          <Dashboard />
        ) : (
          <SafeAreaView>
            <Txt>Expo Go can't run QuotaBar. Use npm run android.</Txt>
          </SafeAreaView>
        )}
      </Theme.Provider>
    </SafeAreaProvider>
  );
}

function Dashboard() {
  const c = useTheme();
  const [store, setStore] = useState(null), // What the phone keeps between launches.
    [problems, setProblems] = useState({}), // "offline" or "denied" per device address.
    [phase, setPhase] = useState({}), // "ok" or "pending" per device, this session only.
    [time, tick] = useState(now),
    [page, setPage] = useState("quotas"),
    [tool, setTool] = useState(""),
    [days, setDays] = useState(7),
    [series, setSeries] = useState({}), // Chart points per window and range.
    [pulling, setPulling] = useState(false),
    [loading, setLoading] = useState(true),
    [runsFailed, setRunsFailed] = useState(false),
    [late, setLate] = useState(false);
  const latest = useRef({ store: null, problems: {}, series: {}, phase: {} }),
    sources = useRef({}), // Runs per device address, before merging.
    times = useRef({ refresh: 0, runs: 0 }),
    running = useRef(null),
    scroll = useRef(null);

  function commit(change) {
    const next = publish(
      { ...latest.current.store, ...change },
      latest.current.problems,
    );
    latest.current.store = next;
    setStore(next);
  }
  const updates = useUpdates(native, android.versionCode, (updateMeta) => {
    latest.current.store = { ...latest.current.store, updateMeta };
    native.save(JSON.stringify(latest.current.store));
  });
  function markPhase(next) {
    latest.current.phase = next;
    setPhase(next);
  }
  function refresh() {
    running.current ||= (async () => {
      const waiting = { ...latest.current.phase };
      let started = false;
      for (const h of latest.current.store.hosts) {
        if (waiting[h.url] === "ok") continue;
        waiting[h.url] = "pending";
        started = true;
      }
      if (started) markPhase(waiting);
      const { cache, failed } = await snapshots(latest.current.store.hosts);
      // A device may have been added or removed meanwhile.
      const { store, problems } = latest.current,
        merged = { ...store.cache },
        trouble = { ...problems },
        done = { ...latest.current.phase };
      for (const h of store.hosts) {
        if (cache[h.url]) {
          merged[h.url] = cache[h.url];
          delete trouble[h.url];
          done[h.url] = "ok";
        } else if (failed[h.url]) {
          trouble[h.url] = failed[h.url];
          delete done[h.url];
        }
      }
      for (const url of Object.keys(done))
        if (!store.hosts.some((h) => h.url === url)) delete done[url];
      latest.current.problems = trouble;
      times.current.refresh = now();
      markPhase(done);
      setProblems(trouble);
      setLoading(false);
      tick(now());
      commit({ cache: merged });
    })().finally(() => {
      running.current = null;
    });
    return running.current;
  }
  async function fetchRuns(force) {
    if (!force && now() - times.current.runs < MAX_AGE) return;
    times.current.runs = now();
    const hosts = latest.current.store.hosts;
    const runs = await loadRuns(hosts, sources.current, ask);
    if (hosts !== latest.current.store.hosts) return;
    setRunsFailed(!runs);
    if (runs) commit({ runs });
    else times.current.runs = 0;
  }
  async function fetchSeries(force) {
    const { hosts, cache } = latest.current.store,
      line = lines(collect(hosts, cache, latest.current.problems)).find(
        (l) => l.key === tool,
      );
    await Promise.all(
      (line?.windows || []).map(async (w) => {
        const id = key(w.key, days),
          old = latest.current.series[id];
        if (!force && old && now() - old.at < MAX_AGE) return;
        const { points, error } = await loadSeries(
          hosts,
          cache,
          line.r,
          w,
          days,
          ask,
        );
        if (error && !points.length && old?.points.length) return;
        const end = now();
        latest.current.series = {
          ...latest.current.series,
          [id]: { at: error ? 0 : end, end, points, error },
        };
        setSeries(latest.current.series);
      }),
    );
  }
  // Fetch only what the open page needs.
  const loadPage = (force) =>
    page === "activity"
      ? fetchRuns(force)
      : page === "quotas" && tool
        ? fetchSeries(force)
        : undefined;
  const reload = useRef(loadPage);
  reload.current = loadPage;
  const ready = !!store;
  useEffect(() => {
    if (ready) loadPage();
  }, [ready, page, tool, days]);

  useEffect(() => {
    const wake = () => {
      native.canScheduleExactAlarms().then((ok) => setLate(!ok));
      if (!latest.current.store) return;
      tick(now());
      if (now() - times.current.refresh > 60)
        refresh().then(() => reload.current());
      updates.check(false);
    };
    native.load().then((raw) => {
      let saved = {};
      try {
        saved = JSON.parse(raw);
      } catch {
        // Start again rather than fail on every launch.
      }
      const { updateMeta, ...rest } = migrate(saved);
      updates.restore(updateMeta);
      latest.current.store = { ...rest, updateMeta };
      if (rest.appearance !== "system") applyAppearance(rest.appearance);
      setStore(latest.current.store);
      setOpen(refresh);
      wake();
    });
    const active = () => AppState.currentState === "active";
    const clock = setInterval(() => active() && tick(now()), 30000),
      poll = setInterval(() => {
        if (active() && latest.current.store)
          refresh().then(() => reload.current());
      }, MAX_AGE * 1000),
      sub = AppState.addEventListener("change", (state) => {
        if (state === "active") wake();
      });
    return () => {
      clearInterval(clock);
      clearInterval(poll);
      sub.remove();
      setOpen(null);
    };
  }, []);
  // The widget opens the page of the tool that was tapped.
  useEffect(() => {
    const show = (url) => {
      const id = url?.match(/^privatequota:\/\/tool\?key=(.+)$/)?.[1];
      if (!id) return;
      try {
        open("quotas", decodeURIComponent(id));
      } catch {
        // Not a link from the widget.
      }
    };
    Linking.getInitialURL().then(show);
    const sub = Linking.addEventListener("url", (e) => show(e.url));
    return () => sub.remove();
  }, []);

  function open(nextPage, nextTool = "") {
    setPage(nextPage);
    setTool(nextTool);
    scroll.current?.scrollTo({ y: 0, animated: false });
  }
  const connected = !!store?.hosts.length;
  useEffect(() => {
    const sub = BackHandler.addEventListener("hardwareBackPress", () => {
      const home = connected ? "quotas" : "devices";
      if (page === home && !tool) return false;
      if (!connected && page !== "settings") return false;
      open(home);
      return true;
    });
    return () => sub.remove();
  }, [connected, page, tool]);

  // Returns an error message, or nothing once the device is added.
  async function add({ url, token }) {
    const h = { url: address(url), id: "quota." + Date.now() };
    if (!ADDRESS.test(h.url))
      return "Enter an address like https://device.tailnet.ts.net";
    const added = () =>
      latest.current.store.hosts.some((x) => x.url === h.url) &&
      "This device is already added";
    if (added()) return added();
    if (!token.trim()) return "Enter a token";
    let snapshot;
    try {
      snapshot = await get(h, token.trim(), "snapshot");
    } catch (e) {
      return problem(e) === "denied"
        ? "Token rejected"
        : "Can't reach this address. Check that Tailscale is on.";
    }
    if (added()) return added();
    try {
      await SecureStore.setItemAsync(h.id, token.trim());
    } catch {
      return "Can't save the token on this phone";
    }
    const { sample, ...cache } = latest.current.store.cache,
      hosts = latest.current.store.hosts.filter((x) => x.url !== "sample");
    delete sources.current.sample;
    times.current = { refresh: now(), runs: 0 };
    const checked = { ...latest.current.phase, [h.url]: "ok" };
    delete checked.sample;
    markPhase(checked);
    setLoading(false);
    commit({
      hosts: [...hosts, h],
      cache: { ...cache, [h.url]: { snapshot } },
      ...(sample && { runs: null, selected: {}, muted: {} }),
    });
    open("quotas");
  }
  async function remove(h) {
    const { [h.url]: _, ...cache } = latest.current.store.cache,
      hosts = latest.current.store.hosts.filter((x) => x !== h);
    delete sources.current[h.url];
    forgetToken(h.id);
    delete latest.current.problems[h.url];
    const left = { ...latest.current.phase };
    delete left[h.url];
    markPhase(left);
    times.current.runs = 0;
    const keys = new Set(
      collect(hosts, cache, {}).flatMap((r) => r.windows.map((w) => w.key)),
    );
    commit({
      hosts,
      cache,
      runs: Object.keys(sources.current).length
        ? mergeRuns(sources.current)
        : null,
      selected: Object.fromEntries(
        Object.entries(latest.current.store.selected).filter(([id]) =>
          keys.has(id),
        ),
      ),
    });
    if (h.id) await SecureStore.deleteItemAsync(h.id).catch(() => {});
  }
  async function allowed() {
    const needed = Platform.Version >= 33; // Android 13
    if (
      !needed ||
      (await PermissionsAndroid.request(
        PermissionsAndroid.PERMISSIONS.POST_NOTIFICATIONS,
      )) === "granted"
    )
      return true;
    Alert.alert(
      "Notifications are off",
      "Allow notifications for QuotaBar in Android settings.",
      [
        { text: "Cancel", style: "cancel" },
        { text: "Open settings", onPress: () => Linking.openSettings() },
      ],
    );
    return false;
  }
  async function notify(r, w, on) {
    if (on && !(await allowed())) return;
    const selected = { ...latest.current.store.selected },
      muted = { ...latest.current.store.muted };
    if (on) {
      selected[w.key] = reminder(r, w);
      delete muted[w.key];
    } else {
      delete selected[w.key];
      if (latest.current.store.notifyAll) muted[w.key] = true;
    }
    commit({ selected, muted });
  }
  async function notifyAll(on) {
    if (on && !(await allowed())) return;
    commit({
      notifyAll: on,
      muted: {},
      ...(!on && { selected: {} }),
    });
  }
  async function pull() {
    setPulling(true);
    await refresh();
    await reload.current(true);
    setPulling(false);
  }

  const rows = useMemo(
    () => (store ? collect(store.hosts, store.cache, problems) : []),
    [store, problems, time],
  );
  const background = { flex: 1, backgroundColor: c.bg };
  if (!store) return <View style={background} />;
  const name = (h) =>
    h.url === "sample"
      ? "Sample data"
      : store.cache[h.url]?.snapshot.host || h.url;
  const shown = connected || page === "settings" ? page : "devices",
    line = tool && lines(rows).find((l) => l.key === tool);
  const troubles = (
    <>
      {store.hosts
        .filter((h) => problems[h.url])
        .map((h) =>
          problems[h.url] === "denied" ? (
            <View key={h.url}>
              <Small>{name(h)} rejected its token.</Small>
              <Link label="Open Devices" onPress={() => open("devices")} />
            </View>
          ) : (
            <Small key={h.url}>{name(h)} is offline</Small>
          ),
        )}
      {!!updates.update && (
        <Link
          label={
            updates.update.required
              ? "This version is no longer supported. Update QuotaBar"
              : `Update QuotaBar to ${updates.update.version}`
          }
          onPress={() => open("settings")}
        />
      )}
    </>
  );
  return (
    <SafeAreaView style={background}>
      <KeyboardAvoidingView behavior="padding" style={{ flex: 1 }}>
        <ScrollView
          ref={scroll}
          keyboardShouldPersistTaps="handled"
          contentContainerStyle={{ padding: PADDING, paddingBottom: 40 }}
          refreshControl={
            <RefreshControl
              enabled={connected}
              refreshing={pulling}
              onRefresh={pull}
              colors={[c.accent]}
              progressBackgroundColor={c.hover}
            />
          }
        >
          {shown === "devices" ? (
            <Devices
              hosts={store.hosts}
              name={name}
              problems={problems}
              phase={phase}
              onAdd={add}
              onRemove={remove}
              onSample={() => {
                commit({ hosts: [{ url: "sample" }] });
                open("quotas");
                refresh();
              }}
            />
          ) : shown === "settings" ? (
            <Settings
              appearance={store.appearance}
              onAppearance={(appearance) => {
                applyAppearance(appearance);
                commit({ appearance });
              }}
              notifyAll={store.notifyAll}
              onNotifyAll={notifyAll}
              late={late}
              onAllowExact={() => native.openAlarmSettings()}
              version={version}
              updates={updates}
            />
          ) : shown === "activity" ? (
            <Activity runs={store.runs} failed={runsFailed} />
          ) : line ? (
            <Tool
              line={line}
              days={days}
              onDays={setDays}
              series={(w, n) => series[key(w.key, n)]}
              notified={(w) =>
                store.notifyAll ? !store.muted[w.key] : !!store.selected[w.key]
              }
              onAlert={notify}
              late={late}
              onAllowExact={() => native.openAlarmSettings()}
              onBack={() => open("quotas")}
            />
          ) : (
            <Quotas
              rows={rows}
              loading={loading}
              troubles={troubles}
              onOpen={(id) => open("quotas", id)}
            />
          )}
        </ScrollView>
      </KeyboardAvoidingView>
      <View
        accessibilityRole="tablist"
        style={{ ...row, borderTopWidth: 1, borderColor: c.line }}
      >
        {Object.entries(tabs)
          .filter(([id]) => connected || id === "devices" || id === "settings")
          .map(([id, label]) => {
            const on = shown === id,
              color = on ? c.accent : c.sub;
            return (
              <Pressable
                key={id}
                accessibilityRole="tab"
                accessibilityState={{ selected: on }}
                onPress={() => open(id)}
                style={{
                  flex: 1,
                  height: 60,
                  gap: 4,
                  alignItems: "center",
                  justifyContent: "center",
                }}
              >
                <Icon name={id} size={22} color={color} />
                <Txt size={12} color={color}>
                  {label}
                </Txt>
              </Pressable>
            );
          })}
      </View>
    </SafeAreaView>
  );
}
