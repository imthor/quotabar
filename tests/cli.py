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
    executable('grok','''
assert sys.argv[1:]==['agent','stdio']
assert json.loads(input())['method']=='initialize'
print('{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}',flush=True)
assert json.loads(input())['method']=='_x.ai/billing'
print('{"jsonrpc":"2.0","id":2,"result":{"config":{"creditUsagePercent":40.0,"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","end":"2026-06-08T00:00:00Z"}},"subscription_tier":"SuperGrok"}}',flush=True)
''')
    with socket.socket() as s:
        s.bind(('127.0.0.1',0))
        port=s.getsockname()[1]
    (root/'config.json').write_text(json.dumps(dict(port=port,host='Lab',clients=['x'*48],accounts={'Codex':'work','Antigravity':'home','Grok Build':'work','Claude':'work'})))
    claude_payload=json.dumps(dict(
        rate_limits=dict(
            five_hour=dict(used_percentage=24.5,resets_at=1786099200),
            seven_day=dict(used_percentage=30.0,resets_at='2026-06-08T00:00:00Z'),
        ),
        model=dict(id='claude-opus-4-6',display_name='Opus'),
        session_id='e'*32,
        prompt_id='c'*32,
        workspace='discard_this_fixture',
        transcript_path='discard_this_fixture',
    ))
    claude_res=subprocess.run([binary,'hook','claude',root],input=claude_payload,text=True,capture_output=True,check=True)
    assert claude_res.stdout.strip()=='5h 76% · 7d 70%' and claude_res.stderr==''
    grok_payload=json.dumps(dict(hook_event_name='Stop',turn_id='d'*32,model='grok-4'))
    grok_res=subprocess.run([binary,'hook','grok',root],input=grok_payload,text=True,capture_output=True,check=True)
    assert json.loads(grok_res.stdout)=={} and grok_res.stderr==''
    p=subprocess.Popen([binary],cwd=root,env={**os.environ,'PATH':directory})
    try:
        for _ in range(80):
            time.sleep(.05)
            try:
                rows=json.load(urlopen(Request(f'http://127.0.0.1:{port}/api/v1/snapshot',headers={'Authorization':'Bearer '+'x'*48}),timeout=2))['data']
                if all(r['status']=='ok' for r in rows):break
            except OSError:pass
        by_provider={r['provider']:r['windows'] for r in rows}
        assert by_provider['Antigravity'][0]['left']==50
        assert by_provider['Codex'][0]['left']==1
        assert by_provider['Grok Build'][0]['left']==60
        assert [w['left'] for w in by_provider['Claude']]==[75.5,70]
    finally:
        p.terminate()
        p.wait()
    for event in ['Stop','Stop','Interrupt']:
        payload=json.dumps(dict(hook_event_name=event,turn_id=('a' if event=='Stop' else 'b')*32,model='gpt-5-codex',last_assistant_message='discard_this_fixture',cwd='discard_this_fixture'))
        response=subprocess.run([binary,'hook','codex',root],input=payload,text=True,capture_output=True,check=True)
        assert json.loads(response.stdout)=={} and response.stderr==''
    import sqlite3
    with sqlite3.connect(root/'quota.db') as db:
        rows_ev=set(db.execute('SELECT p,a,id,model FROM events').fetchall())
        assert rows_ev=={
            ('Codex','work','a'*32,'gpt-5-codex'),
            ('Claude','work','c'*32,'Opus'),
            ('Grok Build','work','d'*32,'grok-4'),
        }
    for path in root.glob('quota.db*'):
        assert b'discard_this_fixture' not in path.read_bytes()
    pair=subprocess.run([binary,'pair','https://lab.tail123.ts.net'],cwd=root,text=True,capture_output=True,check=True)
    assert 'Pairing QR for Lab (client #0)' in pair.stdout
    assert '█' in pair.stdout
    assert 'x'*48 not in pair.stdout
    # Exercise quotabar status (human-readable, --json, and --live).
    st_text=subprocess.run([binary,'status'],cwd=root,text=True,capture_output=True,check=True)
    for text in ['Codex','Claude','Grok Build','━','Models used in the last 30 days','Opus','gpt-5-codex','grok-4']:
        assert text in st_text.stdout,(text,st_text.stdout)
    assert '\x1b' not in st_text.stdout
    st_json=json.loads(subprocess.run([binary,'status','--json'],cwd=root,text=True,capture_output=True,check=True).stdout)
    assert st_json['host']=='Lab' and len(st_json['data'])==4
    st_live=subprocess.run([binary,'status','--live','--json'],cwd=root,env={**os.environ,'PATH':directory},text=True,capture_output=True,check=True)
    assert all(r['status']=='ok' for r in json.loads(st_live.stdout)['data'])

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
    ts_mode=base/'ts_mode.txt'
    tmp_app=base/'Tailscale'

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
mode_file=pathlib.Path({str(ts_mode)!r})
mode=mode_file.read_text().strip() if mode_file.exists() else 'ok'
with open({str(log_file)!r},'a') as f:
    f.write('tailscale ' + ' '.join(sys.argv[1:]) + '\\n')
args=sys.argv[1:]
if args==['status','--json']:
    if mode=='stopped':
        print(json.dumps({{"BackendState":"Stopped","Self":{{"DNSName":"Studio.Tail999.ts.net."}}}}))
    else:
        print(json.dumps({{"BackendState":"Running","CertDomains":["studio.tail999.ts.net"],"Self":{{"DNSName":"Studio.Tail999.ts.net."}}}}))
elif args==['serve','status','--json']:
    routes=json.loads(state.read_text()) if state.exists() else {{}}
    host='studio.tail999.ts.net:'
    web={{host+p:{{"Handlers":{{"/":{{"Proxy":t}}}}}} for p,t in routes.items()}}
    web.setdefault(host+'443',{{"Handlers":{{}}}})['Handlers']['/grafana']={{"Proxy":"http://127.0.0.1:3001"}}
    print(json.dumps({{"Web":web,"AllowFunnel":{{host+p:True for p in routes}} if mode=='funnel' else {{}}}}))
elif args[:2]==['serve','--bg']:
    routes=json.loads(state.read_text()) if state.exists() else {{}}
    port=args[2].removeprefix('--https=') if len(args)==4 else '443'
    state.write_text(json.dumps({{**routes,port:args[-1]}}))
elif args[0]=='serve' and args[2:]==['--set-path=/','off']:
    routes=json.loads(state.read_text())
    del routes[args[1].removeprefix('--https=')]
    state.write_text(json.dumps(routes)) if routes else state.unlink()
else:
    sys.stderr.write('unexpected tailscale args: ' + str(args))
    sys.exit(1)
''')

    # Never reach the real Tailscale app on the Mac that runs these tests.
    env={**os.environ,'HOME':str(fake_home),'PATH':str(fake_bin),'QUOTABAR_TAILSCALE_APP':str(tmp_app)}
    data_dir=fake_home/'.local'/'share'/'quotabar'
    cfg_path=data_dir/'config.json'

    # 0. Strict CLI arg validation: --help is side-effect-free; unknown flags/subcommands fail.
    for sub in ['setup','uninstall','pair','status','token','hook']:
        h=subprocess.run([binary,sub,'--help'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
        assert f'Usage: quotabar {sub}' in h.stdout
    assert not data_dir.exists()
    for bad in [['record'],['setup','--bogus'],['uninstall','--purg'],['status','--bogus'],['unknown-cmd']]:
        res=subprocess.run([binary,*bad],cwd=empty_cwd,env=env,text=True,capture_output=True)
        assert res.returncode!=0, bad

    # 1. quotabar setup --no-service creates config without installing a background service.
    nosvc=subprocess.run([binary,'setup','--yes','--no-service'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Created config:' in nosvc.stdout
    assert (data_dir.stat().st_mode & 0o777)==0o700
    assert (cfg_path.stat().st_mode & 0o777)==0o600
    assert not log_file.exists()

    # 2. quotabar setup (full) preserves existing config tokens and installs background service.
    cfg=json.loads(cfg_path.read_text())
    assert cfg['host']=='TestBox'
    assert cfg['port']==8787
    assert len(cfg['clients'])==2 and all(len(t)==64 for t in cfg['clients'])
    assert set(cfg['accounts'].keys())=={'Codex','Antigravity'}
    # Customize port to verify custom port propagates across setup, pair, and uninstall.
    cfg['port']=9191
    cfg_path.write_text(json.dumps(cfg))
    setup_res=subprocess.run([binary,'setup','--yes'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Using existing config:' in setup_res.stdout
    assert 'http://127.0.0.1:9191/' in setup_res.stdout
    assert f"Local token (client #0): {cfg['clients'][0]}" in setup_res.stdout
    assert 'Open the dashboard and paste this token' in setup_res.stdout
    tok0=subprocess.run([binary,'token'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert tok0.stdout.strip()==cfg['clients'][0]
    tok1=subprocess.run([binary,'token','1'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert tok1.stdout.strip()==cfg['clients'][1]
    assert subprocess.run([binary,'token','99'],cwd=empty_cwd,env=env,text=True,capture_output=True).returncode!=0
    assert json.loads(cfg_path.read_text())['clients']==cfg['clients']
    if sys.platform=='darwin':
        plist=fake_home/'Library'/'LaunchAgents'/'app.privatequota.plist'
        assert plist.is_file()
        assert str(data_dir) in plist.read_text()
        assert 'launchctl bootstrap gui/' in log_file.read_text()
    elif sys.platform.startswith('linux'):
        unit=fake_home/'.config'/'systemd'/'user'/'quotabar.service'
        assert unit.is_file()
        assert str(data_dir) in unit.read_text()
        assert 'systemctl --user enable quotabar.service' in log_file.read_text()
        assert 'systemctl --user restart quotabar.service' in log_file.read_text()

    # 2b. Mistakes are explained, not a crash.
    for bad,said in [(['record'],'Usage: quotabar record'),(['record','Nope','1'*32],'Unknown provider'),(['record','Codex','zz'],'32 hex digits')]:
        res=subprocess.run([binary,*bad],cwd=empty_cwd,env=env,text=True,capture_output=True)
        assert res.returncode==2 and said in res.stderr,res
    good=cfg_path.read_text()
    cfg_path.write_text('{"host":')
    broken=subprocess.run([binary,'status'],cwd=empty_cwd,env=env,text=True,capture_output=True)
    assert broken.returncode==1 and 'invalid config' in broken.stderr and 'panicked' not in broken.stderr
    cfg_path.write_text(good)

    # 3. Out-of-range client index fails BEFORE mutating Tailscale Serve.
    bad_idx=subprocess.run([binary,'pair','99'],cwd=empty_cwd,env=env,text=True,capture_output=True)
    assert bad_idx.returncode!=0
    assert 'out of range' in bad_idx.stderr
    assert not serve_state.exists()

    routes=lambda:json.loads(serve_state.read_text())

    # 4. A public QuotaBar route is blocked; stopped Tailscale and missing tailscale fail cleanly.
    ts_mode.write_text('funnel')
    serve_state.write_text(json.dumps({'443':'http://127.0.0.1:9191'}))
    funnel_res=subprocess.run([binary,'pair'],cwd=empty_cwd,env=env,text=True,capture_output=True)
    assert funnel_res.returncode!=0 and 'Funnel' in funnel_res.stderr
    serve_state.unlink()

    ts_mode.write_text('stopped')
    stopped_res=subprocess.run([binary,'pair'],cwd=empty_cwd,env=env,text=True,capture_output=True)
    assert stopped_res.returncode!=0 and 'not connected' in stopped_res.stderr

    no_ts=subprocess.run([binary,'pair'],cwd=empty_cwd,env={**env,'PATH':''},text=True,capture_output=True)
    assert no_ts.returncode!=0 and 'Could not run `tailscale`' in no_ts.stderr
    if sys.platform=='darwin':
        # The Mac app's own command is used when none is on PATH.
        tmp_app.symlink_to(fake_bin/'tailscale')
        app_only=subprocess.run([binary,'pair'],cwd=empty_cwd,env={**env,'PATH':''},text=True,capture_output=True)
        assert 'not connected' in app_only.stderr, app_only.stderr
        tmp_app.unlink()
    ts_mode.write_text('ok')

    # 5. Zero-arg quotabar pair from empty cwd uses default data dir, custom port, auto-detects Tailscale, and runs serve --bg.
    pair0=subprocess.run([binary,'pair'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Pairing QR for TestBox (client #0) · https://studio.tail999.ts.net' in pair0.stdout
    assert '█' in pair0.stdout
    assert cfg['clients'][0] not in pair0.stdout
    assert routes()=={'443':'http://127.0.0.1:9191'}

    # 6. quotabar pair 1 reuses existing serve route without re-running serve --bg.
    calls_before=log_file.read_text().count('tailscale serve --bg')
    pair1=subprocess.run([binary,'pair','1'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Pairing QR for TestBox (client #1) · https://studio.tail999.ts.net' in pair1.stdout
    assert log_file.read_text().count('tailscale serve --bg')==calls_before

    # 7. With the plain address taken, pair leaves it alone, uses its own port, and finds it again.
    other={'443':'http://127.0.0.1:3000'}
    serve_state.write_text(json.dumps(other))
    for _ in range(2):
        own=subprocess.run([binary,'pair'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
        assert 'https://studio.tail999.ts.net:9191\n' in own.stdout and '0.3.1' in own.stdout
        assert routes()=={**other,'9191':'http://127.0.0.1:9191'}

    # 8. record and codex-stop fall back to default data dir when run from empty cwd.
    subprocess.run([binary,'record','Codex','1'*32],cwd=empty_cwd,env=env,check=True)
    stop_res=subprocess.run([binary,'hook','codex'],cwd=empty_cwd,env=env,input=json.dumps(dict(hook_event_name='Stop',turn_id='2'*32)),text=True,capture_output=True,check=True)
    assert json.loads(stop_res.stdout)=={}
    import sqlite3
    with sqlite3.connect(data_dir/'quota.db') as db:
        ids={row[0] for row in db.execute('SELECT id FROM events').fetchall()}
        assert ids=={'1'*32,'2'*32}

    # 8b. Another project's config.json in the current directory is ignored.
    other_cwd=base/'other'
    other_cwd.mkdir()
    (other_cwd/'config.json').write_text('{"name":"someone else","port":3000}')
    other_status=subprocess.run([binary,'status','--json'],cwd=other_cwd,env=env,text=True,capture_output=True,check=True)
    assert json.loads(other_status.stdout)['host']=='TestBox'
    subprocess.run([binary,'hook','codex'],cwd=other_cwd,env=env,input=json.dumps(dict(hook_event_name='Stop',turn_id='3'*32)),text=True,capture_output=True,check=True)
    with sqlite3.connect(data_dir/'quota.db') as db:
        assert db.execute('SELECT COUNT(*) FROM events WHERE id=?',('3'*32,)).fetchone()==(1,)

    # Uninstall must take its Codex and Grok hooks along, and nothing else.
    codex_hooks=fake_home/'.codex'/'hooks.json'
    grok_hooks=fake_home/'.grok'/'hooks'/'quotabar.json'
    entry=lambda c:dict(hooks=[dict(type='command',command=c)])
    for f in (codex_hooks,grok_hooks):f.parent.mkdir(parents=True)
    codex_hooks.write_text(json.dumps(dict(hooks=dict(Stop=[entry('mine'),entry('"/x/quotabar" hook codex "/d"')]))))
    grok_hooks.write_text(json.dumps(dict(hooks=dict(Stop=[entry('"/x/quotabar" hook grok "/d"')]))))

    # 9. quotabar uninstall removes service + only the '/' Tailscale Serve route, preserving data dir.
    uninst=subprocess.run([binary,'uninstall'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Data preserved at' in uninst.stdout
    assert json.loads(codex_hooks.read_text())==dict(hooks=dict(Stop=[entry('mine')]))
    assert not grok_hooks.exists()
    assert cfg_path.is_file()
    assert routes()==other
    assert 'tailscale serve --https=9191 --set-path=/ off' in log_file.read_text()
    if sys.platform=='darwin':
        assert not (fake_home/'Library'/'LaunchAgents'/'app.privatequota.plist').exists()
        assert 'launchctl bootout gui/' in log_file.read_text()
    elif sys.platform.startswith('linux'):
        assert not (fake_home/'.config'/'systemd'/'user'/'quotabar.service').exists()
        assert 'systemctl --user disable --now quotabar.service' in log_file.read_text()

    # 10. quotabar uninstall --purge removes the data directory.
    purge=subprocess.run([binary,'uninstall','--purge'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Removed data directory:' in purge.stdout
    assert not data_dir.exists()

    # 10b. quotabar setup --yes auto-configures Claude Code statusLine when claude is on PATH,
    # and quotabar uninstall removes it while preserving other settings.json keys.
    bin_script('claude','sys.exit(0)\n')
    claude_settings=fake_home/'.claude'/'settings.json'
    claude_settings.parent.mkdir(parents=True,exist_ok=True)
    claude_settings.write_text(json.dumps(dict(theme='dark-ansi')))
    c_setup=subprocess.run([binary,'setup','--yes','--no-service'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Claude Code statusLine hook: configured' in c_setup.stdout
    cs=json.loads(claude_settings.read_text())
    assert cs['theme']=='dark-ansi' and 'hook claude' in cs['statusLine']['command']
    c_uninst=subprocess.run([binary,'uninstall','--purge'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Removed Claude Code statusLine hook' in c_uninst.stdout
    cs_after=json.loads(claude_settings.read_text())
    assert cs_after==dict(theme='dark-ansi')

    # 11. --help and --version work cleanly.
    help_res=subprocess.run([binary,'--help'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'quotabar setup' in help_res.stdout and 'quotabar uninstall' in help_res.stdout
    for flag in ['-v','-V','--version','version']:
        ver_res=subprocess.run([binary,flag],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
        assert ver_res.stdout.startswith('quotabar ')
