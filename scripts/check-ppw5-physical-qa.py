from pathlib import Path
import json,struct
out=Path(__file__).resolve().parents[1] / 'target/ppw5-qa/evidence'
def state(name,phase='after'):return json.loads((out/phase/(name+'.state.json')).read_text())
def inside(r,w,h):return min(r)>=0 and r[0]+r[2]<=w and r[1]+r[3]<=h
def overlaps(a,b):return a[0]<b[0]+b[2]and a[0]+a[2]>b[0]and a[1]<b[1]+b[3]and a[1]+a[3]>b[1]
for suffix,w,h in [('portrait',1236,1648),('landscape',1648,1236)]:
 for png in (out/'after').glob('*-'+suffix+'.png'):
  assert struct.unpack('>II',png.read_bytes()[16:24])==(w,h)
 f=state('folders-long-'+suffix)
 assert not f['note_visible']and not f['eligible']
 assert f['capacity']==(6 if w<h else 3)
 assert f['footer'][1]+f['footer'][3]==h-round(60*1236/360)
 s=state('folders-short-'+suffix)
 assert s['eligible']and s['up']and s['pages']==1 and not s['entries']
 home=state('home-return-'+suffix)
 assert home['screen']=='Home' and home['home']['open_library_enabled']
 lib=state('library-'+suffix)
 assert lib['library']['previous']==lib['library']['next']==[0,0,0,0]
 for k in ['search','stats','transfer','quit']:
  assert home['navigation'][k]==lib['navigation'][k]
  assert home['navigation'][k][2]>=151 and home['navigation'][k][3]>=151
 assert home['navigation']['refresh']==[0,0,0,0]
 assert state('transfer-'+suffix)['screen']=='TransferScreen'
 assert state('quit-'+suffix)['exit_feedback']
 menu=state('home-progress-'+suffix)
 panel=menu['progress_menu']['panel']
 assert menu['screen']=='Home'and inside(panel,w,h)
 assert not overlaps(panel,menu['home']['progress_hit'])
 assert all(inside(r,w,h)and r[3]>=151 for r in menu['progress_menu']['display'])
 assert menu['progress_menu']['scope'][3]>=151
 setting=state('settings-progress-'+suffix)['progress_picker']
 assert inside(setting['panel'],w,h)
 assert [x['label']for x in setting['actions']]==['Page position','Pages left','Time left']
 notes=state('reader-popup-'+suffix)
 assert notes['overlay']=='annotations'and len(notes['annotations']['menu'])==2
 assert state('turning-'+suffix)['step']=='Turning'
 assert state('calendar-'+suffix)['screen']=='Statistics'
 assert state('calendar-'+suffix)['tab']=='Calendar'
 print('PASS native geometry, complete targets, direct Transfer, primary state, grouped progress, Reader popup, Quit and Calendar',suffix)
print('PASS all final PNG dimensions')
