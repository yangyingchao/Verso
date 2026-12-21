#!/usr/bin/env python3
"""Focused Batch 2 simulator receipts. Disposable state; no device connection.
Run each phase with the corresponding built binary, then compare its PNGs.
"""
import argparse, hashlib, json, pathlib, shutil, subprocess
import sim

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('--phase', choices=['before','after'],required=True)
parser.add_argument('--arrows-only',action='store_true',help='Use retained after snapshots for focused arrow journeys')
parser.add_argument('--binary',type=pathlib.Path)
parser.add_argument('--out',type=pathlib.Path,default=pathlib.Path('/private/tmp/verso-ppw5-batch2-review'))
a=parser.parse_args()
if a.binary:sim.VERSO=a.binary.resolve()
out=a.out/a.phase;out.mkdir(parents=True,exist_ok=True)
root=a.out/'storage';books=root/'documents';books.mkdir(parents=True,exist_ok=True)
for i in range(40):shutil.copyfile(sim.FIXTURES/'reader.epub',books/f'Book {i:02}.epub')
for i in range(12):(books/f'Empty {i:02}').mkdir(exist_ok=True)
records=[]

def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']

def run(name,wide,screen,steps=(),settings=None):
 data=sim.state(out/(name+'-data'),books,{'show_empty_folders':True,**(settings or{})})
 png=out/(name+'.png')
 sim.run(png,[*steps,'--settle'],data,size=((1648,1236)if wide else(1236,1648),300),screen=screen,
         env={'VERSO_STORAGE':str(root)},log=out/(name+'.log'))
 state=json.loads(png.with_suffix('.state.json').read_text())
 saved=json.loads((data/'settings.json').read_text())
 records.append({'name':name,'state':state,'saved_page_numbers':saved.get('page_numbers'),'saved_koreader_progress':saved.get('koreader_progress',True)})
 print(a.phase,name,state['screen'],flush=True)
 return state

for wide in ([] if a.arrows_only else [False,True]):
 suffix='landscape'if wide else'portrait'
 reading=run('reading-'+suffix,wide,'settings/reading')
 row=next(r for r in reading['rows']if r['id']=='page_numbers')['rect']
 steps=tap(row)
 picker=run('page-numbers-'+suffix,wide,'settings/reading',steps)
 assert picker['picker']['title']=='Page numbers'
 option=picker['picker']['options'][1]['rect']
 selected=run('selected-'+suffix,wide,'settings/reading',steps+tap(option))
 assert selected['picker']is None and records[-1]['saved_page_numbers']=='book'
 dismissed=run('outside-'+suffix,wide,'settings/reading',steps+['--tap','60,330'])
 assert dismissed['picker']is None
 run('font-'+suffix,wide,'settings/interface-font')
 folders=run('folders-'+suffix,wide,'settings/library',settings={'library_folders':[str(books),*[str(root/f'Source {i:02}')for i in range(12)]]})
 assert folders['pages']>1
 home=run('home-'+suffix,wide,'home')
 library_steps=tap(home['navigation']['library'])
 library=run('library-'+suffix,wide,'home',library_steps)
 assert library['library']['pages']>1
 # The same original panel owner supplies viewport-clamped browse choices.
 run('browse-menu-'+suffix,wide,'home',library_steps+tap(library['library']['header']))
 # Text shaping may be on the next complete-row Settings page.
 prefix=[];visible=reading
 for page in range(reading['pages']):
  shaping=next((r for r in visible['rows']if r['id']=='shaping'),None)
  if shaping:
   run('shaping-'+suffix,wide,'settings/reading',prefix+tap(shaping['rect']));break
  prefix+=['--swipe','100,200,100,0']
  visible=run('reading-next-'+suffix,wide,'settings/reading',prefix)
 else:raise AssertionError('Text shaping not reachable')

if a.arrows_only:
 assert a.phase=='after','Arrow snapshots are supplied by the after phase'
 for wide in [False,True]:
  suffix='landscape'if wide else'portrait'
  library=json.loads((out/f'library-{suffix}.state.json').read_text())['library']
  home=json.loads((out/f'home-{suffix}.state.json').read_text())
  enter=tap(home['navigation']['library'])+['--settle']
  prev=tap(library['previous']);nxt=tap(library['next'])
  for label,steps,want in [('previous-disabled',prev,1),('next',nxt,2),('next-previous',nxt+prev,1),
                          ('last-next-disabled',nxt*library['pages'],library['pages'])]:
   state=run('arrows-'+label+'-'+suffix,wide,'home',enter+steps)
   assert state['library']['page']==want,(label,state['library'])
  counter=library['empty']['pager'];scale=1236/360
  x=counter[0]+counter[2]/2;y=counter[1]+counter[3]/2
  if wide:y+=44*scale
  else:x=counter[0]+counter[2]+18*scale
  state=run('arrows-empty-next-'+suffix,wide,'home',enter+['--tap',f'{round(x)},{round(y)}'])
  assert state['library']['empty']['page']==2 and state['library']['page']==1
  state=run('arrows-menu-outside-'+suffix,wide,'home',enter+tap(library['header'])+['--tap','1200,600'])
  assert 'browse_picker'not in state and state['library']['page']==1

report={'phase':a.phase,'native_checkpoint':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),
        'binary_sha256':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':records}
(out/('arrow-receipts.json'if a.arrows_only else'receipts.json')).write_text(json.dumps(report,indent=2)+'\n')
print('PASS',len(records),'focused simulator scenarios',out)
