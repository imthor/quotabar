// Serve the network copy and keep it for offline use, so an upgrade replaces the stored files.
const name = "quota-v2",
  files = [
    "/",
    "/style.css",
    "/app.js",
    "/model.js",
    "/icon.svg",
    "/manifest.json",
  ];
self.oninstall = (e) =>
  e.waitUntil(caches.open(name).then((c) => c.addAll(files)));
self.onactivate = (e) =>
  e.waitUntil(
    caches
      .keys()
      .then((all) =>
        Promise.all(all.filter((k) => k !== name).map((k) => caches.delete(k))),
      ),
  );
self.onfetch = (e) => {
  const { origin, pathname } = new URL(e.request.url);
  if (origin !== location.origin || !files.includes(pathname)) return;
  e.respondWith(
    fetch(e.request).then(
      (res) => {
        if (res.ok) {
          const copy = res.clone();
          e.waitUntil(caches.open(name).then((c) => c.put(pathname, copy)));
        }
        return res;
      },
      () => caches.match(pathname),
    ),
  );
};
