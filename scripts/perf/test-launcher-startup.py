#!/usr/bin/env python3
"""Focused B1.1 telemetry tests; no Kindle connection or executable admission override."""
import importlib.util
from pathlib import Path
import re
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location('timing', ROOT / 'scripts/perf/analyze-launcher-startup.py')
timing = importlib.util.module_from_spec(spec)
spec.loader.exec_module(timing)

sample = '\n'.join([
    'launcher-startup: pid=7 stage=handoff-complete uptime_s=10.00',
    'launcher-startup: pid=7 stage=prepare-enter uptime_s=10.20',
    'launcher-startup: pid=7 stage=app-spawn uptime_s=20.00',
])
r = timing.summarize(sample)['runs'][0]
assert r['post_handoff_s'] == 10
assert r['events'][1]['since_previous_s'] == .2
assert timing.summarize(sample.replace('10.00', 'unavailable'))['runs'][0]['post_handoff_s'] is None
try:
    timing.summarize(sample.replace('20.00', '9.00'))
    raise AssertionError('reversed clock accepted')
except ValueError:
    pass
assert not timing.summarize('historical uninstrumented log')['runs']
restart = timing.summarize(sample + '\nlauncher-startup: pid=7 stage=pin-enter uptime_s=99.00\nlauncher-startup: pid=7 stage=run-admission-enter uptime_s=100.00\nlauncher-startup: pid=7 stage=app-spawn uptime_s=104.00')['runs']
assert len(restart) == 2 and len(restart[0]['events']) == 3
assert restart[1]['post_handoff_s'] is None
print('PASS: measured/missing/reversed clock, historical input, exit probe and restart parsing')

for name in ['dist/launcher/shared.sh', 'dist/kindle/verso/verso.sh']:
    original = subprocess.check_output(['git', '-C', str(ROOT), 'show', '4d1eb352:' + name], text=True)
    current = (ROOT / name).read_text()
    if name.endswith('shared.sh'):
        current = re.sub(r'# Diagnostic boundaries only\..*?(?=# Installed version string)', '', current, flags=re.S)
    current = ''.join(line for line in current.splitlines(keepends=True) if 'startup_mark' not in line)
    assert current == original, name
print('PASS: original launcher statements byte-identical after removing telemetry only')

with tempfile.TemporaryDirectory(prefix='vrd-startup-log-', dir='/private/tmp') as work:
    result = subprocess.run(['/bin/sh', '-c', 'ROOT=$1; TMP=$1; DEVICE=Kindle; . "$2"; LOG=$1; startup_mark probe; printf ok', 'test', work, str(ROOT / 'dist/launcher/shared.sh')], capture_output=True, text=True)
    assert result.returncode == 0 and result.stdout == 'ok' and result.stderr == '', result
print('PASS: diagnostic log write failure remains non-fatal')
