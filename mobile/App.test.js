jest.setTimeout(60000);
import React from "react";
import { act, create } from "react-test-renderer";
import { NativeModules, Text } from "react-native";
jest.mock("react-native-safe-area-context", () => ({
  SafeAreaProvider: "View",
  SafeAreaView: "View",
}));
jest.mock("expo-secure-store", () => ({}));
jest.mock("expo-status-bar", () => ({ StatusBar: "View" }));
NativeModules.Quota = {
  load: async () => "{}",
  save: jest.fn(),
  sync: jest.fn(),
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
  await tap("Updates");
  global.fetch = jest.fn(async () => ({ status: 404 }));
  await tap("Check for updates");
  expect(has("No release published yet")).toBe(true);
  expect(global.fetch.mock.calls[0][0]).toEqual(
    "https://imthor.github.io/apps/ai-usage-tracker/v1/app.json",
  );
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
  NativeModules.Quota.update = jest.fn(async () => "Verified");
  await tap("Check for updates");
  expect(has("New quota cards")).toBe(true);
  expect(NativeModules.Quota.update).not.toHaveBeenCalled();
  await tap("Download & verify APK");
  expect(NativeModules.Quota.update).toHaveBeenCalledWith(
    "1.0.0",
    2,
    1234,
    manifest.sha256,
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
