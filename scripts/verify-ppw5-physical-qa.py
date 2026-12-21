#!/usr/bin/env python3
"""Bounded physical QA journeys on disposable native PW5 state."""
import argparse, hashlib, json, pathlib, shutil, subprocess
import sim
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--phase',choices=['before','after'],required=True)
p.add_argument('--binary',type=pathlib.Path,default=sim.VERSO)
p.add_argument('--only',default='')
a=p.parse_args()
only=a.only.split(',')if a.only else []
sim.VERSO=a.binary.resolve()
out=pathlib.Path('docs/ppw5-physical-qa/evidence')/a.phase
out.mkdir(parents=True,exist_ok=True)
root=pathlib.Path('/private/tmp/verso-physical-qa/storage')
books=root/'documents'
books.mkdir(parents=True,exist_ok=True)
shutil.copyfile(sim.FIXTURES/'reader.epub',books/'Reader.epub')
for i in range(22):(root/f'Folder {i:02}').mkdir(exist_ok=True)
records=[]
def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def at(x,y):return ['--tap',f'{round(x*1236/360)},{round(y*1236/360)}']
def run(name,wide,steps=(),screen='home',settings=None,data=None):
 fresh=data is None
 if fresh:data=pathlib.Path('/private/tmp/verso-physical-qa')/a.phase/(name+'-data')
 png=out/(name+'.png')
 cached=only and not any(name.startswith(prefix+'-')for prefix in only) and png.with_suffix('.state.json').exists()
 if cached:
  state=json.loads(png.with_suffix('.state.json').read_text())
 else:
  if fresh:data=sim.state(data,books,settings or {})
  sim.run(png,[*steps,'--settle'],data,size=((1648,1236)if wide else(1236,1648),300),
          device='pw5',screen=screen,env={'VERSO_STORAGE':str(root),'VERSO_SIM_TRANSFER':'phase=waiting','RUST_LOG':'warn'},log=out/(name+'.log'))
  state=json.loads(png.with_suffix('.state.json').read_text())
  print(a.phase,name,state['screen'],flush=True)
 records.append({'name':name,'state':state,'settings':json.loads((data/'settings.json').read_text())})
 return state,data
for wide in (False,True):
 suffix='landscape'if wide else'portrait';w,h=(480,360)if wide else(360,480)
 home,data=run('home-empty-'+suffix,wide)
 nav=tap(home['navigation']['library'])+['--settle']
 lib,_=run('library-'+suffix,wide,nav)
 run('home-return-'+suffix,wide,nav+tap(lib['navigation']['home']))
 run('transfer-'+suffix,wide,nav+tap(lib['navigation']['transfer']))
 run('library-overflow-'+suffix,wide,nav+tap(lib['library']['overflow']))
 run('quit-'+suffix,wide,tap(home['navigation']['quit']))
 settings,_=run('settings-library-'+suffix,wide,screen='settings/library')
 add=next(c['rect']for c in settings['controls']if c['label']=='Add Library folder')
 folders,_=run('folders-long-'+suffix,wide,tap(add),screen='settings/library')
 row=round(44*1236/360)
 first=folders['list']
 run('folders-short-'+suffix,wide,tap(add)+tap([first[0],first[1]+row,first[2],row]),screen='settings/library')
 nxt=at(w-34,h-22)
 progress,_=run('settings-library-last-'+suffix,wide,nxt*(settings['pages']-1),screen='settings/library')
 trigger=next(c['rect']for c in progress['controls']if c['label']=='Home progress')
 run('settings-progress-'+suffix,wide,nxt*(settings['pages']-1)+tap(trigger),screen='settings/library')
 start=at(w/2,h-89)+['--settle'];next_step=at(w-66,h-32)+['--settle']
 run('turning-'+suffix,wide,start+next_step,screen=None,settings={'setup_done':False})
 stats,_=run('calendar-'+suffix,wide,tap(home['navigation']['stats'])+(at(447,180)if wide else at(189,457)))
 # Build genuine indexed reading state using the existing reader, then return Home.
 layout=nav+tap(lib['library']['visible'][0]['cover'])+['--settle']
 reader,_=run('reader-'+suffix,wide,layout,data=data)
 menu_steps=layout+at(w/2,h-20)
 menu,_=run('reader-menu-'+suffix,wide,menu_steps)
 if menu.get('overlay')=='menu':
  tools=menu['menu_header'].get('tools')
  if tools is None:
   # The baseline lacks geometry diagnostics. Replay the unchanged toolbar
   # targets measured from the candidate, checking its semantic action order.
   tools=json.loads((out.parent/'after'/('reader-menu-'+suffix+'.state.json')).read_text())['menu_header']['tools']
   assert menu['actions']==[t['label']for t in tools]
  notes_steps=menu_steps+tap(next(t['rect']for t in tools if t['label']=='Notes'))
  notes,_=run('reader-notes-'+suffix,wide,notes_steps)
  run('reader-popup-'+suffix,wide,notes_steps+tap(notes['annotations']['overflow']))
 # The saved resume card is reconstructed from that Reader session.
 resumed,_=run('home-reading-'+suffix,wide,data=data)
 if resumed.get('home',{}).get('progress_hit',[0,0,0,0])[2] > 0:
  run('home-progress-'+suffix,wide,tap(resumed['home']['progress_hit']),data=data)
(out/'receipts.json').write_text(json.dumps({'source':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':records},indent=2)+'\n')
