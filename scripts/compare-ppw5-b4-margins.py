#!/usr/bin/env python3
"""Compare native margin fixtures directly with the archived owner's design."""
import argparse
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
p=argparse.ArgumentParser(description=__doc__)
p.add_argument('--frames',type=Path,default=Path('docs/ppw5-batch4/final-margins/evidence'))
p.add_argument('--out',type=Path,default=Path('docs/ppw5-batch4/final-margins'))
a=p.parse_args()
font=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf',18)
title=ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial Bold.ttf',26)
for variant in ['default','combined']:
    sheet=Image.new('RGB',(1820,1710),'#e8e8e8');d=ImageDraw.Draw(sheet)
    d.text((15,12),'B4 final Margins / '+variant+' values / pending owner review',font=title,fill='black')
    d.text((15,49),'Original Side design at left; Top/Bottom adapt its graphic language. Native PNGs linked at full resolution.',font=font,fill='black')
    for row,category in enumerate(['top','bottom','side']):
        y=88+row*535;d.text((15,y),category.upper()+' selected',font=title,fill='black')
        cells=[('Original design',a.out/'owner-original-page-layout.png',300,400),
               ('Before / portrait',a.frames/'before'/f'{variant}-{category}-portrait.png',300,400),
               ('After / portrait',a.frames/'after'/f'{variant}-{category}-portrait.png',300,400),
               ('Before / landscape',a.frames/'before'/f'{variant}-{category}-landscape.png',400,300),
               ('After / landscape',a.frames/'after'/f'{variant}-{category}-landscape.png',400,300)]
        x=15
        for label,path,w,h in cells:
            d.text((x,y+35),label,font=font,fill='black')
            im=Image.open(path).convert('RGB');sheet.paste(im.resize((w,h),Image.Resampling.LANCZOS),(x,y+65));x+=w+20
    sheet.save(a.out/(variant+'-comparison.png'))
    print(a.out/(variant+'-comparison.png'))
