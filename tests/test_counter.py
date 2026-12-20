import unittest, subprocess, sys, json
from pathlib import Path
class CounterTest(unittest.TestCase):
    def test_protocol(self):
        p=subprocess.Popen([sys.executable,str(Path(__file__).resolve().parents[1]/'examples/counter.py')],stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True)
        def send(event):
            p.stdin.write(json.dumps(event)+'\n');p.stdin.flush()
        def read(): return json.loads(p.stdout.readline())
        try:
            send({'type':'ready'}); self.assertEqual(read()['revision'],1)
            send({'type':'click','target':4,'revision':1});self.assertEqual(read()['root']['children'][0]['component']['value'],'Count: 0')
            send({'type':'click','target':3,'revision':1})
            send({'type':'click','target':3,'revision':2});r=read();self.assertEqual(r['revision'],3);self.assertEqual(r['root']['children'][0]['component']['value'],'Count: 1')
        finally:
            p.stdin.close();p.wait(timeout=5);p.stdout.close()
if __name__=='__main__': unittest.main()
