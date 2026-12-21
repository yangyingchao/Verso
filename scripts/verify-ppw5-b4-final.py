#!/usr/bin/env python3
"""Six B4 visual corrections, isolated native PW5 host frames in both orientations."""
import argparse, hashlib, json, pathlib, shutil, subprocess
import sim

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--phase', choices=['before', 'after'], required=True)
p.add_argument('--binary', type=pathlib.Path, default=sim.VERSO)
p.add_argument('--out', type=pathlib.Path, default=pathlib.Path('/private/tmp/ppw5-b4-final'))
a = p.parse_args()
sim.VERSO = a.binary.resolve()
identity = hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
out = a.out / a.phase
out.mkdir(parents=True, exist_ok=True)
root = a.out / 'storage'
books = root / 'documents'
books.mkdir(parents=True, exist_ok=True)
shutil.copyfile(sim.FIXTURES / 'reader.epub', books / 'reader.epub')
records = []

def tap(r):
    if isinstance(r, dict): r = [r[k] for k in ['x', 'y', 'w', 'h']]
    return ['--tap', f'{r[0]+r[2]//2},{r[1]+r[3]//2}']

def at(x, y):
    return ['--tap', f'{round(x*1236/360)},{round(y*1236/360)}']

def run(name, wide, steps=(), settings=None, screen='home'):
    data = sim.state(out / (name+'-data'), books, settings or {})
    png = out / (name+'.png')
    sim.run(png, [*steps, '--settle'], data,
            size=((1648,1236) if wide else (1236,1648),300), device='pw5', screen=screen,
            env={'VERSO_STORAGE': str(root), 'VERSO_SIM_FILES': str(root/'files')}, log=out/(name+'.log'))
    state = json.loads(png.with_suffix('.state.json').read_text())
    saved = json.loads((data/'settings.json').read_text())
    records.append({'name': name, 'state': state, 'settings': saved})
    print(a.phase, name, state['screen'], flush=True)
    return state

for wide in [False, True]:
    suffix = 'landscape' if wide else 'portrait'
    w, h = (480,360) if wide else (360,480)
    first = run('home-empty-'+suffix, wide)
    assert not first['home']['candidates'] and first['home']['featured'] is None
    if a.phase == 'after':
        body, text, button = first['home']['first_use_body'], first['home']['first_use_text'], first['navigation']['open_library']
        assert abs((text[1]+button[1]+button[3])-(2*body[1]+body[3])) <= 2
        assert abs(2*button[0]+button[2]-(2*body[0]+body[2])) <= 1
        assert button[3] >= 150 and button[1]-text[1]-text[3] <= 42
    library_steps = tap(first['navigation']['library']) + ['--settle']
    library = run('library-trigger-'+suffix, wide, library_steps)
    assert library['library']['previous'] == library['library']['next'] == [0,0,0,0]
    transfer = run('transfer-confirmation-'+suffix, wide, library_steps+tap(library['navigation']['transfer']))
    assert transfer['screen'] == 'Library' and transfer['transfer_prompt']
    if a.phase == 'after':
        panel=transfer['transfer_prompt'];text=panel['message'];start=panel['start']
        assert 39 <= start[1]-text[1]-text[3] <= 43 and start[3]>=150
        assert panel['panel'][1]+panel['panel'][3]-start[1]-start[3] in range(53,57)
    opening = ['--swipe','700,10,700,800']
    drawer = run('drawer-status-'+suffix, wide, opening)
    target = next(t['rect'] for t in drawer['drawer']['tiles'] if t['id']=='orientation')
    child = run('drawer-orientation-'+suffix, wide, opening+tap(target))
    if a.phase == 'after' and wide:
        rows = child['drawer']['orientation_arrows'][:3]
        assert len({r[0] for r in rows}) == 1 and rows[0][1]<rows[1][1]<rows[2][1]
        assert all(r[3]>=150 for r in rows)
    orientation = run('settings-orientation-'+suffix, wide, screen='settings/orientation')
    choices = orientation['overlay']['orientation_choices']
    assert len(choices)==4 and choices[0]['rect']['y']==choices[1]['rect']['y'] and choices[2]['rect']['y']==choices[3]['rect']['y']
    s = sim.Screen(1648 if wide else 1236,1236 if wide else 1648,300)
    layout = library_steps+tap(library['library']['visible'][0]['cover'])+['--settle']+at(w/2,h-20)+s.menu_button(3)
    for name, margins, selected in [
        ('default', {'top':2,'bottom':2,'sides':3},2),
        ('top-only', {'top':12,'bottom':2,'sides':3},0),
        ('bottom-only', {'top':2,'bottom':12,'sides':3},1),
        ('side-only', {'top':2,'bottom':2,'sides':15},2),
        ('combined', {'top':12,'bottom':7,'sides':15},0),
    ]:
        choice = at(240+(selected+.5)*230/3,259) if wide else at(248,304+selected*36)
        r = run('margins-'+name+'-'+suffix, wide, layout+choice, {'page_layout':{'margins':margins}})
        assert r['overlay']=='layout' and r['layout']['margins']==margins
        assert r['draft']['margin']==selected and r['draft']['layout']['margins']==margins

assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==identity, 'capture binary changed'
if a.phase=='after':
    before = {c['name']:c for c in json.loads((a.out/'before/receipts.json').read_text())['cases']}
    for c in records: assert c['settings']==before[c['name']]['settings'], ('passive Settings change',c['name'])
(out/'receipts.json').write_text(json.dumps({'phase':a.phase,'source_parent':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),
    'binary_sha256':identity,'cases':records},indent=2)+'\n')
print('PASS',len(records),'focused native visual journeys',flush=True)
