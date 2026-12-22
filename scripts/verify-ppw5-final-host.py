#!/usr/bin/env python3
"""Bounded final host boundaries, isolated data; accepted visual evidence reused."""
import hashlib,json,pathlib,shutil
import sim
out=pathlib.Path('/private/tmp/ppw5-final-host');out.mkdir(exist_ok=True)
root=out/'storage';docs=root/'documents';added=root/'Added'
for folder in [docs,added]:folder.mkdir(parents=True,exist_ok=True)
shutil.copyfile(sim.FIXTURES/'reader.epub',docs/'Reader.epub')
sim.epub(added/'Added.epub','Added discovery',chars=8000)
binary=hashlib.sha256(sim.VERSO.read_bytes()).hexdigest();records=[]
def tap(r):
    if isinstance(r,dict):r=[r[k]for k in ['x','y','w','h']]
    return ['--tap',f'{r[0]+r[2]//2},{r[1]+r[3]//2}']
def at(x,y):return ['--tap',f'{round(x*1236/360)},{round(y*1236/360)}']
def run(name,steps=(),data=None,settings=None,screen=None):
    if data is None:data=sim.state(out/(name+'-data'),[docs,added],settings or{})
    png=out/(name+'.png')
    sim.run(png,[*steps,'--settle'],data,size=((1236,1648),300),device='pw5',screen=screen,
            env={'VERSO_STORAGE':str(root),'RUST_LOG':'info','VERSO_TRANSFER_PORT':'0'},log=out/(name+'.log'))
    state=json.loads(png.with_suffix('.state.json').read_text())
    records.append({'name':name,'state':state,'settings':json.loads((data/'settings.json').read_text())})
    print(name,state['screen'],flush=True);return state,data
# One real process traverses all five onboarding pages; screenshots are incidental.
finish=at(180,391)+['--settle']+at(294,448)*3+at(280,448)
home,data=run('onboarding-home',finish,settings={'setup_done':False})
assert home['screen']=='Home' and records[-1]['settings']['setup_done']
library,_=run('discovery-library',tap(home['navigation']['library']),data=data)
assert library['screen']=='Library' and len(library['library']['visible'])==2
assert len(json.loads((data/'library.json').read_text())['books'])==2
assert set(records[-1]['settings']['library_folders'])=={str(docs),str(added)}
# Open a discovered file, turn the live app, quit normally, then reopen from disk.
folder,_=run('added-folder',tap(home['navigation']['library'])+['--settle']+tap(library['library']['visible'][0]['cover']),data=data)
assert folder['screen']=='Library' and folder['library']['visible'][0]['id']
open_steps=tap(home['navigation']['library'])+['--settle']+tap(folder['library']['visible'][0]['cover'])+['--settle']
reader,_=run('reader-rotated',open_steps+['--swipe','700,10,700,800']+at(69,232)+at(69,103),data=data)
assert reader['screen']=='Reader' and reader['viewport']==[1648,1236] and reader['ready']
book_id=reader['book'];saved=data/'books'/f'{book_id}.json'
assert saved.exists();book_before=json.loads(saved.read_text());assert book_before.get('position')
reopened,_=run('restart-home',data=data)
assert reopened['screen']=='Home' and records[-1]['settings']['orientation']=='landscape'
assert json.loads(saved.read_text())==book_before
assert reopened['home']['visible'], 'real reading history enables discovered recommendations'
# Direct Library entry opens a loopback session. Done must finish cleanup before returning.
wide_library,_=run('landscape-library',tap(reopened['navigation']['library']),data=data)
assert wide_library['screen']=='Library'
transfer_steps=tap(reopened['navigation']['library'])+['--settle']+tap(wide_library['navigation']['transfer'])
back,_=run('transfer-done',transfer_steps+['--settle']+at(434,24),data=data)
log=(out/'transfer-done.log').read_text()
assert back['screen']=='Library' and 'Wi-Fi transfer: stopped (Done)' in log
assert 'web app: serving on 127.0.0.1:' in log and 'web app: stopped' in log
assert 'cleanup not acknowledged' not in log
# Existing Library Settings pager stays at the bottom and retains saved values.
settings,state=run('settings-library',screen='settings/library')
assert settings['pages']>1
last,_=run('settings-last',at(326,458)*(settings['pages']-1),data=state,screen='settings/library')
assert last['page']==last['pages']
assert records[-1]['settings']==records[-2]['settings']
assert hashlib.sha256(sim.VERSO.read_bytes()).hexdigest()==binary
(out/'receipts.json').write_text(json.dumps({'binary_sha256':binary,'normal_quit_and_restart_book_state_equal':True,'cases':records},indent=2)+'\n')
print('PASS',len(records),'bounded host boundaries',flush=True)
