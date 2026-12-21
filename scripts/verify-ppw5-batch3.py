#!/usr/bin/env python3
"""Batch 3 focused host frames/journeys over disposable state; no device access."""
import argparse,hashlib,json,pathlib,shutil,subprocess
import sim
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--phase',choices=['before','after'],required=True)
p.add_argument('--out',type=pathlib.Path,default=pathlib.Path('/private/tmp/ppw5-b3-review'))
p.add_argument('--binary',type=pathlib.Path,default=sim.VERSO)
p.add_argument('--correction',action='store_true',help='Include B3 grouping and disposition hosts')
a=p.parse_args();out=a.out/a.phase;out.mkdir(parents=True,exist_ok=True)
sim.VERSO=a.binary.resolve()
binary_hash=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
root=a.out/'storage';books=root/'documents';books.mkdir(parents=True,exist_ok=True)
shutil.copyfile(sim.FIXTURES/'reader.epub',books/'reader.epub')
koreader=root/'koreader';koreader.mkdir(exist_ok=True)
records=[]
def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def logical(wide,x,y):
 scale=1236/360
 return ['--tap',f'{round(x*scale)},{round(y*scale)}']
def run(name,wide,screen=None,steps=(),setup=False):
 state=sim.state(out/(name+'-data'),books,{'setup_done':not setup})
 png=out/(name+'.png')
 sim.run(png,[*steps,'--settle'],state,size=((1648,1236)if wide else(1236,1648),300),device='pw5',screen=screen,
         env={'VERSO_STORAGE':str(root),'VERSO_KOREADER':str(koreader)},log=out/(name+'.log'))
 capture=json.loads(png.with_suffix('.state.json').read_text())
 records.append({'name':name,'state':capture,'settings':json.loads((state/'settings.json').read_text())})
 print(' '.join([a.phase,name,capture['screen'],capture.get('step','')]).rstrip(),flush=True)
 return capture
for wide in [False,True]:
 suffix='landscape'if wide else'portrait';w,h=(480,360)if wide else(360,480)
 library=run('settings-library-'+suffix,wide,'settings/library')
 nxt=logical(wide,w-34,h-22)
 last=run('settings-library-last-'+suffix,wide,'settings/library',nxt*(library['pages']-1))
 middle=run('settings-library-middle-'+suffix,wide,'settings/library',nxt*min(1,library['pages']-1))if a.correction else last
 reading=run('settings-reading-'+suffix,wide,'settings/reading')
 if a.correction:run('settings-reading-last-'+suffix,wide,'settings/reading',nxt*(reading['pages']-1))
 display=run('settings-display-'+suffix,wide,'settings/display')
 run('settings-display-last-'+suffix,wide,'settings/display',nxt*(display['pages']-1))
 if a.correction:
  for name,slug,paged in [('orientation','orientation',False),('reading-controls','tap-zones',True),
                          ('screen-refresh','screen-controls',False),('dark-mode','dark-mode',True),
                          ('connections','wifi',True)]:
   first=run('settings-'+name+'-'+suffix,wide,'settings/'+slug)
   if paged:run('settings-'+name+'-last-'+suffix,wide,'settings/'+slug,nxt*(first['pages']-1))
   if a.phase=='after'and name=='orientation':
    choices=first['overlay']['orientation_choices']
    assert len(choices)==4
    r=[c['rect']for c in choices]
    assert r[0]['y']==r[1]['y']and r[2]['y']==r[3]['y']and r[0]['y']<r[2]['y']
    assert all(x['w']>=151 and x['h']>=151 for x in r)
 start=logical(wide,w/2,h-89)+['--settle']
 next_step=logical(wide,w-66,h-32)+['--settle']
 for name,count,expected in [('turning',1,'Turning'),('your-page',2,'Layout'),('koreader',3,'Koreader'),('ready',4,'Ready')]:
  capture=run('setup-'+name+'-'+suffix,wide,steps=start+next_step*count,setup=True)
  assert capture['step']==expected,capture
 sidecar=books/'reader.sdr';sidecar.mkdir(exist_ok=True)
 (sidecar/'metadata.epub.lua').write_text("return { last_xpointer = '/k', percent_finished = 0.5 }")
 try:
  capture=run('setup-koreader-preview-'+suffix,wide,steps=start+next_step*3,setup=True)
  assert capture['step']=='Koreader',capture
 finally:shutil.rmtree(sidecar)
 if a.phase=='after':
  controls=library['controls']+middle['controls']+last['controls']
  assert not any(c['label']=='Rescan Library'for c in controls)
  assert any(c['label']=='Show empty folders'for c in controls)
report={'phase':a.phase,'parent_commit':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),
        'binary_sha256':binary_hash,'cases':records}
assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==binary_hash,'binary changed during captures'
if a.phase=='after':
 before=json.loads((a.out/'before/receipts.json').read_text())
 originals={c['name']:c for c in before['cases']}
 for c in records:
  assert c['settings']==originals[c['name']]['settings'],('settings changed on passive visit',c['name'])
(out/'receipts.json').write_text(json.dumps(report,indent=2)+'\n')
print('PASS',len(records),'representative host frames',out)
