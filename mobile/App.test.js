jest.setTimeout(60000);
import React from "react";
import { act, create } from "react-test-renderer";
import { NativeModules, Text } from "react-native";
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
  useCameraPermissions: () => [{ granted: true }, jest.fn(async () => ({ granted: true }))],
}));
jest.mock("expo-status-bar", () => ({ StatusBar: "View" }));
NativeModules.Quota = {
  load: async () => "{}",
  save: jest.fn(),
  sync: jest.fn(),
  cleanupOldApks: jest.fn(async () => true),
  canRequestPackageInstalls: jest.fn(async () => true),
  openInstallPermissionSettings: jest.fn(async () => true),
  installApk: jest.fn(async () => true),
  cancelDownload: jest.fn(),
};
const App = require("./App").default;
global.IS_REACT_ACT_ENVIRONMENT = true;
test("launch, sample, navigate, review history, forget and check updates", async () => {
  let view;
  await act(async () => {
    view = create(<App />);
  });
  const has = (s) =>
    view.root
      .findAllByType(Text)
      .some((t) => String(t.props.children).includes(s));
  const tap = async (s) =>
    act(async () => {
      let b = view.root.findAllByType(Text).find((t) => t.props.children === s);
      while (b && !b.props.onPress) b = b.parent;
      if (!b) throw Error("Missing control " + s);
      await b.props.onPress();
    });
  expect(has("Explore sample data")).toBe(true);
  await tap("blocked");
  expect(has("All tools waiting")).toBe(true);
  await tap("5-hour");
  expect(has("Estimated quota burn")).toBe(true);
  await tap("Resets");
  expect(has("Alarm permissions")).toBe(true);
  await tap("Activity");
  expect(has("Cooking activity")).toBe(true);
  await tap("Devices");
  await tap("Forget device");
  expect(has("Explore sample data")).toBe(true);
  await tap("Scan QR code");
  const camera = view.root.findByType("CameraView");
  global.fetch = jest.fn(async () => ({
    ok: true,
    json: async () => ({ schema: 1, host: "Studio", data: [] }),
  }));
  await act(async () => {
    camera.props.onBarcodeScanned({
      data:
        "privatequota://pair?url=https%3A%2F%2Fstudio.tail123.ts.net&token=" +
        "t".repeat(48),
    });
  });
  await tap("Devices");
  expect(has("https://studio.tail123.ts.net")).toBe(true);
  // Duplicate QR scan should cleanly close the scanner instead of leaving CameraView frozen.
  await tap("Scan QR code");
  const dupCam = view.root.findByType("CameraView");
  await act(async () => {
    dupCam.props.onBarcodeScanned({
      data:
        "privatequota://pair?url=https%3A%2F%2Fstudio.tail123.ts.net&token=" +
        "t".repeat(48),
    });
  });
  expect(view.root.findAllByType("CameraView").length).toBe(0);
  await tap("Forget device");
  await tap("Updates");
  global.fetch = jest.fn(async () => ({ status: 404 }));
  await tap("Check for updates");
  expect(has("No release published yet")).toBe(true);
  expect(global.fetch.mock.calls[0][0]).toMatch(
    /^https:\/\/imthor\.github\.io\/apps\/ai-usage-tracker\/v1\/app\.json(\?t=\d+)?$/,
  );
  // Adding and forgetting a device should preserve persisted updateMeta.
  await tap("Devices");
  await tap("ready");
  let savedAfterAdd = JSON.parse(
    NativeModules.Quota.save.mock.calls[
      NativeModules.Quota.save.mock.calls.length - 1
    ][0],
  );
  expect(savedAfterAdd.updateMeta?.lastChecked).toBeTruthy();
  await tap("Devices");
  await tap("Forget device");
  let savedAfterForget = JSON.parse(
    NativeModules.Quota.save.mock.calls[
      NativeModules.Quota.save.mock.calls.length - 1
    ][0],
  );
  expect(savedAfterForget.updateMeta?.lastChecked).toBeTruthy();
  await tap("Updates");
  const manifest = {
    schemaVersion: 1,
    version: "1.0.0",
    versionCode: 2,
    minSupportedVersionCode: 1,
    releaseNotes: ["New quota cards"],
    sizeBytes: 1234,
    sha256: "a".repeat(64),
    apkUrl:
      "https://github.com/imthor/apps/releases/download/ai-usage-tracker-v1.0.0/ai-usage-tracker-v1.0.0.apk",
  };
  global.fetch.mockResolvedValue({ ok: true, json: async () => manifest });
  NativeModules.Quota.downloadApk = jest.fn(
    async () => "/cache/verified/ai-usage-tracker-v1.0.0.apk",
  );
  await tap("Check for updates");
  expect(has("New quota cards")).toBe(true);
  expect(NativeModules.Quota.downloadApk).not.toHaveBeenCalled();
  await tap("Download & verify APK");
  expect(NativeModules.Quota.downloadApk).toHaveBeenCalledWith(
    "1.0.0",
    2,
    1234,
    manifest.sha256,
  );
  expect(NativeModules.Quota.installApk).toHaveBeenCalledWith(
    "/cache/verified/ai-usage-tracker-v1.0.0.apk",
  );
  global.fetch.mockResolvedValue({
    ok: true,
    json: async () => ({ ...manifest, apkUrl: "https://example.com/app.apk" }),
  });
  await tap("Check for updates");
  expect(has("Unable to verify")).toBe(true);
  expect(has("Download & verify APK")).toBe(false);
  await act(async () => view.unmount());
});
