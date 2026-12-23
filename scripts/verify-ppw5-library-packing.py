#!/usr/bin/env python3
import sys,json,pathlib,hashlib,subprocess
import sim
phase = sys.argv[1]
base = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else sim.ROOT / 'target/ppw5-qa/packing'
out = base / phase
out.mkdir(parents=True, exist_ok=True)
work=pathlib.Path('/private/tmp/ppw5-packing');records=[]
for n in [1,8]:
 roots=[work/f'Library {i}'for i in range(n)]
 for r in roots:r.mkdir(parents=True,exist_ok=True)
 for wide in [False,True]:
  suf='landscape'if wide else'portrait';name=f'{n}-folders-{suf}'
  data=sim.state(work/(phase+name),roots)
  w,h=(480,360)if wide else(360,480)
  steps=[];pages=1
  for i in range(1,30):
   png=out/(name+f'-{i}.png')
   sim.run(png,steps+['--settle'],data,size=((1648,1236)if wide else(1236,1648),300),device='pw5',screen='settings/library')
   state=json.loads(png.with_suffix('.state.json').read_text());pages=state['pages']
   records.append({'name':name,'state':state})
   assert all(c['rect'][3]>=151 for c in state['controls'])
   if i>=pages:break
   steps+=['--tap',f'{round((w-34)*1236/360)},{round((h-22)*1236/360)}']
  print(phase,name,pages,flush=True)
(out/'receipts.json').write_text(json.dumps({'binary':hashlib.sha256(sim.VERSO.read_bytes()).hexdigest(),'cases':records},indent=2)+'\n')
