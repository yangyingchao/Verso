#!/usr/bin/env python3
"""Five focused native fixtures for orientation-specific Page Layout composition."""
import argparse, hashlib, json, pathlib, shutil, subprocess
import sim
p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--binary', type=pathlib.Path, required=True)
p.add_argument('--out', type=pathlib.Path, default=pathlib.Path('/private/tmp/ppw5-b4-shared'))
a = p.parse_args(); sim.VERSO = a.binary.resolve()
identity = hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
out = a.out / 'after'; out.mkdir(parents=True, exist_ok=True)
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
        print(name, flush=True)
    return state
for wide in [False, True]:
    orient = 'landscape' if wide else 'portrait'; w,h = (480,360) if wide else (360,480)
    home = run('seed-home-'+orient,wide)
    steps = tap(home['navigation']['library'])+['--settle']
    library = run('seed-library-'+orient,wide,steps)
    screen = sim.Screen(1648 if wide else 1236,1236 if wide else 1648,300)
    opening = steps+tap(library['library']['visible'][0]['cover'])+['--settle']+at(w/2,h-20)+screen.menu_button(3)
    for selected,category in (enumerate(['top','bottom','side']) if wide else [(2,'side')]):
        margins = dict(zip(['top','bottom','sides'],(2,2,3)))
        choice = at(240+(selected+.5)*230/3,259) if wide else at(248,304+selected*36)
        state = run(f'default-{category}-{orient}',wide,opening+choice,margins,True)
        assert state['overlay']=='layout' and state['draft']['margin']==selected
        assert state['layout']['margins']==margins
        if wide and selected==2:
            stepped=run('stepped-side-landscape',wide,opening+choice+at(445,328),margins,True)
            assert stepped['draft']['layout']['margins']=={'top':2,'bottom':2,'sides':4}
            assert stepped['layout']['margins']==margins, 'the existing uncommitted draft does not change Reader geometry'
assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==identity
from PIL import Image
checks = {}
def crop(name, rect):
    x,y,w,h=rect
    return Image.open(out/(name+'.png')).convert('L').crop((x,y,x+w,y+h)).tobytes()
cases={r['name']:r['state'] for r in records}
reference=pathlib.Path('docs/ppw5-batch4/final-margins/evidence/after/default-side-portrait.png')
assert Image.open(reference).tobytes()==Image.open(out/'default-side-portrait.png').tobytes()
checks['portrait_full_frame_pixel_identical_to_accepted_baseline']=True
geometries=[cases[f'default-{c}-landscape']['margin_guide'] for c in ['top','bottom','side']]
page=geometries[0]['page'];content=geometries[0]['text']
assert page==[27,261,715,536]
assert all(g['page']==g['upper_preview']==page for g in geometries)
assert all(crop(f'default-{c}-landscape',content)==crop('default-side-landscape',content) for c in ['top','bottom','side'])
assert crop('default-side-landscape',page)==crop('stepped-side-landscape',page)
# Former small thumbnail slot is simply the existing white body surface.
assert all(v==255 for v in crop('default-side-landscape',[264,818,242,192]))
checks.update({'landscape_one_original_large_preview':True,'no_secondary_thumbnail':True,'bar_progress_chapter_content_identical_across_categories':True,'shared_preview_pixel_identical_after_real_numeric_step':True})
(out/'visual-checks.json').write_text(json.dumps(checks,indent=2)+'\n')
(out/'receipts.json').write_text(json.dumps({'binary_sha256':identity,'source_parent':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'cases':records},indent=2)+'\n')
print('PASS',len(records),'focused native fixtures',flush=True)
