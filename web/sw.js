const name = "quota-v1";
self.oninstall = (e) =>
  e.waitUntil(
    caches
      .open(name)
      .then((c) =>
        c.addAll(["/", "/style.css", "/app.js", "/model.js", "/manifest.json"]),
      ),
  );
self.onfetch = (e) => {
  if (
    ["/", "/style.css", "/app.js", "/model.js", "/manifest.json"].includes(
      new URL(e.request.url).pathname,
    ) &&
    new URL(e.request.url).origin === location.origin
  )
    e.respondWith(fetch(e.request).catch(() => caches.match(e.request)));
};
