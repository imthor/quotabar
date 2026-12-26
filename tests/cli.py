"""Exercise real child-process protocol with only fixture executables on PATH."""
import json, tempfile, subprocess, socket, sys, time, os
from pathlib import Path
from urllib.request import Request,urlopen
binary=Path('target/debug/quotabar').resolve()
with tempfile.TemporaryDirectory() as directory:
    root=Path(directory)
    def executable(name,script):
        file=root/name
        file.write_text('#!'+sys.executable+'\nimport sys,json\n'+script)
        file.chmod(0o700)
    executable('codex','''
assert sys.argv[1:]==['app-server']
assert json.loads(input())['method']=='initialize'
print('{"id":1,"result":{}}',flush=True)
assert json.loads(input())['method']=='initialized'
assert json.loads(input())['method']=='account/rateLimits/read'
print('{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":99,"windowDurationMins":300}}}}',flush=True)
''')
    executable('agy','''
assert sys.argv[1:]==['usage','--json']
print('{"command":{"data":{"groups":[{"name":"A","buckets":[{"window":"weekly","id":"a","remaining_fraction":0.5}]}]}}}')
''')
    with socket.socket() as s:
        s.bind(('127.0.0.1',0))
        port=s.getsockname()[1]
    (root/'config.json').write_text(json.dumps(dict(port=port,host='Lab',clients=['x'*48],accounts={'Codex':'work','Antigravity':'home'})))
    p=subprocess.Popen([binary],cwd=root,env={**os.environ,'PATH':directory})
    try:
        for _ in range(80):
            time.sleep(.05)
            try:
                rows=json.load(urlopen(Request(f'http://127.0.0.1:{port}/api/v1/snapshot',headers={'Authorization':'Bearer '+'x'*48}),timeout=2))['data']
                if all(r['status']=='ok' for r in rows):break
            except OSError:pass
        assert [r['windows'][0]['left'] for r in rows]==[50,1]
    finally:
        p.terminate()
        p.wait()
    for event in ['Stop','Stop','Interrupt']:
        payload=json.dumps(dict(hook_event_name=event,turn_id=('a' if event=='Stop' else 'b')*32,last_assistant_message='discard_this_fixture',cwd='discard_this_fixture'))
        response=subprocess.run([binary,'codex-stop',root],input=payload,text=True,capture_output=True,check=True)
        assert json.loads(response.stdout)=={} and response.stderr==''
    import sqlite3
    with sqlite3.connect(root/'quota.db') as db:
        assert db.execute('SELECT p,a,id FROM events').fetchall()==[('Codex','work','a'*32)]
    for path in root.glob('quota.db*'):
        assert b'discard_this_fixture' not in path.read_bytes()
    pair=subprocess.run([binary,'pair','https://lab.tail123.ts.net'],cwd=root,text=True,capture_output=True,check=True)
    assert 'Pairing QR for Lab (client #0)' in pair.stdout
    assert '█' in pair.stdout
    assert 'x'*48 not in pair.stdout
