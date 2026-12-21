#!/usr/bin/env python3
"""Summarize B1.1 monotonic launcher boundaries; never infer unknown timings."""
import argparse
import json
import re
from pathlib import Path

MARK = re.compile(r'^launcher-startup: pid=(\d+) stage=([a-z-]+) uptime_s=([0-9.]+|unavailable)$')


def summarize(text):
    runs, current = [], {}
    for line in text.splitlines():
        match = MARK.fullmatch(line)
        if not match:
            continue
        pid, stage, raw = match.groups()
        time = None if raw == 'unavailable' else float(raw)
        if stage == 'launcher-storage-entry' or pid not in current:
            run = {'pid': int(pid), 'events': [], 'post_handoff_s': None}
            runs.append(run)
            current[pid] = run
        run = current[pid]
        if run.get('completed'):
            # Ignore exit/restoration helper probes; a restart is a new app attempt.
            if stage != 'run-admission-enter':
                continue
            run = {'pid': int(pid), 'events': [], 'post_handoff_s': None, 'restart_attempt': True}
            runs.append(run)
            current[pid] = run
        prior = run['events'][-1] if run['events'] else None
        elapsed = None
        if prior and time is not None and prior['uptime_s'] is not None:
            elapsed = round(time - prior['uptime_s'], 3)
            if elapsed < 0:
                raise ValueError('Clock moved backwards; refuse elapsed-time attribution')
        run['events'].append({'stage': stage, 'uptime_s': time, 'since_previous_s': elapsed})
        if stage == 'app-spawn':
            run['completed'] = True
            handoff = next((e['uptime_s'] for e in run['events'] if e['stage'] == 'handoff-complete'), None)
            if handoff is not None and time is not None:
                run['post_handoff_s'] = round(time - handoff, 3)
    return {'clock': '/proc/uptime seconds; centisecond device resolution',
            'scope': 'Host fixtures are not PPW5 timings. app-spawn precedes executable initialization and display requests. Home polling precedes handoff-complete.',
            'runs': runs}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('log', type=Path)
    args = parser.parse_args()
    print(json.dumps(summarize(args.log.read_text()), indent=2))
