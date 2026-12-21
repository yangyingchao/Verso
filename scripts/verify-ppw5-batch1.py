#!/usr/bin/env python3
"""Focused Batch 1 host journeys using disposable fixtures; no device deployment.
Run after cargo build -p verso. Uses existing sim helper; no performance comparison.
"""
import sys,pathlib,json,shutil
import sim
out=pathlib.Path('/private/tmp/ppw5-batch1-host');out.mkdir(exist_ok=True)
root=out/'storage';docs=root/'documents';extra=root/'Separate'
docs.mkdir(parents=True,exist_ok=True);extra.mkdir(exist_ok=True)
shutil.copyfile(sim.FIXTURES/'reader.epub',docs/'reader.epub')
results=[]
def run(name,steps=(),setup=False,empty=False):
 state=sim.state(out/(name+'-data'),docs,{'setup_done':not setup})
 png=out/(name+'.png')
 sim.run(png,[*steps,'--settle'],state,size=((1236,1648),300),env={'VERSO_STORAGE':str(root),'RUST_LOG':'info'},log=out/(name+'.log'))
 data=json.loads(png.with_suffix('.state.json').read_text());results.append({'name':name,'state':data,'settings':json.loads((state/'settings.json').read_text())})
 if name == 'onboarding-folder-picker': assert data['screen']=='FolderPicker', data
 if name == 'onboarding-added':
  assert data['screen']=='SetupScreen' and data['step']=='Library', data
  assert str(extra) in results[-1]['settings']['library_folders'], results[-1]
 if name == 'home-first-use': assert not data['home']['visible'] and data['home']['prompt']=='Open Library to find a book.', data
 print(name, data['screen'], data.get('step', ''), flush=True)
 return data,state
scale=1236/360
def tap(x,y):return ['--tap',f'{round(x*scale)},{round(y*scale)}']
run('welcome',setup=True)
run('onboarding-library',tap(180,391),setup=True)
run('onboarding-folder-picker',tap(180,391)+tap(100,394),setup=True)
run('onboarding-added',tap(180,391)+tap(100,394)+tap(180,148)+tap(284,451),setup=True)
run('home-first-use')
(out/'receipts.json').write_text(json.dumps(results,indent=2))
