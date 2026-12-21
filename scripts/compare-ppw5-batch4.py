#!/usr/bin/env python3
"""Lay out unchanged native B4 frames for review; original PNGs remain alongside."""
import argparse
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--frames', type=Path, default=Path('/private/tmp/ppw5-b4-review'))
p.add_argument('--loading', type=Path, default=Path('/private/tmp/ppw5-b4-unit'))
p.add_argument('--out', type=Path, default=Path('docs/ppw5-batch4'))
a = p.parse_args()
a.out.mkdir(parents=True, exist_ok=True)
font = ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf', 19)
title = ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial Bold.ttf', 27)
columns = [('before', 'portrait', 360), ('after', 'portrait', 360),
           ('before', 'landscape', 480), ('after', 'landscape', 480)]
groups = {
    'home-library': [('First use / real Open Library action', 'home-first-use'),
                     ('Enough eligible books / two carousel swipes', 'home-sufficient-page3'),
                     ('Library quick menu / icons and existing setting', 'library-options'),
                     ('Adjacent toolbar target / rescan becomes Transfer confirmation', 'library-transfer')],
    'reader-drawer': [('Page layout / default margins', 'margins-default'),
                      ('Page layout / top 12, bottom 7, sides 15 mm', 'margins-custom'),
                      ('Top Drawer / clock emphasis', 'drawer'),
                      ('Orientation / same native choices, compact grouping', 'drawer-orientation')],
}
for group, cases in groups.items():
    sheet = Image.new('RGB', (1780, 120 + len(cases) * 560), '#e8e8e8')
    d = ImageDraw.Draw(sheet)
    d.text((20, 15), f'PPW5 B4 / {group} / native host comparison', font=title, fill='black')
    d.text((20, 55), '1236 x 1648 / 1648 x 1236 at 300 dpi. Host evidence; physical PPW5 review pending.', font=font, fill='black')
    for row, (label, stem) in enumerate(cases):
        y, x = 105 + row * 560, 20
        d.text((20, y), label, font=font, fill='black')
        for phase, orientation, width in columns:
            d.text((x, y + 26), f'{phase.title()} / {orientation}', font=font, fill='black')
            im = Image.open(a.frames / phase / f'{stem}-{orientation}.png').convert('RGB')
            sheet.paste(im.resize((width, 480 if orientation == 'portrait' else 360), Image.Resampling.LANCZOS), (x, y + 52))
            x += width + 20
    sheet.save(a.out / f'{group}-comparison.png')

sheet = Image.new('RGB', (1780, 670), '#e8e8e8')
d = ImageDraw.Draw(sheet)
d.text((20, 15), 'Rotation loading / controlled native component evidence', font=title, fill='black')
d.text((20, 55), 'Synthetic decoded cover already owned by Reader; absent cover is a negative control, not a baseline binary.', font=font, fill='black')
x = 20
for variant, orientation, width in [('absent', 'portrait', 360), ('matching', 'portrait', 360),
                                     ('absent', 'landscape', 480), ('matching', 'landscape', 480)]:
    d.text((x, 105), f'{variant.title()} cover / {orientation}', font=font, fill='black')
    im = Image.open(a.loading / f'loading-{variant}-{orientation}.png').convert('RGB')
    sheet.paste(im.resize((width, 480 if orientation == 'portrait' else 360), Image.Resampling.LANCZOS), (x, 145))
    x += width + 20
sheet.save(a.out / 'loading-controls.png')

sheet = Image.new('RGB', (1780, 670), '#e8e8e8')
d = ImageDraw.Draw(sheet)
d.text((20, 15), 'Orientation language / accepted Settings and B4 contextual Drawer', font=title, fill='black')
d.text((20, 55), 'Settings: four absolute targets, including current lock. Drawer: three alternative reading directions. Policy unchanged.', font=font, fill='black')
x = 20
for host, orientation, width in [('settings', 'portrait', 360), ('drawer', 'portrait', 360),
                                 ('settings', 'landscape', 480), ('drawer', 'landscape', 480)]:
    d.text((x, 105), f'{host.title()} / {orientation}', font=font, fill='black')
    path = (Path('docs/ppw5-batch3/correction/evidence/after') / f'settings-orientation-{orientation}.png'
            if host == 'settings' else a.frames / 'after' / f'drawer-orientation-{orientation}.png')
    im = Image.open(path).convert('RGB')
    sheet.paste(im.resize((width, 480 if orientation == 'portrait' else 360), Image.Resampling.LANCZOS), (x, 145))
    x += width + 20
sheet.save(a.out / 'orientation-language.png')
for name in [*groups, 'loading-controls', 'orientation-language']:
    print(a.out / (f'{name}-comparison.png' if name in groups else f'{name}.png'))
