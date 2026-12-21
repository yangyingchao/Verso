#!/usr/bin/env python3
"""Assemble the unchanged native frames into two Batch 3 review sheets (Pillow)."""
import argparse
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--frames', type=Path, default=Path('/private/tmp/ppw5-b3-review'))
p.add_argument('--out', type=Path, default=Path('docs/ppw5-batch3'))
p.add_argument('--correction', action='store_true')
a = p.parse_args()
a.out.mkdir(parents=True, exist_ok=True)
font = ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial.ttf', 19)
title_font = ImageFont.truetype('/System/Library/Fonts/Supplemental/Arial Bold.ttf', 27)
groups = {
    'settings': [
        ('Library & Home / first page', 'settings-library'),
        ('Library & Home / last page', 'settings-library-last'),
        ('Reading / first page', 'settings-reading'),
        ('Display & interface / first page', 'settings-display'),
        ('Display & interface / last page', 'settings-display-last'),
    ],
    'onboarding': [
        ('Turning pages', 'setup-turning'),
        ('Your page', 'setup-your-page'),
        ('From KOReader / no data', 'setup-koreader'),
        ('A page awaits', 'setup-ready'),
        ('From KOReader / import preview', 'setup-koreader-preview'),
    ],
}
if a.correction:
    groups['settings'] = [
        ('Library & Home / first page', 'settings-library'),
        ('Library & Home / second page', 'settings-library-middle'),
        ('Library & Home / last page', 'settings-library-last'),
        ('Reading / first page', 'settings-reading'),
        ('Display & interface / last page', 'settings-display-last'),
    ]
    groups['structure'] = [
        ('Orientation / 2 x 2 selection', 'settings-orientation'),
        ('Reading controls / diagram, choices, animation', 'settings-reading-controls'),
        ('Dark mode / existing details', 'settings-dark-mode'),
        ('Screen refresh / e-ink refresh only', 'settings-screen-refresh'),
        ('Connections / existing services, including Progress Sync', 'settings-connections'),
    ]
columns = [('before', 'portrait', 360), ('after', 'portrait', 360),
           ('before', 'landscape', 480), ('after', 'landscape', 480)]
for group, cases in groups.items():
    sheet = Image.new('RGB', (1780, 120 + len(cases) * 560), '#e8e8e8')
    d = ImageDraw.Draw(sheet)
    batch = 'B3 correction' if a.correction else 'Batch 3'
    d.text((20, 15), f'PPW5 {batch} / {group.title()} / native host comparison', font=title_font, fill='black')
    d.text((20, 55), '1236 x 1648 / 1648 x 1236 at 300 dpi. Host evidence only; physical PPW5 review remains pending.',
           font=font, fill='black')
    for row, (label, stem) in enumerate(cases):
        y = 105 + row * 560
        d.text((20, y), label, font=font, fill='black')
        x = 20
        for phase, orientation, width in columns:
            d.text((x, y + 26), f'{phase.title()} / {orientation}', font=font, fill='black')
            im = Image.open(a.frames / phase / f'{stem}-{orientation}.png').convert('RGB')
            im = im.resize((width, 480 if orientation == 'portrait' else 360), Image.Resampling.LANCZOS)
            sheet.paste(im, (x, y + 52))
            x += width + 20
    sheet.save(a.out / f'{group}-comparison.png')
    print(a.out / f'{group}-comparison.png')
