import { NativeModules } from "react-native";
import * as SecureStore from "expo-secure-store";
import { get, glance, migrate, problem } from "./data";
import { collect, schedule } from "./model";

const native = NativeModules.Quota;
const tokens = {};
export const forgetToken = (id) => delete tokens[id];
export async function ask(h, path) {
  if (h.id && !tokens[h.id])
    tokens[h.id] = await SecureStore.getItemAsync(h.id);
  return get(h, tokens[h.id], path);
}

// The latest snapshot of each device, and why the others gave none.
export async function snapshots(hosts) {
  const cache = {},
    failed = {};
  await Promise.all(
    hosts.map(async (h) => {
      try {
        cache[h.url] = { snapshot: await ask(h, "snapshot") };
      } catch (e) {
        failed[h.url] = problem(e);
      }
    }),
  );
  return { cache, failed };
}

// Saves the store and passes on what Android shows while the app is closed.
export function publish(store, problems) {
  const rows = collect(store.hosts, store.cache, problems),
    { reminders, pending } = schedule(
      store.selected,
      rows,
      store.notifyAll && store.muted,
    ),
    next = { ...store, selected: reminders };
  native.save(JSON.stringify(next));
  native.sync(
    JSON.stringify(pending),
    JSON.stringify({
      updated: Math.max(
        0,
        ...Object.values(next.cache).map((x) => x.snapshot.time || 0),
      ),
      appearance: next.appearance,
      reminders:
        next.hosts.length > 0 &&
        (next.notifyAll || Object.keys(reminders).length > 0),
      rows: glance(rows),
    }),
  );
  return next;
}

// While the app is in memory it owns the store, so it does the refresh itself.
let open = null;
export const setOpen = (refresh) => (open = refresh);
export async function refreshClosed() {
  if (open) return open();
  let store;
  try {
    store = migrate(JSON.parse(await native.load()));
  } catch {
    return; // Opening the app starts again.
  }
  if (!store.hosts.length) return;
  const { cache, failed } = await snapshots(store.hosts);
  if (open) return open();
  publish({ ...store, cache: { ...store.cache, ...cache } }, failed);
}
