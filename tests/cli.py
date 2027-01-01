"""Exercise real child-process protocol with only fixture executables on PATH."""
import json, re, sqlite3, tempfile, subprocess, socket, sys, time, os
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
    # Grok Build 1.0.122 hook + status-line integration:
    # - Stop(end_turn) with camelCase promptId, no session_id fallback, teardown/cancel/failure ignored
    # - Pending status-line model joined on completed Stop, late backfill without clearing known model
    def grok_evt(body, subcmd='grok'):
        raw = body if isinstance(body, str) else json.dumps(body)
        res = subprocess.run([binary, 'hook', subcmd, root], input=raw, text=True, capture_output=True, check=True)
        if subcmd == 'grok':
            assert json.loads(res.stdout) == {} and res.stderr == '', res
        else:
            assert res.stderr == '' and not res.stdout.strip().startswith('{'), res
            assert 'discard_this_fixture' not in res.stdout, res
        return res.stdout.strip()
    def grok_rows():
        with sqlite3.connect(root / 'quota.db') as db:
            return db.execute("SELECT id, model FROM events WHERE p='Grok Build' AND a='work' ORDER BY rowid").fetchall()
    sess_id = '01a2ce66-05df-78a2-9303-98356e9d1494'
    t1 = 'f3d47e52-d965-46e7-aa4f-4eae7d9957e1'
    t2 = '9f347e65-1b2b-4a3d-8737-a53c97ff0ee5'
    t3 = 'b9b1dca2-c432-4c9e-92a4-4f1fa724f1bd'
    t4 = '11111111-2222-3333-4444-555555555555'
    t_legacy = 'd' * 32
    common_grok = dict(
        sessionId=sess_id, session_id=sess_id,
        cwd='discard_this_fixture', workspaceRoot='discard_this_fixture',
        transcriptPath='discard_this_fixture', transcript_path='discard_this_fixture',
        lastAssistantMessage='discard_this_fixture', last_assistant_message='discard_this_fixture',
    )
    # Legacy turn_id without reason still records.
    grok_evt(dict(hook_event_name='Stop', turn_id=t_legacy, model='grok-4'))
    # Turn 1: real Grok 1.0.122 Stop(end_turn) with promptId and no model, plus duplicate Stop & teardown pair.
    grok_evt(dict(hook_event_name='SessionStart', hookEventName='session_start', source='new', **common_grok))
    grok_evt(dict(hook_event_name='UserPromptSubmit', hookEventName='user_prompt_submit', promptId=t1, prompt='discard_this_fixture', **common_grok))
    for _ in range(2):
        grok_evt(dict(hook_event_name='Stop', hookEventName='stop', reason='end_turn', promptId=t1, stopHookActive=False, **common_grok))
    grok_evt(dict(hook_event_name='SessionEnd', hookEventName='session_end', reason='shutdown', **common_grok))
    grok_evt(dict(hook_event_name='Stop', hookEventName='stop', reason='shutdown', stopHookActive=False, **common_grok))
    # Failed-start bad-model teardown (only session_id, no promptId) adds nothing.
    bad_sess = '01a2ce66-3229-7b02-bb42-16985bda0902'
    grok_evt(dict(hook_event_name='SessionEnd', reason='shutdown', sessionId=bad_sess, session_id=bad_sess))
    grok_evt(dict(hook_event_name='Stop', reason='shutdown', sessionId=bad_sess, session_id=bad_sess))
    assert grok_rows() == [(t_legacy, 'grok-4'), (t1.replace('-', ''), '')]
    # Legacy round-1 grok_models schema (without `a` or `conflict`) upgrades cleanly on next hook call.
    with sqlite3.connect(root / 'quota.db') as db:
        db.executescript("DROP TABLE IF EXISTS grok_models; CREATE TABLE grok_models(id TEXT PRIMARY KEY, model TEXT NOT NULL, t INTEGER NOT NULL);")
    # Turn 2 (resumed): status-line fires BEFORE Stop; must NOT record run until completed Stop arrives.
    for _ in range(2):
        st_out = grok_evt(dict(prompt_id=t2, model=dict(id='grok-4.5-build', display_name='Grok 4.5'), cwd='discard_this_fixture'), subcmd='grok-status')
        assert st_out == 'Grok 4.5', st_out
    assert grok_rows() == [(t_legacy, 'grok-4'), (t1.replace('-', ''), '')]
    grok_evt(dict(hook_event_name='Stop', hookEventName='stop', reason='end_turn', promptId=t2, subagentType=None, **common_grok))
    assert grok_rows() == [(t_legacy, 'grok-4'), (t1.replace('-', ''), ''), (t2.replace('-', ''), 'Grok 4.5')]
    # Turn 3 (resumed, model switched): Stop arrives BEFORE late status-line snapshot; late backfill fills empty model,
    # and subsequent empty or different status snapshots do NOT clear or overwrite known model.
    grok_evt(dict(hook_event_name='Stop', hookEventName='stop', reason='end_turn', promptId=t3, **common_grok))
    assert grok_rows()[-1] == (t3.replace('-', ''), '')
    grok_evt(dict(prompt_id=t3, model=dict(id='grok-4.6-build', display_name='Grok 4.6')), subcmd='grok-status')
    grok_evt(dict(prompt_id=t3, model=''), subcmd='grok-status')
    grok_evt(dict(prompt_id=t3, model='Grok 4.5'), subcmd='grok-status')
    assert grok_rows()[-1] == (t3.replace('-', ''), 'Grok 4.6')
    # Mid-turn model switch (conflicting snapshots before Stop):
    # - Without authoritative Stop model -> unknown ("") rather than mislabeling, and late snapshot does not ambiguously fill.
    # - With authoritative Stop model -> Stop model wins.
    t_conflict = '66666666-7777-8888-9999-aaaaaaaaaaaa'
    grok_evt(dict(prompt_id=t_conflict, model=dict(display_name='Grok 4.5')), subcmd='grok-status')
    grok_evt(dict(prompt_id=t_conflict, model=dict(display_name='Grok 4.6')), subcmd='grok-status')
    grok_evt(dict(hook_event_name='Stop', reason='end_turn', promptId=t_conflict, **common_grok))
    grok_evt(dict(prompt_id=t_conflict, model=dict(display_name='Grok 4.6')), subcmd='grok-status')
    assert grok_rows()[-1] == (t_conflict.replace('-', ''), '')
    t_conflict_auth = '77777777-8888-9999-aaaa-bbbbbbbbbbbb'
    grok_evt(dict(prompt_id=t_conflict_auth, model='Grok 4.5'), subcmd='grok-status')
    grok_evt(dict(prompt_id=t_conflict_auth, model='Grok 4.6'), subcmd='grok-status')
    grok_evt(dict(hook_event_name='Stop', reason='end_turn', promptId=t_conflict_auth, model='Grok 4.5', **common_grok))
    assert grok_rows()[-1] == (t_conflict_auth.replace('-', ''), 'Grok 4.5')
    # TTL enforced on read + account scoping: expired (8d old) and other-account pending rows are not used by Stop.
    t_expired = '88888888-9999-aaaa-bbbb-cccccccccccc'
    t_other_acct = '99999999-aaaa-bbbb-cccc-dddddddddddd'
    with sqlite3.connect(root / 'quota.db') as db:
        db.execute("INSERT INTO grok_models(a,id,model,t,conflict) VALUES('work',?,?,?,0)", (t_expired.replace('-', ''), 'Grok 4.5', int(time.time()) - 8 * 86400))
        db.execute("INSERT INTO grok_models(a,id,model,t,conflict) VALUES('other',?,?,?,0)", (t_other_acct.replace('-', ''), 'Grok 4.5', int(time.time())))
    grok_evt(dict(hook_event_name='Stop', reason='end_turn', promptId=t_expired, **common_grok))
    grok_evt(dict(hook_event_name='Stop', reason='end_turn', promptId=t_other_acct, **common_grok))
    assert grok_rows()[-2:] == [(t_expired.replace('-', ''), ''), (t_other_acct.replace('-', ''), '')]
    # Cancelled / failed / subagent / status-on-Stop-entrypoint turns must NOT be counted.
    grok_evt(dict(prompt_id=t4, model=dict(id='grok-4.6-build', display_name='Grok 4.6')), subcmd='grok-status')
    for bad_evt in [
        dict(prompt_id=t4, model='Grok 4.6'),
        dict(hook_event_name='StopFailure', promptId=t4, **common_grok),
        dict(hook_event_name='StopCancelled', promptId=t4, **common_grok),
        dict(hook_event_name='Stop', reason='cancelled', promptId=t4, **common_grok),
        dict(hook_event_name='Stop', reason='channel_closed', promptId=t4, **common_grok),
        dict(hook_event_name='Stop', reason='end_turn', promptId=t4, subagentType='explore', **common_grok),
        dict(hook_event_name='Stop', reason='end_turn', promptId=t4, agent_type='explore', **common_grok),
        dict(hook_event_name='Stop', reason='end_turn', promptId='not-a-uuid', **common_grok),
        dict(hook_event_name='Stop', reason='end_turn', promptId='remote-turn-abc123', **common_grok),
    ]:
        grok_evt(bad_evt)
    # Placeholder "auto" model, JSON null optional fields, and malformed inputs are handled safely.
    t5 = '22222222-3333-4444-5555-666666666666'
    grok_evt(dict(prompt_id=t5, model='auto'), subcmd='grok-status')
    grok_evt(dict(hook_event_name='Stop', reason=None, promptId=t5, turn_id=None, model='auto', **common_grok))
    for bad_raw in ['', '{', '[]', 'null', '{}', '\x00']:
        grok_evt(bad_raw, subcmd='grok')
        assert grok_evt(bad_raw, subcmd='grok-status') == ''
    assert grok_rows() == [
        (t_legacy, 'grok-4'),
        (t1.replace('-', ''), ''),
        (t2.replace('-', ''), 'Grok 4.5'),
        (t3.replace('-', ''), 'Grok 4.6'),
        (t_conflict.replace('-', ''), ''),
        (t_conflict_auth.replace('-', ''), 'Grok 4.5'),
        (t_expired.replace('-', ''), ''),
        (t_other_acct.replace('-', ''), ''),
        (t5.replace('-', ''), ''),
    ]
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
            ('Grok Build','work',t_legacy,'grok-4'),
            ('Grok Build','work',t1.replace('-',''),''),
            ('Grok Build','work',t2.replace('-',''),'Grok 4.5'),
            ('Grok Build','work',t3.replace('-',''),'Grok 4.6'),
            ('Grok Build','work',t_conflict.replace('-',''),''),
            ('Grok Build','work',t_conflict_auth.replace('-',''),'Grok 4.5'),
            ('Grok Build','work',t_expired.replace('-',''),''),
            ('Grok Build','work',t_other_acct.replace('-',''),''),
            ('Grok Build','work',t5.replace('-',''),''),
        }
    # Antigravity sends no turn ID. These event sequences were captured from agy 1.6.6.
    def agy(event,conv='1',step=None,call=0,model='gemini-pro',raw=None,**extra):
        body=dict(hookEventName=event,conversationId=conv*32,rootConversationId=conv*32,modelName=model,
            lastUserInput='discard_this_fixture',transcriptPath='discard_this_fixture',cwd='discard_this_fixture')
        if event=='PreInvocation':body.update(invocationNum=call,initialNumSteps=step)
        if event=='Stop':body.update(executionNum=0,continuationActive=False,fullyIdle=True,terminationReason='NO_TOOL_CALL',error='')
        body.update(extra)
        res=subprocess.run([binary,'hook','antigravity',root],input=json.dumps(body) if raw is None else raw,text=True,capture_output=True,check=True)
        assert json.loads(res.stdout)=={} and res.stderr=='',res
    def agy_runs():
        with sqlite3.connect(root/'quota.db') as db:
            return [m for (m,) in db.execute("SELECT model FROM events WHERE p='Antigravity' AND a='home' ORDER BY rowid")]
    def adds(*models):
        global seen
        seen+=models
        assert agy_runs()==seen,(agy_runs(),seen)
    seen=[]
    # Two prompts in one conversation are two runs, however many model calls or repeated hooks each has.
    for _ in range(2):agy('PreInvocation',step=1)
    agy('PreInvocation',step=3,call=1)
    for _ in range(2):agy('Stop')
    adds('gemini-pro')
    agy('PreInvocation',step=5);agy('Stop');adds('gemini-pro')
    # A finished background task resumes the same run; a new prompt starts another.
    agy('PreInvocation','2',1);agy('PreInvocation','2',3,1);agy('Stop','2',fullyIdle=False);adds('gemini-pro')
    agy('PreInvocation','2',4);agy('Stop','2',fullyIdle=False);adds()
    agy('PreInvocation','2',6);agy('Stop','2',fullyIdle=False);adds('gemini-pro')
    # Another hook can keep the agent going, before or after ours sees the first Stop.
    agy('PreInvocation','3',1);agy('PreInvocation','3',3,1);agy('Stop','3',executionNum=1,continuationActive=True);adds('gemini-pro')
    agy('PreInvocation','4',1);agy('Stop','4');agy('PreInvocation','4',3,1);agy('Stop','4',executionNum=1,continuationActive=True);adds('gemini-pro')
    # Rewinding to an earlier step and asking again is a new run.
    agy('PreInvocation','4',1);agy('Stop','4');adds('gemini-pro')
    # Subagents belong to their parent's run. Failed and canceled runs did not complete.
    agy('PreInvocation','5',0,rootConversationId='4'*32);agy('Stop','5',rootConversationId='4'*32);adds()
    for reason in ['ERROR','USER_CANCELED']:
        agy('PreInvocation','6',1);agy('Stop','6',terminationReason=reason);adds()
    agy('PreInvocation','6',2);agy('Stop','6');adds('gemini-pro')
    # Unknown models still count, without a made-up name. A Stop with no start seen counts once.
    for i,model in enumerate(['',None,'auto',dict(x=1)]):
        agy('PreInvocation','7',1+9*i,model=model);agy('Stop','7',model=model);adds('')
    for _ in range(2):agy('Stop','8',model='new-model')
    adds('new-model')
    # Malformed or irrelevant input is ignored.
    for raw in ['','{','[]','null','{}','\x00','{"hookEventName":"Stop"}']:agy('Stop',raw=raw)
    agy('Stop',conversationId='nope',rootConversationId='nope')
    agy('Stop',conversationId=5)
    agy('PreInvocation','9','x');agy('SessionStart','9');agy('PostInvocation','9')
    adds()
    with sqlite3.connect(root/'quota.db') as db:
        assert db.execute("SELECT COUNT(*) FROM events WHERE length(id)!=32").fetchone()==(0,)
        assert db.execute("SELECT COUNT(*) FROM samples WHERE p='Antigravity'").fetchone()[0]>=1
    # A missing config, account or database never disturbs the agent.
    with tempfile.TemporaryDirectory() as empty:
        for cfg_text in [None,'{',json.dumps(dict(port=port,host='Lab',clients=['x'*48],accounts={'Codex':'work'}))]:
            if cfg_text:(Path(empty)/'config.json').write_text(cfg_text)
            res=subprocess.run([binary,'hook','antigravity',empty],input=json.dumps(dict(hookEventName='Stop',conversationId='1'*32)),text=True,capture_output=True,check=True)
            assert json.loads(res.stdout)=={} and res.stderr==''
            res_g=subprocess.run([binary,'hook','grok',empty],input=json.dumps(dict(hook_event_name='Stop',reason='end_turn',promptId=t1)),text=True,capture_output=True,check=True)
            assert json.loads(res_g.stdout)=={} and res_g.stderr==''
            res_gs=subprocess.run([binary,'hook','grok-status',empty],input=json.dumps(dict(prompt_id=t1,model='Grok 4.5')),text=True,capture_output=True,check=True)
            assert res_gs.stdout=='' and res_gs.stderr==''
            assert not (Path(empty)/'quota.db').exists()
    # The dashboard's data shows them.
    p=subprocess.Popen([binary],cwd=root,env={**os.environ,'PATH':directory})
    try:
        for _ in range(80):
            time.sleep(.05)
            try:
                runs=json.load(urlopen(Request(f'http://127.0.0.1:{port}/api/v1/runs',headers={'Authorization':'Bearer '+'x'*48}),timeout=2))['data']
                break
            except OSError:pass
    finally:
        p.terminate()
        p.wait()
    counts={}
    grok_counts={}
    for r in runs:
        if r['provider']=='Antigravity':counts[r['model']]=sum(r['runs'][1::2])
        if r['provider']=='Grok Build':grok_counts[r['model']]=sum(r['runs'][1::2])
    assert counts=={m:seen.count(m) for m in set(seen)},counts
    assert grok_counts=={'':5,'grok-4':1,'Grok 4.5':2,'Grok 4.6':1},grok_counts
    for path in root.glob('quota.db*'):
        assert b'discard_this_fixture' not in path.read_bytes()
    pair=subprocess.run([binary,'pair','https://lab.tail123.ts.net'],cwd=root,text=True,capture_output=True,check=True)
    assert 'Pairing QR for Lab (client #0)' in pair.stdout
    assert '█' in pair.stdout
    assert 'x'*48 not in pair.stdout
    # Exercise quotabar status (human-readable, --json, and --live).
    st_text=subprocess.run([binary,'status'],cwd=root,text=True,capture_output=True,check=True)
    for text in ['Codex','Claude','Grok Build','━','Models used in the last 30 days','Opus','gpt-5-codex','grok-4','Grok 4.5','Grok 4.6','gemini-pro']:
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

    # 8c. Interactive setup adds the Antigravity hook once, keeps other hooks, and repairs a partial one.
    agy_hooks=fake_home/'.gemini'/'config'/'hooks.json'
    agy_hooks.parent.mkdir(parents=True)
    mine={'lint':{'PostToolUse':[{'matcher':'*','hooks':[{'command':'mine'}]}]},'done':{'enabled':False,'Stop':[{'command':'mine'}]}}
    agy_hooks.write_text(json.dumps(mine))
    def interactive_setup():
        import pty,select
        pid,fd=pty.fork()
        if pid==0:
            os.chdir(empty_cwd)
            os.execve(binary,[str(binary),'setup','--no-service'],env)
        out=''
        answered=0
        deadline=time.time()+20
        while time.time()<deadline:
            if not select.select([fd],[],[],1)[0]:continue
            try:chunk=os.read(fd,4096)
            except OSError:break
            if not chunk:break
            out+=chunk.decode(errors='replace')
            questions=re.findall(r'[^\n]*\? \[[yYnN]/[yYnN]\]:? ?',out)
            for q in questions[answered:]:os.write(fd,b'y\n' if 'Antigravity' in q else b'n\n')
            answered=len(questions)
        os.close(fd)
        assert os.waitpid(pid,0)[1]==0,out
        return out
    assert 'Antigravity hook: configured in' in interactive_setup()
    installed=json.loads(agy_hooks.read_text())
    ours=installed.pop('quotabar')
    assert installed==mine and set(ours)=={'PreInvocation','Stop'}
    for handlers in ours.values():
        assert len(handlers)==1 and handlers[0]['command'].endswith(f'hook antigravity "{data_dir}"')
    before=agy_hooks.read_bytes()
    assert 'Antigravity hook: already configured' in interactive_setup()
    assert agy_hooks.read_bytes()==before
    # Run the installed command the way agy does.
    for body in [dict(hookEventName='PreInvocation',invocationNum=0,initialNumSteps=1),dict(hookEventName='Stop',fullyIdle=True,terminationReason='NO_TOOL_CALL')]:
        ran=subprocess.run(['/bin/sh','-c',ours[body['hookEventName']][0]['command']],cwd=agy_hooks.parent,env=env,input=json.dumps(dict(body,conversationId='4'*32,modelName='gemini-pro')),text=True,capture_output=True,check=True)
        assert json.loads(ran.stdout)=={}
    with sqlite3.connect(data_dir/'quota.db') as db:
        assert db.execute("SELECT model FROM events WHERE p='Antigravity'").fetchall()==[('gemini-pro',)]
    agy_hooks.write_text('{broken')
    assert 'could not configure Antigravity hook' in interactive_setup()
    assert agy_hooks.read_text()=='{broken'
    agy_hooks.write_bytes(before)

    # Uninstall must take its own hooks along, and nothing else.
    codex_hooks=fake_home/'.codex'/'hooks.json'
    grok_hooks=fake_home/'.grok'/'hooks'/'quotabar.json'
    grok_cfg=fake_home/'.grok'/'config.toml'
    entry=lambda c:dict(hooks=[dict(type='command',command=c)])
    for f in (codex_hooks,grok_hooks):f.parent.mkdir(parents=True)
    codex_hooks.write_text(json.dumps(dict(hooks=dict(Stop=[entry('mine'),entry('"/x/quotabar" hook codex "/d"')]))))
    grok_hooks.write_text(json.dumps(dict(hooks=dict(Stop=[entry('"/x/quotabar" hook grok "/d"')]))))
    grok_cfg.write_text('[ui]\ntheme = "dark"\n\n[ui.status_line]\ntype = "command"\ncommand = "\\"/x/quotabar\\" hook grok-status \\"/d\\""\n')

    # 9. quotabar uninstall removes service + only the '/' Tailscale Serve route, preserving data dir.
    uninst=subprocess.run([binary,'uninstall'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'Data preserved at' in uninst.stdout
    assert json.loads(codex_hooks.read_text())==dict(hooks=dict(Stop=[entry('mine')]))
    assert not grok_hooks.exists()
    assert grok_cfg.read_text()=='[ui]\ntheme = "dark"\n'
    assert 'Removed Grok Build status_line hook from' in uninst.stdout
    assert 'Removed Antigravity hook from' in uninst.stdout
    assert json.loads(agy_hooks.read_text())==mine
    after=agy_hooks.read_bytes()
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
    assert 'Antigravity hook' not in purge.stdout and agy_hooks.read_bytes()==after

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

    # 10c. Interactive setup configures Grok Build Stop + status_line hooks idempotently and preserves custom status_line.
    bin_script('grok','sys.exit(0)\n')
    subprocess.run([binary,'setup','--yes','--no-service'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    grok_cfg.parent.mkdir(parents=True,exist_ok=True)
    grok_cfg.write_text('[ui]\ntheme = "dark"\n')
    def interactive_grok_setup():
        import pty,select
        pid,fd=pty.fork()
        if pid==0:
            os.chdir(empty_cwd)
            os.execve(binary,[str(binary),'setup','--no-service'],env)
        out=''
        answered=0
        deadline=time.time()+20
        while time.time()<deadline:
            if not select.select([fd],[],[],1)[0]:continue
            try:chunk=os.read(fd,4096)
            except OSError:break
            if not chunk:break
            out+=chunk.decode(errors='replace')
            questions=re.findall(r'[^\n]*\? \[[yYnN]/[yYnN]\]:? ?',out)
            for q in questions[answered:]:os.write(fd,b'y\n' if 'Grok Build' in q else b'n\n')
            answered=len(questions)
        os.close(fd)
        assert os.waitpid(pid,0)[1]==0,out
        return out
    g_out1=interactive_grok_setup()
    assert 'Grok Build hook: configured in' in g_out1 and 'Grok Build status_line hook: configured in' in g_out1, g_out1
    g_before_h=grok_hooks.read_bytes()
    g_before_c=grok_cfg.read_bytes()
    g_out2=interactive_grok_setup()
    assert 'Grok Build hook: already configured' in g_out2 and 'Grok Build status_line hook: already configured' in g_out2, g_out2
    assert grok_hooks.read_bytes()==g_before_h and grok_cfg.read_bytes()==g_before_c
    # Run the installed Grok status_line and Stop commands end-to-end.
    import tomllib
    g_stop_cmd=json.loads(grok_hooks.read_text())['hooks']['Stop'][0]['hooks'][0]['command']
    g_status_cmd=tomllib.loads(grok_cfg.read_text())['ui']['status_line']['command']
    g_pid='33333333-4444-5555-6666-777777777777'
    r_st=subprocess.run(['/bin/sh','-c',g_status_cmd],cwd=empty_cwd,env=env,input=json.dumps(dict(prompt_id=g_pid,model=dict(id='grok-4.5-build',display_name='Grok 4.5'))),text=True,capture_output=True,check=True)
    assert r_st.stdout.strip()=='Grok 4.5' and r_st.stderr==''
    r_sp=subprocess.run(['/bin/sh','-c',g_stop_cmd],cwd=empty_cwd,env=env,input=json.dumps(dict(hook_event_name='Stop',reason='end_turn',promptId=g_pid)),text=True,capture_output=True,check=True)
    assert json.loads(r_sp.stdout)=={} and r_sp.stderr==''
    with sqlite3.connect(data_dir/'quota.db') as db:
        assert db.execute("SELECT id,model FROM events WHERE p='Grok Build'").fetchall()==[(g_pid.replace('-',''),'Grok 4.5')]
    g_uninst=subprocess.run([binary,'uninstall'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert not grok_hooks.exists() and grok_cfg.read_text()=='[ui]\ntheme = "dark"\n'
    # Custom status_line is never overwritten or removed.
    custom_toml='[ui.status_line]\ntype = "command"\ncommand = "my-custom-status"\n'
    grok_cfg.write_text(custom_toml)
    g_out3=interactive_grok_setup()
    assert 'Grok Build status_line hook: skipped' in g_out3, g_out3
    assert grok_cfg.read_text()==custom_toml
    subprocess.run([binary,'uninstall','--purge'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert grok_cfg.read_text()==custom_toml

    # 11. --help and --version work cleanly.
    help_res=subprocess.run([binary,'--help'],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
    assert 'quotabar setup' in help_res.stdout and 'quotabar uninstall' in help_res.stdout
    for flag in ['-v','-V','--version','version']:
        ver_res=subprocess.run([binary,flag],cwd=empty_cwd,env=env,text=True,capture_output=True,check=True)
        assert ver_res.stdout.startswith('quotabar ')
