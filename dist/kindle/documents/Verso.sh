#!/bin/sh
# Name: Verso Redesign
# Author: Verso
# DontUseFBInk
# Icon: data:image/png;base64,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

# Direct Kindle library launcher for SH_Integration (Universal Hotfix).
# Installed at /mnt/us/documents/Verso Redesign.sh. The four headers above must stay
# within the first 6 lines (readScriptHeader stops after 6 lines).
#
# SH_Integration keeps itself as appmgrd's active app while this script runs,
# then pops back to Home after we exit (and kill -9's our PID if unloaded
# while still running). Detach and exit immediately, then wait for
# sh_integration_launcher to finish returning to Home before starting verso-redesign.sh
# so verso-redesign.sh never races popAppHistory or pauses awesome mid-transition.
#
# For scripts/test-launcher.sh only: VERSO_STORAGE_ROOT replaces /mnt/us,
# VERSO_LAUNCHER_BIN adds fake Kindle commands to PATH and
# VERSO_LAUNCHER_SHELL replaces /bin/sh.

export PATH="/usr/sbin:/usr/bin:/sbin:/bin:${PATH}"
if [ -n "${VERSO_LAUNCHER_BIN:-}" ]; then
    PATH="${VERSO_LAUNCHER_BIN}:${PATH}"
fi

ROOT="${VERSO_STORAGE_ROOT:-/mnt/us}"
LAUNCHER="${ROOT}/verso-redesign/verso-redesign.sh"
[ -f "${LAUNCHER}" ] || exit 1

SH="${VERSO_LAUNCHER_SHELL:-/bin/sh}"

# Wait in a detached session so SH_Integration reaps us cleanly, pops back to
# Home and unloads while awesome and pillow are still running.
# shellcheck disable=SC2086 # SH may be "busybox sh" in tests
setsid ${SH} -c '
    if [ -n "${VERSO_LAUNCHER_BIN:-}" ] && [ -x "${VERSO_LAUNCHER_BIN}/pidof" ]; then
        pidof() { "${VERSO_LAUNCHER_BIN}/pidof" "$@"; }
    fi
    # Warm only the page cache. Do not run a slot, create a launch image,
    # write a marker or claim any lock while Home is returning. All bytes
    # are discarded. The launcher still reads and authenticates both files.
    warm_prefix() {
        app=${1%/*}
        image=$app/verso-redesign
        update=$app/update
        tmp=${VERSO_TMP:-/tmp/verso-redesign}
        case "$image" in /*) ;; *) return 1 ;; esac
        case "$image" in *"/../"*|*"/./"*|*"//"*) return 1 ;; esac
        path=$image
        while [ -n "$path" ]; do
            [ ! -L "$path" ] || return 1
            path=${path%/*}
        done
        [ -f "$image" ] && [ -x "$image" ] && [ -r "$image" ] || return 1
        [ ! -L "$update" ] && [ -d "$update" ] && [ -r "$update" ] && [ -x "$update" ] || return 1
        for marker in "$tmp/verso-launcher.lock" "$tmp/verso-launcher.pid" "$app/running" \
            "$update/hand-install" "$update/trial" "$update/trial.tmp" "$update/staged" \
            "$update/previous" "$update/rollback.json" "$update/rollback.json.new" "$update"/journal-*; do
            [ ! -e "$marker" ] && [ ! -L "$marker" ] || return 1
        done
        # Check the opened descriptor too. Only an 8 MiB prefix, once per
        # real wait. Missing head -c or descriptor support simply skips it.
        exec 8<"$image"
        [ -f /dev/fd/8 ] && [ /dev/fd/8 -ef "$image" ] ||
            { [ -f /proc/self/fd/8 ] && [ /proc/self/fd/8 -ef "$image" ]; } || return 1
        [ ! -L "$image" ] || return 1
        if command -v timeout >/dev/null 2>&1; then
            timeout 1 head -c 8388608 <&8 >/dev/null
        else
            head -c 8388608 <&8 >/dev/null
        fi
    }
    warm_pid=
    warm=skip
    begin=na
    ready=na
    joined=na
    if [ -r /proc/uptime ]; then read -r begin unused </proc/uptime || begin=na; fi
    waited=0
    i=0
    while [ "${i}" -lt 50 ]; do
        active="$(lipc-get-prop com.lab126.appmgrd activeApp 2>/dev/null || true)"
        if ! pidof sh_integration_launcher >/dev/null 2>&1 &&
            [ "${active}" != "com.notmarek.shell_integration.launcher" ]; then
            break
        fi
        if [ "$i" = 0 ]; then
            warm_prefix "$1" &
            warm_pid=$!
        fi
        waited=1
        usleep 100000 2>/dev/null || sleep 0.1 2>/dev/null || sleep 1
        i=$((i + 1))
    done
    if [ "${waited}" = 1 ]; then
        usleep 200000 2>/dev/null || sleep 0.2 2>/dev/null || sleep 1
    fi
    # Reap the reader before handing storage to the launcher. A miss or
    # unsupported hint has no authority over the normal launch path.
    if [ -r /proc/uptime ]; then read -r ready unused </proc/uptime || ready=na; fi
    if [ -n "$warm_pid" ] && wait "$warm_pid"; then warm=read; fi
    if [ -r /proc/uptime ]; then read -r joined unused </proc/uptime || joined=na; fi
    exec ${VERSO_LAUNCHER_SHELL:-/bin/sh} "$1" library "${i}" "$warm" "$begin" "$ready" "$joined"
' verso-launch "${LAUNCHER}" </dev/null >/dev/null 2>&1 &
exit 0
