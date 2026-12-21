#!/usr/bin/env python3
"""Comparison sheets made only by arranging unchanged native B4 final frames."""
import argparse
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--frames',type=Path,default=Path('/private/tmp/ppw5-b4-final'))
p.add_argument('--out',type=Path,default=Path('docs/ppw5-batch4/final-visual'))
a=p.parse_args();a.out.mkdir(parents=True,exist_ok=True)
font=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf',19)
title=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial Bold.ttf',27)
groups={
 'chrome':[('Home / centered first-use group','home-empty'),('Library / local outlined menu trigger','library-trigger'),
           ('Transfer / measured confirmation','transfer-confirmation'),('Drawer / black clock, battery and value','drawer-status'),
           ('Drawer Orientation / landscape 3 x 1','drawer-orientation')],
 'margins':[('Default / top 2, bottom 2, sides 3 mm','margins-default'),('Top only / 12, 2, 3 mm','margins-top-only'),
            ('Bottom only / 2, 12, 3 mm','margins-bottom-only'),('Sides only / 2, 2, 15 mm','margins-side-only'),
            ('Combined / 12, 7, 15 mm','margins-combined')],
 'settings':[('Settings Orientation / four absolute illustrations and labels','settings-orientation')],
}
for group,cases in groups.items():
 sheet=Image.new('RGB',(1780,120+560*len(cases)),'#e8e8e8');d=ImageDraw.Draw(sheet)
 d.text((20,15),f'PPW5 B4 final visual correction / {group}',font=title,fill='black')
 d.text((20,55),'1236 x 1648 / 1648 x 1236 at 300 dpi. Unchanged native host PNGs; physical review remains pending.',font=font,fill='black')
 for row,(label,stem)in enumerate(cases):
  y=105+560*row;x=20;d.text((20,y),label,font=font,fill='black')
  for phase,orient,width in [('before','portrait',360),('after','portrait',360),('before','landscape',480),('after','landscape',480)]:
   d.text((x,y+26),f'{phase.title()} / {orient}',font=font,fill='black')
   im=Image.open(a.frames/phase/f'{stem}-{orient}.png').convert('RGB')
   sheet.paste(im.resize((width,480 if orient=='portrait'else 360),Image.Resampling.LANCZOS),(x,y+52));x+=width+20
 path=a.out/f'{group}-comparison.png';sheet.save(path);print(path)
