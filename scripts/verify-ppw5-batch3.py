#!/usr/bin/env python3
"""Batch 3 focused host frames/journeys over disposable state; no device access."""
import argparse,hashlib,json,pathlib,shutil,subprocess
import sim
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--phase',choices=['before','after'],required=True)
p.add_argument('--out',type=pathlib.Path,default=pathlib.Path('/private/tmp/ppw5-b3-review'))
p.add_argument('--binary',type=pathlib.Path,default=sim.VERSO)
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
 sim.run(png,[*steps,'--settle'],state,size=((1648,1236)if wide else(1236,1648),300),screen=screen,
         env={'VERSO_STORAGE':str(root),'VERSO_KOREADER':str(koreader)},log=out/(name+'.log'))
 capture=json.loads(png.with_suffix('.state.json').read_text())
 records.append({'name':name,'state':capture,'settings':json.loads((state/'settings.json').read_text())})
 print(a.phase,name,capture['screen'],capture.get('step',''),flush=True)
 return capture
for wide in [False,True]:
 suffix='landscape'if wide else'portrait';w,h=(480,360)if wide else(360,480)
 library=run('settings-library-'+suffix,wide,'settings/library')
 nxt=logical(wide,w-34,h-22)
 last=run('settings-library-last-'+suffix,wide,'settings/library',nxt*(library['pages']-1))
 run('settings-reading-'+suffix,wide,'settings/reading')
 display=run('settings-display-'+suffix,wide,'settings/display')
 run('settings-display-last-'+suffix,wide,'settings/display',nxt*(display['pages']-1))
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
  assert not any(c['label']=='Rescan Library'for c in library['controls']+last['controls'])
  assert any(c['label']=='Show empty folders'for c in library['controls']+last['controls'])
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
