#!/usr/bin/env python3
"""Arrange native owner correction frames without changing their contents."""
from pathlib import Path
from PIL import Image,ImageDraw,ImageFont,ImageOps
root=Path('docs/ppw5-physical-qa/layout-corrections')
font=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf',18)
title=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial Bold.ttf',24)
groups={
 'layout':[('Folder browser','folders-long'),('Turning pages','turning'),('Library & Home / first page','settings'),('Library & Home / last page','settings-last')],
 'progress':[('Homepage progress popup','home-progress')],
}
for group,rows in groups.items():
 image=Image.new('RGB',(1800,110+490*len(rows)),'#e8e8e8');d=ImageDraw.Draw(image)
 d.text((16,10),'PPW5 owner layout corrections / '+group,font=title,fill='black')
 d.text((16,45),'Native frames. Portrait 1236 x 1648. Landscape 1648 x 1236. Full-resolution originals in evidence.',font=font,fill='black')
 for col,(phase,suf) in enumerate([('before','portrait'),('after','portrait'),('before','landscape'),('after','landscape')]):
  d.text((col*450+14,78),phase+' / '+suf,font=font,fill='black')
  for row,(label,name) in enumerate(rows):
   frame=Image.open(root/'evidence'/phase/(name+'-'+suf+'.png')).convert('RGB')
   frame=ImageOps.contain(frame,(430,444))
   image.paste(frame,(col*450+(450-frame.width)//2,110+row*490+28))
   d.text((col*450+14,110+row*490+3),label,font=font,fill='black')
 image.save(root/(group+'.jpg'),quality=91)
 print(root/(group+'.jpg'))
