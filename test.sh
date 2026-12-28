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
fixture=$(mktemp -d)
export QUOTABAR_TEST_PORT=18787
export QUOTABAR_TEST_TOKEN="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
export QUOTABAR_TEST_URL="http://127.0.0.1:${QUOTABAR_TEST_PORT}"
python3 - "$fixture" "$QUOTABAR_TEST_PORT" "$QUOTABAR_TEST_TOKEN" <<'PY'
import json, sqlite3, sys, time
from pathlib import Path
root, port, tok = Path(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
(root / 'config.json').write_text(json.dumps({
    'host': 'Studio',
    'port': port,
    'clients': [tok],
    'origins': [],
    'accounts': {'Antigravity': 'Sample', 'Codex': 'Sample', 'Grok Build': 'Sample'},
}))
c = sqlite3.connect(root / 'quota.db')
c.executescript('''
  CREATE TABLE IF NOT EXISTS samples(p TEXT,a TEXT,t INTEGER,data TEXT,PRIMARY KEY(p,a,t));
  CREATE TABLE IF NOT EXISTS events(p TEXT,a TEXT,t INTEGER,id TEXT,PRIMARY KEY(p,a,id));
  CREATE INDEX IF NOT EXISTS chronological ON events(t);
''')
t = int(time.time())
for i, p in enumerate(['Antigravity', 'Codex', 'Grok Build']):
    for n in range(24, -1, -1):
        w = []
        for wid, label, left, delay in [
            ('short', '5-hour', 0, 2520),
            ('weekly', 'Weekly', [46, 0, 0][i], [212400, 187200, 352800][i]),
        ]:
            if i == 2 and wid == 'short':
                continue
            w.append({'pool': 'default', 'id': wid, 'label': label, 'left': min(left + n, 100), 'reset': t + delay})
        c.execute('INSERT OR REPLACE INTO samples VALUES(?,?,?,?)', (p, 'Sample', t - n * 300, json.dumps(w)))
    for j in range(1400):
        c.execute('INSERT OR IGNORE INTO events VALUES(?,?,?,?)', (p, 'Sample', t - ((j * 7919 + i * 1327) % 366) * 86400 - ((j * 257 + i * 917) % 72000), str(j)))
c.commit()
for name in ('codex', 'agy', 'grok'):
    f = root / name
    f.write_text('#!/bin/sh\nexec /bin/sleep 60\n')
    f.chmod(0o700)
PY
(cd "$fixture" && PATH="$fixture" exec "$OLDPWD/target/debug/quotabar") &
server=$!
trap 'kill "$server" 2>/dev/null || true; rm -rf "$fixture"' EXIT
for i in {1..60};do
 if curl -fs "$QUOTABAR_TEST_URL/" >/dev/null;then break;fi
 sleep 0.1
done
kill -0 "$server"
node tests/end-to-end.cjs
python3 tests/browser.py
