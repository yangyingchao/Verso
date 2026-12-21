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

# Keep the installed buffered bootstrap as the baseline.
def installed_source(name):
    return subprocess.check_output(['git', '-C', str(ROOT), 'show', 'f0fdcc52:' + name], text=True)


name = 'dist/kindle/verso/verso.sh'
assert (ROOT / name).read_text() == installed_source(name)
name = 'dist/launcher/shared.sh'
installed = installed_source(name)
current = (ROOT / name).read_text()
# The helper has its own bootstrap identity, never an application identity.
for fn in ['image_hash', 'live_image_matches', 'admit_image', 'release_lock', 'prepare', 'run_verso']:
    pattern = rf'^{fn}\(\) \{{.*?^\}}'
    assert re.search(pattern, current, re.M | re.S)[0] == re.search(pattern, installed, re.M | re.S)[0], fn
allowlist = r'case "\$DEVICE:\$digest" in.*?esac'
assert re.findall(allowlist, current, re.S) == re.findall(allowlist, installed, re.S) != []
literals = re.findall(r'^\w+_ARM=.*$', current, re.M)
assert literals == re.findall(r'^\w+_ARM=.*$', installed, re.M)
assert all(re.fullmatch(r'\w+_ARM=[0-9a-f]{64}', line) for line in literals)
assert len(set(line.split('=')[1] for line in literals)) == len(literals)
assert current.count('live_image_matches "$1" "$PRIVATE_DIR/new"') == 1
assert current.count('live_image_matches "$1" "$VERIFIED"') == 1
assert current.count('digest="$(image_hash "$PRIVATE_DIR/new")" || return 1') == 1
tool = re.findall(r'^PIN_TOOL_SHA256=([0-9a-f]{64})$', current, re.M)
assert len(tool) == 1 and tool[0] not in [line.split('=')[1] for line in literals]
assert current.index('image_hash "$PRIVATE_DIR/pin"') < current.index('./pin "$APP_IMAGE"')
assert current.index('image_hash "$PIN_TOOL"') < current.index('./pin "$APP_IMAGE"')
print('PASS: preserved app identities, verified separate helper, preflight, locks and launch flow')

with tempfile.TemporaryDirectory(prefix='vrd-startup-log-', dir='/private/tmp') as work:
    result = subprocess.run(['/bin/sh', '-c', 'ROOT=$1; TMP=$1; DEVICE=Kindle; . "$2"; LOG=$1; startup_mark probe; printf ok', 'test', work, str(ROOT / 'dist/launcher/shared.sh')], capture_output=True, text=True)
    assert result.returncode == 0 and result.stdout == 'ok' and result.stderr == '', result
print('PASS: diagnostic log write failure remains non-fatal')
