#!/usr/bin/env bash
set -eu
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --locked
node tests/model.cjs
node tests/mobile.cjs
node tests/hub.cjs
mkdir -p build
javac -d build mobile/native/{Timing,Verified}.java tests/{Clock,Integrity}.java
java -ea -cp build app.privatequota.Clock
java -ea -cp build app.privatequota.Integrity
python3 tests/api.py
python3 tests/cli.py
target/debug/quotabar demo blocked &
server=$!
trap 'kill "$server"' EXIT
for i in {1..60};do
 if curl -fs http://127.0.0.1:8787/ >/dev/null;then break;fi
 sleep 0.1
done
kill -0 "$server"
node tests/end-to-end.cjs
python3 tests/browser.py
