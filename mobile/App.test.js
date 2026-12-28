jest.setTimeout(60000);
import React from "react";
import { act, create } from "react-test-renderer";
import {
  Appearance,
  BackHandler,
  Linking,
  NativeModules,
  Text,
} from "react-native";
jest.mock("react-native-safe-area-context", () => ({
  SafeAreaProvider: "View",
  SafeAreaView: "View",
}));
jest.mock("expo-secure-store", () => ({
  setItemAsync: jest.fn(async () => {}),
  getItemAsync: jest.fn(async () => "t".repeat(48)),
  deleteItemAsync: jest.fn(async () => {}),
}));
jest.mock("expo-camera", () => ({
  CameraView: "CameraView",
  useCameraPermissions: () => [
    { granted: true },
    jest.fn(async () => ({ granted: true })),
  ],
}));
jest.mock("expo-status-bar", () => ({ StatusBar: "View" }));
const { sample } = require("./model");
const native = (NativeModules.Quota = {
  addListener: jest.fn(),
  removeListeners: jest.fn(),
  load: async () => "{}",
  save: jest.fn(),
  sync: jest.fn(),
  canScheduleExactAlarms: jest.fn(async () => false),
  openAlarmSettings: jest.fn(),
  setDarkBars: jest.fn(),
  cleanupOldApks: jest.fn(async () => true),
  canRequestPackageInstalls: jest.fn(async () => true),
  openInstallPermissionSettings: jest.fn(async () => true),
  installApk: jest.fn(async () => true),
  downloadApk: jest.fn(async () => "/cache/verified/quotabar-v1.0.0.apk"),
  cancelDownload: jest.fn(),
});
const App = require("./App").default;
const { refreshClosed } = require("./refresh");
global.IS_REACT_ACT_ENVIRONMENT = true;

const url = "https://studio.tail123.ts.net",
  code =
    "privatequota://pair?url=" +
    encodeURIComponent(url) +
    "&token=" +
    "t".repeat(48);
const manifest = {
  schemaVersion: 1,
  version: "1.0.0",
  versionCode: 9,
  minSupportedVersionCode: 1,
  releaseNotes: ["New quota cards"],
  sizeBytes: 12345678,
  sha256: "a".repeat(64),
  apkUrl:
    "https://github.com/imthor/apps/releases/download/quotabar-v1.0.0/quotabar-v1.0.0.apk",
};
// The collector and the release site.
let status, release, requests;
beforeEach(() => {
  status = 200;
  release = { ok: false, status: 404 };
  requests = [];
  jest.clearAllMocks();
  view = null;
  jest.spyOn(Linking, "getInitialURL").mockResolvedValue(null);
  global.fetch = jest.fn(async (address) => {
    if (!address.startsWith(url)) return release;
    const path = address.split("/api/v1/")[1];
    requests.push(path);
    return {
      ok: status === 200,
      status,
      json: async () => ({ ...sample(path), host: "Studio" }),
    };
  });
});

let view;
const text = (node) =>
  typeof node === "string"
    ? node
    : []
        .concat(node?.children || [])
        .map(text)
        .join("");
const all = () => view.root.findAllByType(Text).map(text);
const has = (s) => all().some((t) => t.includes(s));
const settle = (fn) => act(async () => void (await fn?.()));
async function open(saved = {}) {
  native.load = async () => JSON.stringify(saved);
  await settle(() => {
    view = create(<App />);
  });
}
async function tap(s) {
  let b = view.root.findAllByType(Text).find((t) => text(t) === s);
  while (b && !b.props.onPress) b = b.parent;
  if (!b) throw Error("Missing control " + s + " in " + all().join(" / "));
  await settle(() => b.props.onPress());
}
const scan = async (data = code) => {
  await tap("Scan code");
  const camera = view.root.findByType("CameraView");
  await settle(() => camera.props.onBarcodeScanned({ data }));
};
const saved = () => JSON.parse(native.save.mock.calls.at(-1)[0]);
const alarms = () => JSON.parse(native.sync.mock.calls.at(-1)[0]);
afterEach(() => settle(() => view?.unmount()));

test("sample data: quotas, history, reminders, activity", async () => {
  await open();
  expect(has("Connect to QuotaBar")).toBe(true);
  await tap("Explore sample data");
  expect(has("Codex is out until")).toBe(true);
  expect(has("76%")).toBe(true);
  await tap("Codex");
  expect(has("resets in")).toBe(true);
  await tap("24 hours");
  expect(has("No history")).toBe(false);
  await tap("Notify me when it resets");
  expect(alarms()).toHaveLength(1);
  expect(alarms()[0].title).toBe("Codex 5-hour (sample)");
  await tap("Allow exact alarms");
  expect(native.openAlarmSettings).toHaveBeenCalled();
  await tap("Notify me when it resets");
  expect(alarms()).toEqual([]);
  const widget = JSON.parse(native.sync.mock.calls.at(-1)[1]);
  expect(widget.rows[0]).toMatchObject({ name: "Claude", percent: "70%" });
  expect(widget.reminders).toBe(false);
  expect(widget.updated).toBeGreaterThan(0);

  // Android's back button leaves the tool, then the app.
  let handled;
  await settle(() => (handled = BackHandler.mockPressBack?.()));
  if (BackHandler.mockPressBack) expect(has("Codex is out until")).toBe(true);
  else await tap("Quotas");

  await tap("Activity");
  expect(has("runs in the last 12 weeks")).toBe(true);
  expect(has("By model")).toBe(true);
  await tap("1 year");
  expect(has("in the last year")).toBe(true);
  await tap("Codex");
  expect(has("Opus")).toBe(false);
  const day = view.root.findAll(
    (n) => / runs? on /.test(n.props.accessibilityLabel) && n.props.onPress,
  )[0];
  await settle(() => day.props.onPress());
  expect(has("By hour on")).toBe(true);
  await tap("Show all days");
  await tap("Devices");
  await tap("Remove");
  expect(has("Connect to QuotaBar")).toBe(true);
});

test("pairing checks the device first and asks only for what is shown", async () => {
  await open();
  await scan("https://example.com");
  expect(has("isn't a QuotaBar code")).toBe(true);
  status = 401;
  await scan();
  expect(has("Token rejected")).toBe(true);
  expect(native.save.mock.calls.some(([s]) => s.includes(url))).toBe(false);
  status = 200;
  requests = [];
  await scan();
  expect(has("Codex is out until")).toBe(true);
  expect(requests).toEqual(["snapshot"]);
  expect(saved().hosts[0].url).toBe(url);
  expect(JSON.stringify(saved())).not.toContain("t".repeat(48));
  await tap("Codex");
  expect(requests.filter((r) => r.startsWith("series?"))).toHaveLength(2);
  await tap("Activity");
  expect(requests.at(-1)).toBe("runs");
  await tap("Devices");
  expect(has(url)).toBe(true);
  await scan();
  expect(has("already added")).toBe(true);
  expect(view.root.findAllByType("CameraView")).toHaveLength(0);
  await tap("Enter an address instead");
  await tap("Add device");
  expect(has("Enter an address like")).toBe(true);
});

test("data from version 0.1.0 opens, and an offline device keeps its quotas", async () => {
  status = 500;
  await open({
    hosts: [{ url, id: "quota.1" }],
    cache: {
      [url]: {
        ...sample("snapshot"),
        host: "Studio",
        events: [],
        history: [],
        offline: true,
      },
    },
    selected: {},
  });
  expect(has("Studio is offline")).toBe(true);
  expect(has("76%")).toBe(true);
  expect(saved().cache[url].history).toBeUndefined();
  await tap("Activity");
  expect(has("Can't load runs")).toBe(true);
});

test("updates are found, downloaded once and handed to Android", async () => {
  await open();
  await tap("Settings");
  expect(has("Version 0.3.0")).toBe(true);
  await tap("Check for updates");
  expect(has("You have the latest version")).toBe(true);
  release = { ok: true, status: 200, json: async () => manifest };
  await tap("Check for updates");
  expect(has("New quota cards")).toBe(true);
  expect(native.downloadApk).not.toHaveBeenCalled();
  native.canRequestPackageInstalls.mockResolvedValueOnce(false);
  await tap("Download update (12 MB)");
  expect(native.downloadApk).toHaveBeenCalledWith(
    "1.0.0",
    9,
    12345678,
    manifest.sha256,
  );
  expect(native.openInstallPermissionSettings).toHaveBeenCalled();
  await tap("Install update");
  expect(native.downloadApk).toHaveBeenCalledTimes(1);
  expect(native.installApk).toHaveBeenCalledWith(
    "/cache/verified/quotabar-v1.0.0.apk",
  );
  expect(saved().updateMeta.manifest.version).toBe("1.0.0");
  await tap("Devices");
  await tap("Explore sample data");
  expect(has("Update QuotaBar to 1.0.0")).toBe(true);
  expect(saved().updateMeta.manifest.version).toBe("1.0.0");
});

test("appearance is applied, kept and restored", async () => {
  const set = jest
    .spyOn(Appearance, "setColorScheme")
    .mockImplementation(() => {});
  await open();
  expect(set).not.toHaveBeenCalled();
  await tap("Settings");
  await tap("Dark");
  expect(set).toHaveBeenLastCalledWith("dark");
  expect(saved().appearance).toBe("dark");
  await tap("System");
  expect(set).toHaveBeenLastCalledWith(null);
  await settle(() => view.unmount());
  await open({ appearance: "light" });
  expect(set).toHaveBeenLastCalledWith("light");
  set.mockRestore();
});

test("one switch covers every used limit, with exceptions", async () => {
  await open({ hosts: [{ url: "sample" }] });
  await tap("Settings");
  await tap("Notify me when any quota resets");
  const titles = () => alarms().map((a) => a.title.split(" (")[0]);
  expect(titles()).toEqual([
    "Claude 5-hour",
    "Claude Weekly",
    "Codex 5-hour",
    "Codex Weekly",
    "Grok Build Weekly",
  ]);
  await tap("Quotas");
  await tap("Grok Build");
  await tap("Notify me when it resets");
  expect(titles()).not.toContain("Grok Build Weekly");
  await tap("Notify me when it resets");
  expect(titles()).toContain("Grok Build Weekly");
  await tap("Settings");
  await tap("Notify me when any quota resets");
  expect(alarms()).toEqual([]);
  expect(saved().selected).toEqual({});
});

test("a tap on the widget opens that tool", async () => {
  Linking.getInitialURL.mockResolvedValue(
    "privatequota://tool?key=" +
      encodeURIComponent(JSON.stringify(["Codex", "sample", "default"])),
  );
  await open({ hosts: [{ url: "sample" }] });
  expect(has("Notify me when it resets")).toBe(true);
  expect(has("Codex")).toBe(true);
});

test("quotas refresh while the app is closed", async () => {
  native.load = async () =>
    JSON.stringify({ hosts: [{ url, id: "quota.1" }], notifyAll: true });
  await refreshClosed();
  expect(requests).toEqual(["snapshot"]);
  expect(saved().cache[url].snapshot.host).toBe("Studio");
  expect(alarms()).toHaveLength(5);
  status = 500;
  native.load = async () => JSON.stringify(saved());
  await refreshClosed();
  const widget = JSON.parse(native.sync.mock.calls.at(-1)[1]);
  expect(widget.rows[0]).toMatchObject({ percent: "70%", level: "old" });
  expect(alarms()).toHaveLength(5);
  // With the app in memory, the app itself refreshes.
  status = 200;
  await open({ hosts: [{ url, id: "quota.1" }] });
  requests = [];
  await settle(refreshClosed);
  expect(requests).toEqual(["snapshot"]);
});

test("a manifest pointing elsewhere is refused", async () => {
  await open();
  await tap("Settings");
  release = {
    ok: true,
    status: 200,
    json: async () => ({ ...manifest, apkUrl: "https://example.com/app.apk" }),
  };
  await tap("Check for updates");
  expect(has("Can't check for updates")).toBe(true);
  expect(has("Download update")).toBe(false);
});
