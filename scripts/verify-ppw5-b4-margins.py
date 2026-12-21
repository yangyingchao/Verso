#!/usr/bin/env python3
"""Native margin-only B4 fixtures; numeric and selection behavior stay real."""
import argparse, hashlib, json, pathlib, shutil, subprocess
import sim
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--phase', choices=['before', 'after'], required=True)
p.add_argument('--binary', type=pathlib.Path, required=True)
p.add_argument('--out', type=pathlib.Path, default=pathlib.Path('/private/tmp/ppw5-b4-margins'))
a = p.parse_args(); sim.VERSO = a.binary.resolve()
identity = hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
out = a.out / a.phase; out.mkdir(parents=True, exist_ok=True)
books = a.out / 'storage/documents'; books.mkdir(parents=True, exist_ok=True)
shutil.copyfile(sim.FIXTURES / 'reader.epub', books / 'reader.epub')
records = []
def at(x, y):
    return ['--tap', f'{round(x*1236/360)},{round(y*1236/360)}']
def tap(r):
    return ['--tap', f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def run(name, wide, steps=(), margins=None, record=False):
    settings = {'orientation': 'landscape' if wide else 'portrait'}
    if margins is not None: settings['page_layout'] = {'margins': margins}
    data = sim.state(out / (name+'-data'), books, settings)
    png = out / (name+'.png')
    sim.run(png, [*steps, '--settle'], data, size=((1236,1648),300), device='pw5',
            env={'VERSO_STORAGE':str(books.parent),'VERSO_SIM_FILES':str(books.parent/'files')}, log=out/(name+'.log'))
    state = json.loads(png.with_suffix('.state.json').read_text())
    if record:
        records.append({'name':name,'state':state,'settings':json.loads((data/'settings.json').read_text())})
        print(a.phase, name, flush=True)
    return state
for wide in [False, True]:
    orient = 'landscape' if wide else 'portrait'; w,h = (480,360) if wide else (360,480)
    home = run('seed-home-'+orient,wide)
    steps = tap(home['navigation']['library'])+['--settle']
    library = run('seed-library-'+orient,wide,steps)
    screen = sim.Screen(1648 if wide else 1236,1236 if wide else 1648,300)
    opening = steps+tap(library['library']['visible'][0]['cover'])+['--settle']+at(w/2,h-20)+screen.menu_button(3)
    for variant,values in [('default',(2,2,3)),('combined',(12,7,15))]:
        for selected,category in enumerate(['top','bottom','side']):
            margins = dict(zip(['top','bottom','sides'],values))
            choice = at(240+(selected+.5)*230/3,259) if wide else at(248,304+selected*36)
            state = run(f'{variant}-{category}-{orient}',wide,opening+choice,margins,True)
            assert state['overlay']=='layout' and state['draft']['margin']==selected
            assert state['layout']['margins']==margins
            assert state['viewport']==([1648,1236] if wide else [1236,1648])
assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==identity
if a.phase=='after':
    before={r['name']:r for r in json.loads((a.out/'before/receipts.json').read_text())['cases']}
    for r in records: assert r['settings']==before[r['name']]['settings']
    from PIL import Image
    checks = {}
    def crop(name, rect):
        x,y,w,h = rect
        return Image.open(out/(name+'.png')).convert('L').crop((x,y,x+w,y+h)).tobytes()
    cases = {r['name']:r['state'] for r in records}
    for orient in ['portrait','landscape']:
        for category in ['top','bottom','side']:
            names = [f'{v}-{category}-{orient}' for v in ['default','combined']]
            guides = [cases[n]['margin_guide'] for n in names]
            assert guides[0] == guides[1]
            assert crop(names[0],guides[0]['page']) == crop(names[1],guides[1]['page'])
        for variant in ['default','combined']:
            names = [f'{variant}-{c}-{orient}' for c in ['top','bottom','side']]
            upper = cases[names[0]]['margin_guide']['upper_preview']
            assert all(crop(n,upper) == crop(names[0],upper) for n in names)
            x,y,w,h = upper
            assert all(v==255 for v in crop(names[0],[x+12,y+18,4,h-36]))
        checks[orient] = {'lower_pixels_identical_between_numeric_values_for_each_category': True,
                          'upper_pixels_identical_across_selected_categories': True,
                          'upper_edge_strip_has_no_margin_shading_or_indicator': True}
    (out/'visual-checks.json').write_text(json.dumps(checks,indent=2)+'\n')
(out/'receipts.json').write_text(json.dumps({'phase':a.phase,'binary_sha256':identity,'source_parent':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'cases':records},indent=2)+'\n')
print('PASS',len(records),'native margin fixtures',flush=True)
