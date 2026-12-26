import json, subprocess, tempfile, time, socket
from pathlib import Path
from http.client import HTTPConnection
binary=Path('target/debug/quotabar').resolve()
token="a"*48
with tempfile.TemporaryDirectory() as cwd:
    with socket.socket() as s:
        s.bind(('127.0.0.1',0))
        port=s.getsockname()[1]
    (Path(cwd)/'config.json').write_text(json.dumps(dict(port=port,host='Studio',clients=[token],accounts={'Grok Build':'work'})))
    for _ in range(2):
        subprocess.run([binary,'record','Grok Build','a'*32],cwd=cwd,check=True)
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
        for path in ['snapshot','history','health','activity']:
            request(path,401,auth='bad')
            request(path,405,'POST')
        assert len(request('activity'))==1
        assert request('snapshot')[0]['status']=='unsupported'
        assert not request('history')
        request('health')
        with socket.socket() as s:
            s.settimeout(.5)
            assert s.connect_ex(('127.0.0.2',port))!=0
    finally:
        p.terminate()
        p.wait()
