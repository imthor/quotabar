# QuotaBar release instructions

Commit using the repository's configured local Git author and committer identity. Do not use an AI agent identity or add agent co-author trailers. Check `git var GIT_AUTHOR_IDENT` and `git var GIT_COMMITTER_IDENT` before committing.

## Rust collector release

- Bump the version in Cargo.toml and Cargo.lock together; run `cargo test --locked`, `cargo fmt --check`, and `cargo package --locked`.
- Commit the reviewed changes on main and push the matching `v<version>` tag only when a release is requested. The Release workflow builds the GitHub binaries, and Publish crate to crates.io publishes the same tag via Trusted Publishing. A manual run on main only verifies the package; no registry publish occurs without a matching version tag on main.
- Verify both workflows and registry availability. Do not tag or publish merely because changes were committed.

## Android release (separate from collector)

- For every authorized Android release, follow [mobile/README.md](mobile/README.md#apk-distribution). Always distribute via `imthor/apps`, not a collector release in this repo. Never release a development-signed APK. Preserve the existing signing certificate and increment the Android version code and app version.
- Build/test and verify the signing certificate, version, package, SHA-256 and byte length. Stage via `distribution/stage.cjs` and preserve the existing hub site edits and release history.
- Publish the signed APK to `imthor/apps` with tag `quotabar-v<version>` and asset `quotabar-v<version>.apk`, then update its app page and `apps/quotabar/app-release.json` source manifest on main using the existing hub build and deployment process. Verify the public asset and generated `quotabar/v1/app.json` manifest, including checksum, version, and upgrade compatibility. Do not publish the manifest first or push unrelated changes from a dirty checkout.
- Explicit Android release authorization is required; collector releases must never trigger a mobile publication. Signing credentials stay outside the repo and logs. If missing access, report the blocker rather than generating a new key or exposing secrets.
