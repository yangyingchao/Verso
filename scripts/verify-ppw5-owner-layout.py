#!/usr/bin/env python3
"""Native PW5 captures for the bounded owner layout corrections."""
import hashlib,json,pathlib,shutil,subprocess
import sim
out=pathlib.Path('docs/ppw5-physical-qa/layout-corrections/evidence/after')
out.mkdir(parents=True,exist_ok=True)
work=pathlib.Path('/private/tmp/ppw5-owner-layout')
root=work/'storage';books=root/'documents'
books.mkdir(parents=True,exist_ok=True)
shutil.copyfile(sim.FIXTURES/'reader.epub',books/'Reader.epub')
for i in range(22):(root/f'Folder {i:02}').mkdir(exist_ok=True)
records=[]
identity=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()
def tap(r):
 if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
 return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def at(x,y):return ['--tap',f'{round(x*1236/360)},{round(y*1236/360)}']
def run(name,wide,steps=(),screen='home',settings=None,data=None,review=True):
 if data is None:data=sim.state(work/(name+'-data'),books,settings or {})
 png=(out if review else work)/(name+'.png')
 sim.run(png,[*steps,'--settle'],data,size=((1648,1236)if wide else(1236,1648),300),
         device='pw5',screen=screen,env={'VERSO_STORAGE':str(root),'RUST_LOG':'warn'},log=png.with_suffix('.log'))
 state=json.loads(png.with_suffix('.state.json').read_text())
 if review:records.append({'name':name,'state':state,'settings':json.loads((data/'settings.json').read_text())})
 print(name,state['screen'],flush=True)
 return state,data
for wide in [False,True]:
 suf='landscape'if wide else'portrait';w,h=(480,360)if wide else(360,480)
 settings,_=run('settings-'+suf,wide,screen='settings/library')
 pages=[settings]
 next_page=at(w-34,h-22)
 for i in range(1,settings['pages']):
  page,_=run(('settings-last-'if i==settings['pages']-1 else f'settings-{i}-')+suf,
             wide,next_page*i,screen='settings/library')
  pages.append(page)
 assert all(c['label']!='Home progress'for s in pages for c in s['controls'])
 add=next(c['rect']for c in settings['controls']if c['label']=='Add Library folder')
 folders,_=run('folders-long-'+suf,wide,tap(add),screen='settings/library')
 assert folders['capacity']==(4 if wide else 7)
 assert len(folders['rows'])==folders['capacity']
 assert min(r[3]for r in folders['rows'])>=151
 assert max(r[3]for r in folders['rows'])-min(r[3]for r in folders['rows'])<=1
 assert folders['footer'][1]+folders['footer'][3]==(1236 if wide else 1648)-round(60*1236/360)
 assert 0<=folders['footer'][1]-(folders['list'][1]+sum(r[3]for r in folders['rows']))<folders['capacity']
 first=folders['rows'][1]
 short,_=run('folders-short-'+suf,wide,tap(add)+tap(first),screen='settings/library',review=False)
 assert short['up']and short['eligible']and not short['entries']and short['pages']==1
 start=at(w/2,h-89)+['--settle']
 nxt=at(w-66,h-32)+['--settle']
 turning,_=run('turning-'+suf,wide,start+nxt,screen=None,settings={'setup_done':False})
 assert turning['step']=='Turning'
 t=turning['turning'];opts=t['options'];diagram=t['diagram']
 assert min(r[3]for r in opts)>=151
 if wide:
  assert len(set(r[0]for r in opts))==1 and opts[0][1]<opts[1][1]<opts[2][1]
  assert opts[0][0]>=diagram[0]+diagram[2] and t['bookmark'][1]>=opts[2][1]+opts[2][3]
 else:
  assert len(set(r[1]for r in opts))==1
  assert t['back'][1]-(t['bookmark'][1]+t['bookmark'][3])<=round(8*1236/360)+1
  assert diagram[3]>round(208*1236/360)
 home,data=run('home-empty-'+suf,wide,review=False)
 nav=tap(home['navigation']['library'])+['--settle']
 library,_=run('library-'+suf,wide,nav,review=False)
 steps=nav+tap(library['library']['visible'][0]['cover'])+['--settle']
 reader,_=run('reader-'+suf,wide,steps,data=data,review=False)
 assert reader['screen']=='Reader'
 home,_=run('home-reading-'+suf,wide,data=data,review=False)
 popup,_=run('home-progress-'+suf,wide,tap(home['home']['progress_hit']),data=data)
 assert len(popup['progress_menu']['display'])==3
 assert popup['progress_menu']['scope'][3]>=151
 assert popup['home']['progress_hit'][2]>0
 saved=json.loads((data/'settings.json').read_text())
 assert saved.get('home_progress_mode',0)==0 and not saved.get('home_chapter_scope',False)
assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==identity
(out/'receipts.json').write_text(json.dumps({'source_parent':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'binary_sha256':identity,'cases':records},indent=2)+'\n')
print('PASS',len(records),'native owner correction frames in both orientations')
