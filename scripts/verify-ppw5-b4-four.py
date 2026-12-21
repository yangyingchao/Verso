#!/usr/bin/env python3
"""Four owner-corrected B4 requirements, isolated native host evidence."""
import argparse, hashlib, json, pathlib, shutil, subprocess
import sim
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--phase',choices=['before','after'],required=True)
p.add_argument('--binary',type=pathlib.Path,default=sim.VERSO)
p.add_argument('--out',type=pathlib.Path,default=pathlib.Path('/private/tmp/ppw5-b4-four'))
a=p.parse_args();sim.VERSO=a.binary.resolve();identity=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
out=a.out/a.phase;out.mkdir(parents=True,exist_ok=True)
root=a.out/'storage';books=root/'documents';books.mkdir(parents=True,exist_ok=True)
shutil.copyfile(sim.FIXTURES/'reader.epub',books/'reader.epub');records=[]
def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def at(x,y):return ['--tap',f'{round(x*1236/360)},{round(y*1236/360)}']
def run(name,wide,steps=(),settings=None,screen='home',record=True):
 settings=dict(settings or{});settings.setdefault('orientation','landscape'if wide else'portrait')
 data=sim.state(out/(name+'-data'),books,settings);png=out/(name+'.png')
 # Headless size describes the native portrait panel; the saved/shown native
 # orientation performs the actual canvas turn, just as on the device.
 sim.run(png,[*steps,'--settle'],data,size=((1236,1648),300),device='pw5',screen=screen,
         env={'VERSO_STORAGE':str(root),'VERSO_SIM_FILES':str(root/'files')},log=out/(name+'.log'))
 state=json.loads(png.with_suffix('.state.json').read_text())
 if record:records.append({'name':name,'state':state,'settings':json.loads((data/'settings.json').read_text())})
 print(a.phase,name,state['screen'],flush=True);return state
for wide in [False,True]:
 suffix='landscape'if wide else'portrait';w,h=(480,360)if wide else(360,480)
 home=run('home-seed-'+suffix,wide,record=False)
 steps=tap(home['navigation']['library'])+['--settle']
 library=run('library-trigger-'+suffix,wide,steps)
 assert library['viewport']==([1648,1236]if wide else[1236,1648])
 menu=run('library-popup-'+suffix,wide,steps+tap(library['library']['overflow']))
 assert menu['library_options']['actions']
 opening=['--swipe','700,10,700,800']
 drawer=run('drawer-seed-'+suffix,wide,opening,record=False)
 orientation=next(t['rect']for t in drawer['drawer']['tiles']if t['id']=='orientation')
 child=run('drawer-orientation-'+suffix,wide,opening+tap(orientation))
 if a.phase=='after'and wide:
  assert child['drawer']['rect']==[659,0,989,1236]
  rows=child['drawer']['orientation_arrows'][:3]
  assert len({r[0]for r in rows})==1
  assert max(r[3]for r in rows)-min(r[3]for r in rows)<=1
  assert abs((rows[1][1]-rows[0][1])-(rows[2][1]-rows[1][1]))<=1
 for flipped in [False,True]:
  state=('landscape'if wide else'portrait')+('_flipped'if flipped else'')
  r=run('settings-'+('flipped-'if flipped else'')+suffix,wide,settings={'orientation':state},screen='settings/orientation')
  choices=r['overlay']['orientation_choices'];assert len(choices)==4
  if a.phase=='after':
   assert r['overlay']['shown_orientation']==state
   frames=[c['preview']for c in choices]
   assert len({(f['w'],f['h'])for f in frames})==1
   assert all((f['w']>f['h'])==wide for f in frames)
   current={'portrait':0,'landscape':1,'portrait_flipped':2,'landscape_flipped':3}[state]
   assert [c['turns']for c in choices]==[(i-current)%4 for i in range(4)]
 s=sim.Screen(1648 if wide else 1236,1236 if wide else 1648,300)
 layout=steps+tap(library['library']['visible'][0]['cover'])+['--settle']+at(w/2,h-20)+s.menu_button(3)
 geometry=[]
 for name,values,selected in [('default',(2,2,3),2),('top-only',(12,2,3),0),('bottom-only',(2,12,3),1),('side-only',(2,2,15),2),('combined',(12,7,15),2)]:
  margins=dict(zip(['top','bottom','sides'],values))
  choice=at(240+(selected+.5)*230/3,259)if wide else at(248,304+selected*36)
  r=run('margins-'+name+'-'+suffix,wide,layout+choice,{'page_layout':{'margins':margins}})
  assert r['overlay']=='layout'and r['draft']['margin']==selected and r['layout']['margins']==margins
  if a.phase=='after':geometry.append(r['margin_guide']['text'])
 if a.phase=='after':assert all(g==geometry[0]for g in geometry)
assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==identity
if a.phase=='after':
 before={r['name']:r for r in json.loads((a.out/'before/receipts.json').read_text())['cases']}
 for r in records:assert r['settings']==before[r['name']]['settings'],r['name']
(out/'receipts.json').write_text(json.dumps({'phase':a.phase,'source_parent':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'binary_sha256':identity,'cases':records},indent=2)+'\n')
print('PASS',len(records),'focused native journeys',flush=True)
