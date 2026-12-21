#!/usr/bin/env python3
"""B4 disposable host journeys; Transfer uses the existing loopback/fake-radio simulator."""
import argparse,hashlib,json,pathlib,shutil,subprocess
import sim
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--phase',choices=['before','after'],required=True)
p.add_argument('--binary',type=pathlib.Path,default=sim.VERSO)
p.add_argument('--out',type=pathlib.Path,default=pathlib.Path('/private/tmp/ppw5-b4-review'))
p.add_argument('--margins-only',action='store_true',help='Refresh only the two Reader Layout captures per orientation')
a=p.parse_args();sim.VERSO=a.binary.resolve();binary_hash=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
out=a.out/a.phase;out.mkdir(parents=True,exist_ok=True);root=a.out/'storage';books=root/'documents';books.mkdir(parents=True,exist_ok=True)
for i in range(24):
 f=books/f'Book {i:02}.epub'
 if not f.exists():sim.epub(f,f'Book {i:02}',author='PPW5 fixture',chars=8000)
for i in range(12):(books/f'Empty {i:02}').mkdir(exist_ok=True)
records=json.loads((out/'receipts.json').read_text())['cases']if a.margins_only else[]
if a.margins_only:records=[r for r in records if not r['name'].startswith('margins-')]
def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def at(x,y):
 scale=1236/360;return ['--tap',f'{round(x*scale)},{round(y*scale)}']
def run(name,wide,steps=(),data=None,screen='home',settings=None,record=True):
 if data is None:data=sim.state(out/(name+'-data'),books,settings or{})
 png=out/(name+'.png')
 sim.run(png,[*steps,'--settle'],data,size=((1648,1236)if wide else(1236,1648),300),device='pw5',screen=screen,
         env={'VERSO_STORAGE':str(root)},log=out/(name+'.log'))
 state=json.loads(png.with_suffix('.state.json').read_text())
 if record:records.append({'name':name,'state':state,'settings':json.loads((data/'settings.json').read_text())})
 print(a.phase,name,state['screen'],flush=True)
 return state,data
def fixture(name,wide,mode):
 data=sim.state(out/(name+'-seed'),books)
 run(name+'-scan',wide,data=data,record=False)
 index=json.loads((data/'library.json').read_text())
 entries=sorted(index['books'],key=lambda b:b['path']);(data/'books').mkdir(exist_ok=True)
 for i,b in enumerate(entries):
  flags={}
  if mode in ['insufficient','sufficient']and i<2:flags={'position':'fixture-anchor','page':3,'progress':2500,'last_opened':10-i}
  elif mode=='zero':flags={'finished':True,'last_opened':1,'hidden_from_continue':True}
  elif mode=='history-only'and i==0:flags={'finished':True,'last_opened':1}
  elif mode=='insufficient'and i>=4:flags={'finished':True,'last_opened':1,'hidden_from_continue':True}
  if flags:(data/'books'/(b['id']+'.json')).write_text(json.dumps(flags))
 (data/'home.json').unlink(missing_ok=True)
 run(name+'-rebuild',wide,data=data,record=False)
 return data
for wide in [False,True]:
 suffix='landscape'if wide else'portrait';width,height=(480,360)if wide else(360,480)
 if a.margins_only:
  first=json.loads((out/('home-first-use-'+suffix+'.state.json')).read_text())
  library=json.loads((out/('library-'+suffix+'.state.json')).read_text())
  s=sim.Screen(1648 if wide else 1236,1236 if wide else 1648,300)
  steps=tap(first['navigation']['library'])+['--settle']+tap(library['library']['visible'][0]['cover'])+['--settle']+at(width/2,height-20)+s.menu_button(3)
  for name,settings in [('default',{}),('custom',{'page_layout':{'margins':{'top':12,'bottom':7,'sides':15}}})]:
   r,_=run('margins-'+name+'-'+suffix,wide,steps,settings=settings);assert r['overlay']=='layout'
  continue
 first,data=run('home-first-use-'+suffix,wide)
 assert not first['home']['candidates']and first['home']['featured']is None
 guidance=tap(first['navigation']['open_library'])if a.phase=='after'else(at(204,167)if wide else at(180,194))
 opened,_=run('home-first-use-open-'+suffix,wide,guidance)
 if a.phase=='after':assert opened['screen']=='Library'
 for mode in ['zero','insufficient','sufficient','history-only']:
  seed=fixture('home-'+mode+'-'+suffix,wide,mode)
  result,_=run('home-'+mode+'-'+suffix,wide,data=seed)
  if a.phase=='after':
   count=len(result['home']['candidates']);assert count==(0 if mode=='zero'else 3 if mode=='insufficient'else(15 if wide else 12))
   if mode=='history-only':assert result['home']['featured']is None
   if mode=='sufficient':assert result['home']['pages']==3
  if mode=='sufficient':
   r=result['home']['body'];x=r[0]+r[2]//2;y=r[1]+r[3]//2;swipe=['--swipe',f'{x},{y},{x-250},{y}']
   second,_=run('home-sufficient-page2-'+suffix,wide,swipe,data=seed)
   third,_=run('home-sufficient-page3-'+suffix,wide,swipe*2,data=seed)
   if a.phase=='after':
    assert second['home']['page']==2 and third['home']['page']==3
    cards=[c['id']for r in [result,second,third]for c in r['home']['visible']]
    assert len(set(cards))==len(cards)
 library_steps=tap(first['navigation']['library'])+['--settle']
 library,_=run('library-'+suffix,wide,library_steps)
 assert library['library']['previous']==[0,0,0,0]and library['library']['next']==[0,0,0,0]
 transfer,_=run('library-transfer-'+suffix,wide,library_steps+at(width-72,23))
 if a.phase=='after':
  assert transfer['screen']=='Library'and transfer['transfer_prompt']
  active,_=run('library-transfer-start-'+suffix,wide,library_steps+at(width-72,23)+tap(transfer['transfer_prompt']['start']))
  assert active['screen']=='TransferScreen'
  cancelled,_=run('library-transfer-cancel-'+suffix,wide,library_steps+at(width-72,23)+tap(transfer['transfer_prompt']['cancel']))
  assert cancelled['screen']=='Library'and 'transfer_prompt'not in cancelled
 menu_steps=library_steps+at(401 if wide else 323,69)
 menu,_=run('library-options-'+suffix,wide,menu_steps)
 if a.phase=='after':
  actions=menu['library_options']['actions'];assert all(r['icon']for r in actions)
  panel=menu['library_options']['panel'];scale=1236/360
  assert panel[0]>=0 and panel[1]>=44*scale-1
  assert panel[0]+panel[2]<=(1648 if wide else 1236) and panel[1]+panel[3]<=(1236 if wide else 1648)-44*scale+1
  for action in actions:
   x,y,w,h=action['rect'];assert w>=44*scale-1 and h>=44*scale-1
   assert x>=panel[0] and y>=panel[1] and x+w<=panel[0]+panel[2] and y+h<=panel[1]+panel[3]
  choice=next(r['rect']for r in actions if r['label']=='Show empty folders')
  selected,state=run('library-empty-folders-'+suffix,wide,menu_steps+tap(choice))
  assert selected['library']['empty']['count']==12
  assert len(selected['library']['empty']['visible'])==(5 if wide else 3)
  assert json.loads((state/'settings.json').read_text())['show_empty_folders']is True
  reopened,_=run('library-empty-restart-'+suffix,wide,library_steps,data=state)
  assert reopened['library']['empty']['count']==12
  checked,_=run('library-options-checked-'+suffix,wide,menu_steps,data=state)
  assert checked['library_options']
  # Dismissing contact over Transfer does not open it; next independent contact may.
  dismissed,_=run('library-outside-'+suffix,wide,menu_steps+at(width-72,23))
  assert dismissed['screen']=='Library'and 'library_options'not in dismissed
  following,_=run('library-outside-then-transfer-'+suffix,wide,menu_steps+at(width-72,23)+at(width-72,23))
  assert following['screen']=='Library'and following['transfer_prompt']
 opening=['--swipe','700,10,700,800']
 drawer,_=run('drawer-'+suffix,wide,opening)
 orient=next(t['rect']for t in drawer['drawer']['tiles']if t['id']=='orientation')
 run('drawer-orientation-'+suffix,wide,opening+tap(orient))
 # Production Reader → existing menu → Page layout. No live books/state.
 s=sim.Screen(1648 if wide else 1236,1236 if wide else 1648,300)
 layout_steps=library_steps+tap(library['library']['visible'][0]['cover'])+['--settle']+at(width/2,height-20)+s.menu_button(3)
 default,_=run('margins-default-'+suffix,wide,layout_steps)
 custom,_=run('margins-custom-'+suffix,wide,layout_steps,settings={'page_layout':{'margins':{'top':12,'bottom':7,'sides':15}}})
 assert default['overlay']==custom['overlay']=='layout'
 assert custom['layout']['margins']=={'top':12,'bottom':7,'sides':15}
report={'phase':a.phase,'source_parent':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),
        'binary_sha256':binary_hash,'preset':'pw5','cases':records}
assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==binary_hash
(out/'receipts.json').write_text(json.dumps(report,indent=2)+'\n')
print('PASS',len(records),'B4 host journeys')
