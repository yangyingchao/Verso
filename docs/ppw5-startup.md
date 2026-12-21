# PPW5 startup after the B1–B4 installation

The [USB installation](ppw5-fresh-install/README.md) at native `c9dc0ef7`
includes phase timing. The owner still observed over ten seconds. No new PPW5
trace was available for this change. The historical 4–5 seconds between the
environment stamp and spawn include the final admission, which is retained.
That observation does not measure the time saved.

## Change on ordinary Library launches

The Kindle entry requests `prepare for-launch`. After validating paths and plans,
a launch with no hand install, staging, previous slot, trial, rollback receipt or
journal has no update work to perform. It can collect the read-only environment
stamp before taking the writer lock. The first full admission now takes place
at execution. A normal launch of the 26,114,484-byte application goes from two
copies, six full SHA-256 passes and two native preflights to one copy, three
passes and one preflight. This also avoids keeping two application copies
in the private filesystem during replacement.

Every run still pins a fresh private copy, matches a literal digest and the live
image, performs the native fd 9 preflight, and checks the live image again.
The launcher rechecks the idle condition under the lock before spawning.
If activation work appeared, it refuses and retains that work for recovery.
The native process still checks the effective namespace on entry. There is no
cross-run cache. Standalone preparation, pending updates, recovery, restart
admission, Amazon UI handoff and restoration retain their original checks.

## Focused host evidence

- Nine startup cases passed under both /bin/sh and dash. These include delayed
  SH Integration, restart, changed executable, late journal, hand install,
  staged trial, refusal, failed launch and restoration.
- 43 admission and 22 fork-path cases passed with overlapping setup.
  Six pin cases passed against the installed ARM bytes without executing them.
  Phase parsing, installed trust checks and shell syntax passed.
- A disposable desktop run verified refusal with a competing lock and a v1
  BookState, retained ownership after child exit and restart, lock release and
  standalone preparation. The test shell bound only the local fixture identity.
- Median wall time on macOS for preparation, environment logging, app execution
  and return, over eight alternating pairs after one warm-up pair per fixture
  (milliseconds, rounded). Both runs used a disposable data root and only
  seen-version under update. The shell fixture matched the ARM file length.
  The desktop app used an empty shelf and VERSO_LANGUAGE_BENCH=1.

| Fixture | Installed launcher logic | Candidate logic |
| --- | ---: | ---: |
| 26,114,484-byte shell fixture | 178 | 108 |
| 87,707,032-byte desktop app | 342 | 194 |

These timings exclude Home polling, Kindle UI pause and e-ink rendering.
For the PPW5 measurement compare ordinary launches with identical app and data
using `python3 scripts/perf/analyze-launcher-startup.py LOG`. Check the
`admission-deferred` marker and one completed admission before spawn. Measure
tap to first usable frame separately.

## Local identities

| Item | SHA-256 |
| --- | --- |
| Unchanged ARM app | `b7ebc214d936de8f3092bb82bf681bad302435ca749ee9dc263810b5ef13b48f` |
| Installed launcher | `dda9175e69e27043f4cfb357442b5e73a4ef559d08f3463ec9301fdaee10f8ae` |
| Candidate launcher, 65,746 bytes | `e8a7ddf03300ae5f4505ff708ddb35641d1b54332cfb451e1960db3ec373f02f` |
| Candidate launcher component | `67821097d15b3d968f8bc0ffce695bb8b7717040bd07770fdfbddfce31678def` |
| Candidate installed.json | `b577754443ddac00f77632897919d401b423f919d78539a9237b81d29b1be37e` |

The old ZIP and its 99 entries were verified and left intact. Reassembling
the launcher and regenerating the local dev manifest changed only one of
98 owned files plus the manifest. The old ZIP still installs the old launcher.
The local candidate targets this exact installation. Check the stopped
device's identities and preserve its data before applying it. No device
write or new physical timing measurement was made in this checkpoint.
