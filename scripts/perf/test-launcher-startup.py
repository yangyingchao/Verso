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

# Keep the installed compact bootstrap as the baseline.
def installed_source(name):
    return subprocess.check_output(['git', '-C', str(ROOT), 'show', 'f7828f6a:' + name], text=True)


name = 'dist/kindle/documents/Verso.sh'
entry = (ROOT / name).read_text()
previous_entry = installed_source(name)
assert entry.splitlines()[:6] == previous_entry.splitlines()[:6]

device = (ROOT / 'dist/kindle/verso/verso.sh').read_text()
baseline = installed_source('dist/kindle/verso/verso.sh')
marker = '# verso-library-home-gate-v1'
assert marker in entry and marker in device.splitlines()
assert 'warm_prefix' not in entry
# The original probe identities, polling limit, intervals and settle time
# remain on the current gate and the older-launcher fallback.
for fragment in ['pidof sh_integration_launcher', 'lipc-get-prop com.lab126.appmgrd activeApp',
                 'com.notmarek.shell_integration.launcher', 'usleep 100000', 'usleep 200000', '-lt 50']:
    assert all(fragment in src for src in (previous_entry, entry, device)), fragment
assert device.index('take_lock ||') < device.index('wait_for_home) >') < device.index('--prepare 9>&-')
assert device.index('wait "$home_worker"') < device.index('if ! home_returned') < device.index('trap restore EXIT')
assert device.split('startup_mark handoff-complete')[1].replace('read|skip|prepared)', 'read|skip)') == baseline.split('startup_mark handoff-complete')[1]
name = 'dist/launcher/shared.sh'
installed = installed_source(name)
current = (ROOT / name).read_text()
# Only the reviewed PPW5 UI, save-recovery, interaction and Library images join the existing Kindle identities.
# Keep the same admission authority and full private verification.
for fn in ['image_hash', 'live_image_matches', 'admit_image', 'release_lock', 'idle_installation', 'run_verso']:
    pattern = rf'^{fn}\(\) \{{.*?^\}}'
    assert re.search(pattern, current, re.M | re.S)[0] == re.search(pattern, installed, re.M | re.S)[0], fn
old_gate = installed.split('case "$DEVICE:$digest" in')[1].split('esac')[0]
assert current.split('case "$DEVICE:$digest" in')[1].split('esac')[0] == old_gate.replace(
    '"Kindle:$COMPACT_ARM")', '"Kindle:$COMPACT_ARM" | "Kindle:$PPW5_UI_ARM" | "Kindle:$PPW5_SAVE_ARM" | "Kindle:$PPW5_INAPP_ARM" | "Kindle:$PPW5_FOLDER_ARM" | "Kindle:$PPW5_PERMISSIONS_ARM" | "Kindle:$PPW5_PHASE8_ARM")')
assert current.index('authenticate_pin_tool || return 1') < current.index('--finish "$PREPARED_STAMP"') < current.index('case "$DEVICE:$digest"')
assert current.index('refuse_writer "update state changed during Home handoff"') < current.index('    # An explicit recovery decision')
assert '[ "$1" = "$BUFFERED_ARM" ] || [ "$1" = "$COMPACT_ARM" ] || [ "$1" = "$PPW5_UI_ARM" ] || [ "$1" = "$PPW5_SAVE_ARM" ] || [ "$1" = "$PPW5_INAPP_ARM" ] || [ "$1" = "$PPW5_FOLDER_ARM" ] || [ "$1" = "$PPW5_PERMISSIONS_ARM" ] || [ "$1" = "$PPW5_PHASE8_ARM" ]' in current
literals = re.findall(r'^\w+_ARM=.*$', current, re.M)
assert literals == re.findall(r'^\w+_ARM=.*$', installed, re.M) + [
    'PPW5_UI_ARM=28efe7988ca7dd87fc56ba1954ed81ee93b46cec1d24f8ae68f88506693273db',
    'PPW5_SAVE_ARM=24f45e4f321e6320c609d4c13c1d6af4fa82bd410a9f4365e8339b2468442725',
    'PPW5_INAPP_ARM=e023e73e144a339591634fef74d83e056fc48145fe72984cc917b4aea5f61857',
    'PPW5_FOLDER_ARM=665bf3d82efadeb231aef429fda18128d3ab528e13ec9e1e4786d01f566dc6e9',
    'PPW5_PERMISSIONS_ARM=0e83d7e4e9be4bb2bc3f81403f184d452e77462358d78080626f9c9579f26ec5',
    'PPW5_PHASE8_ARM=e6c5c9ea277714f5b151fd929e21b23306a8566644d2db3aea671a8d0cf0e082']
assert all(re.fullmatch(r'\w+_ARM=[0-9a-f]{64}', line) for line in literals)
assert len(set(line.split('=')[1] for line in literals)) == len(literals)
assert current.count('live_image_matches "$1" "$PRIVATE_DIR/new"') == 1
assert current.count('live_image_matches "$1" "$VERIFIED"') == 1
assert current.count('digest="$(image_hash "$PRIVATE_DIR/new")" || return 1') == 1
tool = re.findall(r'^PIN_TOOL_SHA256=([0-9a-f]{64})$', current, re.M)
assert tool == ['9e0b96caaa95c0490d3b4cba4fb64742ae15a4b9cd6e613918abba12b3d29a81']
assert len(tool) == 1 and tool[0] not in [line.split('=')[1] for line in literals]
assert current.index('image_hash "$PRIVATE_DIR/pin"') < current.index('./pin "$APP_IMAGE"')
assert current.index('image_hash "$PIN_TOOL"') < current.index('./pin "$APP_IMAGE"')
print('PASS: preserved Home gate, previous app identities, verified separate helper, preflight, locks and launch flow')

with tempfile.TemporaryDirectory(prefix='vrd-startup-log-', dir='/private/tmp') as work:
    result = subprocess.run(['/bin/sh', '-c', 'ROOT=$1; TMP=$1; DEVICE=Kindle; . "$2"; LOG=$1; startup_mark probe; printf ok', 'test', work, str(ROOT / 'dist/launcher/shared.sh')], capture_output=True, text=True)
    assert result.returncode == 0 and result.stdout == 'ok' and result.stderr == '', result
print('PASS: diagnostic log write failure remains non-fatal')
