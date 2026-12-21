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

# Keep the first optimized bootstrap as the pre-comparison baseline.
def installed_source(name):
    return subprocess.check_output(['git', '-C', str(ROOT), 'show', 'f6a2aa19:' + name], text=True)


name = 'dist/kindle/verso/verso.sh'
assert (ROOT / name).read_text() == installed_source(name)
name = 'dist/launcher/shared.sh'
installed = installed_source(name)
current = (ROOT / name).read_text()
# Apart from the single additional literal and the two live checks, preserve
# the private hash, lock handoff, positive preflight reply and recovery logic.
normalized = current.replace(' | "Kindle:$BUFFERED_ARM"', '')
for private in ['$PRIVATE_DIR/new', '$VERIFIED']:
    check = f'live_image_matches "$1" "{private}"'
    assert current.count(check) == 1
    normalized = normalized.replace(check, '[ "$(image_hash "$1")" = "$digest" ]')
for fn in ['image_hash', 'pin_image', 'admit_image', 'release_lock', 'prepare', 'run_verso']:
    pattern = rf'^{fn}\(\) \{{.*?^\}}'
    assert re.search(pattern, normalized, re.M | re.S)[0] == re.search(pattern, installed, re.M | re.S)[0], fn
literals = re.findall(r'^\w+_ARM=.*$', current, re.M)
assert literals[:-1] == re.findall(r'^\w+_ARM=.*$', installed, re.M)
assert re.fullmatch(r'BUFFERED_ARM=[0-9a-f]{64}', literals[-1])
assert len(set(line.split('=')[1] for line in literals)) == len(literals)
print('PASS: preserved legacy pins, private hash, preflight, locks and original launch flow')

with tempfile.TemporaryDirectory(prefix='vrd-startup-log-', dir='/private/tmp') as work:
    result = subprocess.run(['/bin/sh', '-c', 'ROOT=$1; TMP=$1; DEVICE=Kindle; . "$2"; LOG=$1; startup_mark probe; printf ok', 'test', work, str(ROOT / 'dist/launcher/shared.sh')], capture_output=True, text=True)
    assert result.returncode == 0 and result.stdout == 'ok' and result.stderr == '', result
print('PASS: diagnostic log write failure remains non-fatal')
