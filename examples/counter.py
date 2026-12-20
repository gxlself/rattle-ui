"""Temporary protocol peer; replace with a compiled Rattle executable."""
import json, sys
count = 0
revision = 0

def render():
    global revision
    revision += 1
    def node(i, kind, **props):
        return dict(id=i, component=dict(type=kind, **props), children=[])
    root = node(1, 'column', spacing=12)
    root['children'] = [node(2,'text',value=f'Count: {count}'),node(3,'button',label='+'),node(4,'button',label='−')]
    print(json.dumps(dict(type='render',revision=revision,root=root)),flush=True)

for line in sys.stdin:
    event=json.loads(line)
    if event['type']=='ready' and revision==0:
        render()
    elif event['type']=='click' and event['revision']==revision and event['target'] in (3,4):
        count=max(0,min(2**32-1,count+(1 if event['target']==3 else -1)))
        render()
