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

# Keep the installed parallel bootstrap as the baseline.
def installed_source(name):
    return subprocess.check_output(['git', '-C', str(ROOT), 'show', 'ba0027ad:' + name], text=True)


name = 'dist/kindle/documents/Verso.sh'
entry = (ROOT / name).read_text()
previous_entry = installed_source(name)
assert entry.splitlines()[:6] == previous_entry.splitlines()[:6]
# Home readiness, poll limits and the final settle interval stay intact.
def home_wait(src):
    return re.search(r'    waited=0.*?    if \[ "\${waited}" = 1 \]; then.*?\n    fi', src, re.S)[0]


assert re.sub(r'        if \[ "\$i" = 0 \]; then.*?        fi\n', '', home_wait(entry), flags=re.S) == home_wait(previous_entry)
assert entry.index('wait "$warm_pid"') < entry.index('exec ${VERSO_LAUNCHER_SHELL')
name = 'dist/kindle/verso/verso.sh'
device = (ROOT / name).read_text()
baseline = installed_source(name)
assert device.split('startup_mark handoff-complete')[0].replace('    finish_environment\n', '') == baseline.split('startup_mark handoff-complete')[0]
assert device.split('\nnote_last_session\n')[1].split('startup_mark environment-enter')[0] == baseline.split('\nnote_last_session\n')[1].split('startup_mark environment-enter')[0]
name = 'dist/launcher/shared.sh'
installed = installed_source(name)
current = (ROOT / name).read_text()
# Only add the compact application identity to the existing admission rules.
normalized = current.replace(' | "Kindle:$COMPACT_ARM"', '').replace('supports_live_compare "$digest"', '[ "$digest" = "$BUFFERED_ARM" ]')
normalized = normalized.replace('! [ "$digest" = "$BUFFERED_ARM" ]', '[ "$digest" != "$BUFFERED_ARM" ]').replace('    finish_environment\n', '')
for fn in ['image_hash', 'live_image_matches', 'parallel_pin', 'pin_image', 'admit_image', 'release_lock', 'prepare', 'run_verso']:
    pattern = rf'^{fn}\(\) \{{.*?^\}}'
    assert re.search(pattern, normalized, re.M | re.S)[0] == re.search(pattern, installed, re.M | re.S)[0], fn
assert '[ "$1" = "$BUFFERED_ARM" ] || [ "$1" = "$COMPACT_ARM" ]' in current
literals = re.findall(r'^\w+_ARM=.*$', current, re.M)
assert literals[:-1] == re.findall(r'^\w+_ARM=.*$', installed, re.M)
assert literals[-1].startswith('COMPACT_ARM=')
assert all(re.fullmatch(r'\w+_ARM=[0-9a-f]{64}', line) for line in literals)
assert len(set(line.split('=')[1] for line in literals)) == len(literals)
assert current.count('live_image_matches "$1" "$PRIVATE_DIR/new"') == 1
assert current.count('live_image_matches "$1" "$VERIFIED"') == 1
assert current.count('digest="$(image_hash "$PRIVATE_DIR/new")" || return 1') == 1
tool = re.findall(r'^PIN_TOOL_SHA256=([0-9a-f]{64})$', current, re.M)
assert tool == re.findall(r'^PIN_TOOL_SHA256=([0-9a-f]{64})$', installed, re.M)
assert len(tool) == 1 and tool[0] not in [line.split('=')[1] for line in literals]
assert current.index('image_hash "$PRIVATE_DIR/pin"') < current.index('./pin "$APP_IMAGE"')
assert current.index('image_hash "$PIN_TOOL"') < current.index('./pin "$APP_IMAGE"')
print('PASS: preserved Home gate, previous app identities, verified separate helper, preflight, locks and launch flow')

with tempfile.TemporaryDirectory(prefix='vrd-startup-log-', dir='/private/tmp') as work:
    result = subprocess.run(['/bin/sh', '-c', 'ROOT=$1; TMP=$1; DEVICE=Kindle; . "$2"; LOG=$1; startup_mark probe; printf ok', 'test', work, str(ROOT / 'dist/launcher/shared.sh')], capture_output=True, text=True)
    assert result.returncode == 0 and result.stdout == 'ok' and result.stderr == '', result
print('PASS: diagnostic log write failure remains non-fatal')
