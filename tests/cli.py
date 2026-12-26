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

# Exercise setup, default data dir fallback, zero-arg pair, and uninstall in an isolated HOME.
with tempfile.TemporaryDirectory() as sandbox:
    base=Path(sandbox)
    fake_home=base/'home'
    fake_bin=base/'bin'
    empty_cwd=base/'cwd'
    fake_home.mkdir()
    fake_bin.mkdir()
    empty_cwd.mkdir()
    log_file=base/'calls.log'
    serve_state=base/'serve_target.txt'

    def bin_script(name,body):
        f=fake_bin/name
        f.write_text('#!'+sys.executable+'\nimport sys,json,pathlib\n'+body)
        f.chmod(0o700)

    bin_script('codex','sys.exit(0)\n')
    bin_script('agy','sys.exit(0)\n')
    bin_script('hostname','print("TestBox.local")\n')
    bin_script('launchctl',f'''
with open({str(log_file)!r},'a') as f:
    f.write('launchctl ' + ' '.join(sys.argv[1:]) + '\\n')
''')
    bin_script('systemctl',f'''
with open({str(log_file)!r},'a') as f:
    f.write('systemctl ' + ' '.join(sys.argv[1:]) + '\\n')
''')
    bin_script('tailscale',f'''
state=pathlib.Path({str(serve_state)!r})
with open({str(log_file)!r},'a') as f:
    f.write('tailscale ' + ' '.join(sys.argv[1:]) + '\\n')
args=sys.argv[1:]
if args==['status','--json']:
    print(json.dumps({{"BackendState":"Running","Self":{{"DNSName":"Studio.Tail999.ts.net."}}}}))
elif args==['serve','status','--json']:
    if state.exists() and state.read_text().strip():
        target=state.read_text().strip()
        print(json.dumps({{"Web":{{"studio.tail999.ts.net:443":{{"Handlers":{{"/":{{"Proxy":target}}}}}}}}}}))
    else:
        print('{{}}')
elif len(args)==3 and args[:2]==['serve','--bg']:
    state.write_text(args[2])
elif args==['serve','--https=443','off']:
    state.unlink(missing_ok=True)
else:
    sys.stderr.write('unexpected tailscale args: ' + str(args))
    sys.exit(1)
''')

    env={**os.environ,'HOME':str(fake_home),'PATH':str(fake_bin)}
    data_dir=fake_home/'.local'/'share'/'quotabar'
    cfg_path=data_dir/'config.json'

    # 1. quotabar setup creates private dir, config.json, and background service.
    setup_res=subprocess.run([binary,'setup'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Created config:' in setup_res.stdout
    assert (data_dir.stat().st_mode & 0o777)==0o700
    assert (cfg_path.stat().st_mode & 0o777)==0o600
    cfg=json.loads(cfg_path.read_text())
    assert cfg['host']=='TestBox'
    assert cfg['port']==8787
    assert len(cfg['clients'])==2 and all(len(t)==64 for t in cfg['clients'])
    assert set(cfg['accounts'].keys())=={'Codex','Antigravity'}
    if sys.platform=='darwin':
        plist=fake_home/'Library'/'LaunchAgents'/'app.privatequota.plist'
        assert plist.is_file()
        assert str(data_dir) in plist.read_text()
        assert 'launchctl bootstrap gui/' in log_file.read_text()
    elif sys.platform.startswith('linux'):
        unit=fake_home/'.config'/'systemd'/'user'/'quotabar.service'
        assert unit.is_file()
        assert str(data_dir) in unit.read_text()
        assert 'systemctl --user enable --now quotabar.service' in log_file.read_text()

    # 2. Re-running quotabar setup preserves existing config.json tokens.
    setup_again=subprocess.run([binary,'setup'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Using existing config:' in setup_again.stdout
    assert json.loads(cfg_path.read_text())['clients']==cfg['clients']

    # 3. Zero-arg quotabar pair from empty cwd uses default data dir, auto-detects Tailscale, and runs serve --bg.
    pair0=subprocess.run([binary,'pair'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Pairing QR for TestBox (client #0) · https://studio.tail999.ts.net' in pair0.stdout
    assert '█' in pair0.stdout
    assert cfg['clients'][0] not in pair0.stdout
    assert serve_state.read_text().strip()=='http://127.0.0.1:8787'

    # 4. quotabar pair 1 reuses existing serve route without re-running serve --bg.
    calls_before=log_file.read_text().count('tailscale serve --bg')
    pair1=subprocess.run([binary,'pair','1'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Pairing QR for TestBox (client #1) · https://studio.tail999.ts.net' in pair1.stdout
    assert log_file.read_text().count('tailscale serve --bg')==calls_before

    # 5. Zero-arg quotabar pair refuses to overwrite an unrelated :443 serve target.
    serve_state.write_text('http://127.0.0.1:3000')
    conflict=subprocess.run([binary,'pair'],cwd=empty_cwd,env=env,text=True,capture_output=True)
    assert conflict.returncode!=0
    assert 'already bound to http://127.0.0.1:3000' in conflict.stderr
    serve_state.write_text('http://127.0.0.1:8787')

    # 6. record and codex-stop fall back to default data dir when run from empty cwd.
    subprocess.run([binary,'record','Codex','1'*32],cwd=empty_cwd,env=env,check=True)
    stop_res=subprocess.run([binary,'codex-stop'],cwd=empty_cwd,env=env,input=json.dumps(dict(hook_event_name='Stop',turn_id='2'*32)),text=True,capture_output=True,check=True)
    assert json.loads(stop_res.stdout)=={}
    import sqlite3
    with sqlite3.connect(data_dir/'quota.db') as db:
        ids={row[0] for row in db.execute('SELECT id FROM events').fetchall()}
        assert ids=={'1'*32,'2'*32}

    # 7. quotabar uninstall removes service + Tailscale Serve route, but preserves data dir.
    uninst=subprocess.run([binary,'uninstall'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Data preserved at' in uninst.stdout
    assert cfg_path.is_file()
    assert not serve_state.exists()
    if sys.platform=='darwin':
        assert not (fake_home/'Library'/'LaunchAgents'/'app.privatequota.plist').exists()
        assert 'launchctl bootout gui/' in log_file.read_text()
    elif sys.platform.startswith('linux'):
        assert not (fake_home/'.config'/'systemd'/'user'/'quotabar.service').exists()
        assert 'systemctl --user disable --now quotabar.service' in log_file.read_text()

    # 8. quotabar uninstall --purge removes the data directory.
    purge=subprocess.run([binary,'uninstall','--purge'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Removed data directory:' in purge.stdout
    assert not data_dir.exists()

    # 9. --help and --version work cleanly.
    help_res=subprocess.run([binary,'--help'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'quotabar setup' in help_res.stdout and 'quotabar uninstall' in help_res.stdout
    ver_res=subprocess.run([binary,'--version'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert ver_res.stdout.startswith('quotabar ')
