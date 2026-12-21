from PIL import Image,ImageOps,ImageDraw,ImageFont
from pathlib import Path
import json,sys
p=Path(sys.argv[1]if len(sys.argv)>1 else 'docs/ppw5-physical-qa/layout-corrections/packing')
font=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf',22)
sheet=Image.new('RGB',(1740,1600),'#eee');d=ImageDraw.Draw(sheet)
for row,name in enumerate(['1-folders-portrait','1-folders-landscape','8-folders-portrait','8-folders-landscape']):
 for col,phase in enumerate(['before','after']):
  records=json.loads((p/phase/'receipts.json').read_text())['cases']
  cases=[c for c in records if c['name']==name]
  count=cases[0]['state']['pages']
  d.text((col*870+12,row*400+8),f'{phase} / {name} / {count} pages / {len(cases[0]["state"]["controls"])} rows',fill='black',font=font)
  # First page demonstrates packing. Full-resolution captures retain every page.
  im=ImageOps.contain(Image.open(p/phase/(name+'-1.png')).convert('RGB'),(850,350))
  sheet.paste(im,(col*870+12,row*400+42))
sheet.save(p/'comparison.jpg',quality=92)
