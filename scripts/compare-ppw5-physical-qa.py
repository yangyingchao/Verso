#!/usr/bin/env python3
"""Arrange original native frames without altering their contents."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont, ImageOps
root=Path('docs/ppw5-physical-qa')
frames=root/'evidence'
font=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf',18)
title=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial Bold.ttf',24)
groups={
 'layout':[('Add Library folder','folders-long'),('Turning pages','turning'),('Home after Library','home-return'),('Direct File Transfer','transfer')],
 'popups':[('Library overflow reference','library-overflow'),('Settings Home progress','settings-progress'),('Home progress','home-progress'),('Reader Notes menu','reader-popup')],
 'feedback':[('Quit acknowledgement','quit'),('Calendar with incomplete history','calendar')],
}
for group,cases in groups.items():
 sheet=Image.new('RGB',(1800,110+490*len(cases)),'#e8e8e8')
 draw=ImageDraw.Draw(sheet)
 draw.text((16,10),'PPW5 Physical QA / '+group,font=title,fill='black')
 draw.text((16,45),'Native host frames. Portrait 1236 x 1648. Landscape 1648 x 1236. Raw images in evidence.',font=font,fill='black')
 for col,(phase,suffix) in enumerate([('before','portrait'),('after','portrait'),('before','landscape'),('after','landscape')]):
  draw.text((col*450+14,78),phase+' / '+suffix,font=font,fill='black')
  for row,(label,name) in enumerate(cases):
   image=Image.open(frames/phase/(name+'-'+suffix+'.png')).convert('RGB')
   image=ImageOps.contain(image,(430,444))
   x=col*450+(450-image.width)//2;y=110+row*490+28
   sheet.paste(image,(x,y))
   draw.text((col*450+14,110+row*490+3),label,font=font,fill='black')
 sheet.save(root/(group+'.jpg'),quality=91)
 print(root/(group+'.jpg'))
