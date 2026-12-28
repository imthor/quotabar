import json, sqlite3, subprocess, tempfile, time, socket
from pathlib import Path
from http.client import HTTPConnection
binary=Path('target/debug/quotabar').resolve()
token="a"*48
with tempfile.TemporaryDirectory() as cwd:
    with socket.socket() as s:
        s.bind(('127.0.0.1',0))
        port=s.getsockname()[1]
    (Path(cwd)/'config.json').write_text(json.dumps(dict(port=port,host='Studio',clients=[token],accounts={'Other':'work'})))
    for _ in range(2):
        subprocess.run([binary,'record','Other','a'*32],cwd=cwd,check=True)
    p=subprocess.Popen([binary],cwd=cwd)
    try:
        for _ in range(80):
            try:
                socket.create_connection(('127.0.0.1',port),.1).close()
                break
            except OSError: time.sleep(.05)
        def request(path,status=200,method='GET',auth=token):
            c=HTTPConnection('127.0.0.1',port,timeout=3)
            c.request(method,'/api/v1/'+path,headers={'Authorization':'Bearer '+auth})
            r=c.getresponse()
            assert r.status==status,r.status
            if status==200:return json.load(r)['data']
        for path in ['snapshot','history','health','activity','runs','series']:
            request(path,401,auth='bad')
            request(path,405,'POST')
        assert len(request('activity'))==1
        assert request('snapshot')[0]['status']=='unsupported'
        assert not request('history')
        assert not request('series?provider=Other&account=work&bucket=x')
        assert request('runs')[0]['runs'][1]==1
        request('nope',404)
        request('health')
        with socket.socket() as s:
            s.settimeout(.5)
            assert s.connect_ex(('127.0.0.2',port))!=0
        # Clients that stop reading a large reply must not hold up anyone else.
        with sqlite3.connect(Path(cwd)/'quota.db') as db:
            t=int(time.time())
            db.executemany('INSERT INTO events(p,a,t,id) VALUES(?,?,?,?)',(('Other','work',t-i,f'{i:032x}') for i in range(20000)))
        stalled=[]
        for _ in range(8):
            s=socket.create_connection(('127.0.0.1',port))
            s.sendall(f'GET /api/v1/activity HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\n\r\n'.encode())
            stalled.append(s)
        time.sleep(.5)
        assert request('snapshot')
        for s in stalled:s.close()
    finally:
        p.terminate()
        p.wait()
