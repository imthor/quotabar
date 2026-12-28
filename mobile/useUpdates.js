import { useEffect, useRef, useState } from "react";
import { AppState, NativeEventEmitter } from "react-native";
import { endpoint, release } from "./updates";

const AGE = 6 * 60 * 60 * 1000;
// Checks for, downloads and installs new versions. `save` keeps the last answer.
export function useUpdates(native, code, save) {
  const [update, setUpdate] = useState(null),
    [info, setInfo] = useState(""),
    [busy, setBusy] = useState(""),
    [progress, setProgress] = useState(0),
    [path, setPath] = useState("");
  const meta = useRef({}),
    file = useRef(""),
    waiting = useRef(false); // For the "install unknown apps" setting.
  const keep = (value) => {
    file.current = value;
    setPath(value);
  };
  function restore(saved) {
    meta.current = saved || {};
    try {
      if (saved?.manifest) setUpdate(release(saved.manifest, code));
    } catch {
      // A damaged copy is replaced by the next check.
    }
  }
  async function check(force) {
    const last = Date.parse(meta.current.lastChecked) || 0;
    if (!force && Date.now() - last < AGE) return;
    if (force) {
      setBusy("checking");
      setInfo("");
    }
    const controller = new AbortController(),
      timer = setTimeout(() => controller.abort(), 12000);
    try {
      const headers = { Accept: "application/json" };
      if (meta.current.etag && !force)
        headers["If-None-Match"] = meta.current.etag;
      const res = await fetch(
        force ? endpoint + "?t=" + Date.now() : endpoint,
        {
          headers,
          signal: controller.signal,
        },
      );
      const next = { ...meta.current, lastChecked: new Date().toISOString() };
      let found = update;
      if (res.status !== 304 && res.status !== 404) {
        if (!res.ok) throw Error();
        const manifest = await res.json();
        found = release(manifest, code);
        if (next.manifest?.sha256 !== manifest.sha256) keep("");
        next.manifest = manifest;
        next.etag = res.headers?.get?.("etag") ?? null;
        setUpdate(found);
      }
      meta.current = next;
      save(next);
      if (force && !found) setInfo("You have the latest version");
    } catch {
      if (force) setInfo("Can't check for updates");
    } finally {
      clearTimeout(timer);
      if (force) setBusy("");
    }
  }
  async function launch() {
    if (!(await native.canRequestPackageInstalls())) {
      waiting.current = true;
      setInfo("Allow QuotaBar to install apps, then come back here");
      return native.openInstallPermissionSettings();
    }
    waiting.current = false;
    setInfo("");
    await native.installApk(file.current);
  }
  async function install() {
    if (busy) return;
    setInfo("");
    try {
      if (!file.current) {
        setProgress(0);
        setBusy("downloading");
        keep(
          await native.downloadApk(
            update.version,
            update.versionCode,
            update.sizeBytes,
            update.sha256,
          ),
        );
      }
      setBusy("");
      await launch();
    } catch (e) {
      setBusy("");
      if (e?.code !== "E_CANCELLED")
        setInfo(
          file.current
            ? "Can't open the Android installer"
            : "Can't download the update",
        );
    }
  }
  useEffect(() => {
    if (!native) return;
    native.cleanupOldApks(null).catch(() => {});
    const progress = new NativeEventEmitter(native).addListener(
      "AppUpdaterProgress",
      (e) => setProgress(Math.max(0, e.progress)),
    );
    const active = AppState.addEventListener("change", async (state) => {
      if (state !== "active" || !waiting.current) return;
      try {
        if (await native.canRequestPackageInstalls()) await launch();
      } catch {
        setInfo("Can't open the Android installer");
      }
    });
    return () => {
      progress.remove();
      active.remove();
    };
  }, []);
  return {
    update,
    info,
    busy,
    progress,
    ready: !!path,
    restore,
    check,
    install,
    cancel: () => native.cancelDownload(),
  };
}
