#!/bin/sh
# Tests the launcher's update switch-over, journal and rollback
# (dist/kindle/verso/verso-redesign.sh with dist/launcher/shared.sh) on a pretend Kindle: a
# storage root in a work folder, fake Kindle commands (nothing on this
# machine is paused or restarted) and fake Verso versions that do what each
# case needs: start, ask for the update, crash, panic, hang, lose power.
#
#   scripts/test-launcher.sh                 all cases, with /bin/sh
#   VERSO_TEST_FORK_PATHS=1 scripts/test-launcher.sh  fork destination/runtime guards only
#   VERSO_TEST_SHELL="busybox sh" scripts/test-launcher.sh
#   STEP_EVERY=3 scripts/test-launcher.sh    every third power-loss point only
#   SWEEP=install STEP_FROM=17 STEP_EVERY=1000 KEEP=1 scripts/test-launcher.sh
#                                            one point of one sweep, files kept
#   scripts/test-launcher.sh LAUNCHER WORKDIR  (the Kindle run; no Kobo cases)
#
# The Kobo cases at the end run dist/kobo/verso/verso-redesign.sh the same way, with
# a pretend firmware under a sysroot (VERSO_SYSROOT) for each firmware line.
#
# Power loss: the launcher's mv, rm, cp, mkdir and sync go through counting
# wrappers; with CRASH_AT=N the Nth one kills the launcher's whole process
# group instead, the pretend /tmp is wiped, and the launcher runs again.
# Plain POSIX sh, so it also runs under the Kindle's busybox.
set -u

HERE="$(cd "$(dirname "$0")" && pwd)"
SELF="${HERE}/$(basename "$0")"
SH="${VERSO_TEST_SHELL:-/bin/sh}"
if [ -n "${VERSO_TEST_STAGE:-}" ]; then
    # Called by a fake Verso to stage version 2 (see stage_v2).
    W="${VERSO_TEST_DIR}"
else
    LAUNCHER="${1:-}"
    W="${2:-$(mktemp -d "${TMPDIR:-/tmp}/verso-launcher-test.XXXXXX")}"
    SCRIPTLET="${VERSO_TEST_SCRIPTLET:-${HERE}/../dist/kindle/documents/Verso.sh}"
    KPM_DIR="${VERSO_TEST_KPM_DIR:-${HERE}/../dist/kindle/kpm}"
fi
STEP_EVERY="${STEP_EVERY:-1}"
if [ -n "${KEEP:-}" ] || [ -n "${STEP_FROM:-}" ]; then
    JOBS=1
elif [ -z "${JOBS:-}" ]; then
    JOBS="$(nproc 2>/dev/null || echo 1)"
    case "${JOBS}" in '' | *[!0-9]*) JOBS=1 ;; esac
    [ "${JOBS}" -gt 8 ] && JOBS=8
fi
FAILED=0
CASES=0

mkdir -p "${W}"
W="$(cd "${W}" && pwd)"
if [ -z "${VERSO_TEST_STAGE:-}" ] && [ -z "${LAUNCHER}" ]; then
    # The launcher as installed: its device part with the shared part in.
    LAUNCHER="${W}/launcher.sh"
    bash "${HERE}/stage.sh" --launcher kindle >"${LAUNCHER}" || exit 1
    KOBO_LAUNCHER="${W}/launcher-kobo.sh"
    bash "${HERE}/stage.sh" --launcher kobo >"${KOBO_LAUNCHER}" || exit 1
fi
R="${W}/root"
# Kobo cases (and the fake Verso staging an update in one): components
# install under .adds on the pretend Kobo's storage.
[ -n "${VERSO_TEST_KOBO:-}" ] && R="${W}/onboard/.adds"
U="${R}/verso-redesign/update"
TAB="$(printf '\t')"

# --- Fixtures ------------------------------------------------------------------

# A fake Verso: records the run, prints a line to the log, then does the next
# thing queued for its version (queue-<v>), else its default (default-<v>):
# stage (stage version 2 and ask for the update, as Verso does), stage-module
# and stage-removal (stage a module install or removal that keeps the
# version), update (ask without staging), ok, goback, restart (Restart to apply, noting the
# protocol the launcher told it), passcode (the Kindle asks for its PIN), fail,
# unsupported, crash, panic, hang, powerloss or fbswitch (Kobo).
make_app() {
    printf '#!/bin/sh\n# Fake Verso %s (scripts/test-launcher.sh)\nV=%s\n' "$1" "$1"
    cat <<'EOF'
T="${VERSO_TEST_DIR}"
if [ "${1:-}" = "--check-launch-image" ]; then
    # Only the private, authenticated test copy can perform the comparison.
    case "$0" in "$VERSO_TMP"/writer.*/*) ;; *) exit 1 ;; esac
    if ( : >&9 ) 2>/dev/null; then exit 1; fi
    case "${VERSO_TEST_RACE:-}" in
        early) printf 'changed' >>verso-redesign ;;
        silent) exit 0 ;;
        failed) echo image-matches; exit 1 ;;
    esac
    cmp -s "$0" ./verso-redesign || exit 1
    echo image-matches
    exit 0
fi
if [ "${1:-}" = "--check-writer" ]; then
    : >&9 || exit 1
    # Mutate disposable slots only during the simulated native preflight.
    case "${VERSO_TEST_RACE:-}" in
        replace) printf '\n# changed\n' >>"$VERSO_STORAGE_ROOT/verso-redesign/verso-redesign" ;;
        journal) mkdir -p "$VERSO_STORAGE_ROOT/verso-redesign/update"
                 : >"$VERSO_STORAGE_ROOT/verso-redesign/update/journal-install" ;;
    esac
    echo writer-locked
    exit 0
fi
if [ "${1:-}" = "--version" ]; then
    echo "version-probe" >>"${T}/calls"
    echo "Verso ${V} (fake)"
    exit 0
fi
if [ "${1:-}" = "--restore-fb-grayscale" ]; then
    echo "restore-fb-grayscale ${2:-}" >>"${T}/calls"
    exit 0
fi
if [ "${1:-}" = "--restore-fb-rotate" ]; then
    echo "restore-fb-rotate ${2:-}" >>"${T}/calls"
    [ -n "${VERSO_TEST_KOBO:-}" ] && echo "${2:-}" >"${VERSO_FB_SYSFS}/rotate"
    exit 0
fi
if [ "${1:-}" = "--restore-fb-bpp" ]; then
    echo "restore-fb-bpp ${2:-}" >>"${T}/calls"
    [ -n "${VERSO_TEST_KOBO:-}" ] && echo "${2:-}" >"${VERSO_FB_SYSFS}/bits_per_pixel"
    exit 0
fi
# On Kobo, what the launcher passed on from Nickel and the firmware.
[ -n "${VERSO_TEST_KOBO:-}" ] &&
    env | grep -E '^(PRODUCT|PLATFORM|WIFI_MODULE|INTERFACE|LANG|DBUS_SESSION_BUS_ADDRESS|NICKEL_HOME)=' | sort >"${T}/env"
echo "${V}" >>"${T}/runs"
# Automatic Wi-Fi's launch state, as Verso notes it before its first switch.
[ -f "${T}/wifi-launch-state" ] && cp "${T}/wifi-launch-state" "${VERSO_TMP}/verso-wifi-restore"
b=""
if [ -s "${T}/queue-${V}" ]; then
    b="$(head -n 1 "${T}/queue-${V}")"
    sed -i 1d "${T}/queue-${V}"
fi
[ -n "${b}" ] || b="$(cat "${T}/default-${V}" 2>/dev/null)"
[ "${b}" = "silent_crash" ] || echo "fake Verso ${V} running"
case "${b:-ok}" in
    ok) : >"${VERSO_STARTED_MARKER}"; exit 0 ;;
    stage) VERSO_TEST_STAGE=1 ${VERSO_TEST_SHELL} "${VERSO_TEST_SCRIPT}"; : >"${VERSO_STARTED_MARKER}"; exit 85 ;;
    stage-module | stage-removal)
        VERSO_TEST_STAGE="${b#stage-}" ${VERSO_TEST_SHELL} "${VERSO_TEST_SCRIPT}"; : >"${VERSO_STARTED_MARKER}"; exit 85 ;;
    update) : >"${VERSO_STARTED_MARKER}"; exit 85 ;;
    goback) : >"${VERSO_STARTED_MARKER}"; exit 86 ;;
    restart) echo "${VERSO_LAUNCHER_PROTOCOL:-}" >>"${T}/protocol"; : >"${VERSO_STARTED_MARKER}"; exit 87 ;;
    passcode) : >"${VERSO_TMP}/verso-reopen"; : >"${VERSO_STARTED_MARKER}"; exit 89 ;;
    fail) echo "Error: opening the framebuffer" >&2; exit 3 ;;
    unsupported) echo "this Kindle isn't supported yet: 32 bpp" >&2; exit 88 ;;
    crash | silent_crash) kill -SEGV $$ ;;
    fbswitch)
        # Switches the Kobo framebuffer's depth and rotation, then crashes
        # before writing its markers.
        echo 8 >"${VERSO_FB_SYSFS}/bits_per_pixel"
        echo 0 >"${VERSO_FB_SYSFS}/rotate"
        kill -SEGV $$ ;;
    panic)
        echo "thread 'main' panicked at crates/verso/src/main.rs:12:5:" >&2
        echo 'called `Option::unwrap()` on a "None" value \ here' >&2
        kill -ABRT $$ ;;
    hang) exec sleep 600 ;;
    powerloss) kill -KILL 0 ;;
esac
EOF
}

# The fake Kindle commands, and the counting wrappers.
make_bin() {
    B="${W}/bin"
    rm -rf "${B}"
    mkdir -p "${B}"
    # The launcher puts system tools first, then this fake-command folder.
    # Supply GNU tools here on macOS so its stat -c and sed -i keep their
    # Kindle semantics even after that PATH reset.
    if [ "$(uname -s)" = Darwin ]; then
        for c in stat sed; do
            real="$(command -v "g${c}")" || { echo "Install coreutils and gnu-sed to run launcher tests on macOS" >&2; exit 1; }
            ln -s "${real}" "${B}/${c}"
        done
    fi
    cat >"${B}/pidof" <<'EOF'
#!/bin/sh
if [ "$1" = "sh_integration_launcher" ] && [ -f "${VERSO_TEST_DIR}/sh-active" ]; then
    echo 4242
    exit 0
fi
if [ "$1" = "dropbear" ] && [ -f "${VERSO_TEST_DIR}/ssh-running" ]; then
    echo 4343
    exit 0
fi
if [ "$1" = "verso" ] && [ -f "${VERSO_TEST_DIR}/stock-running" ]; then
    echo 4545; exit 0
fi
if [ "$1" = "verso-redesign" ] && [ -f "${VERSO_TEST_DIR}/verso-running" ]; then
    echo 4444
    exit 0
fi
exit 1
EOF
    cat >"${B}/lipc-get-prop" <<'EOF'
#!/bin/sh
if [ "$1" = "com.lab126.appmgrd" ] && [ "$2" = "activeApp" ]; then
    if [ -s "${VERSO_TEST_DIR}/prop-activeApp" ]; then
        cat "${VERSO_TEST_DIR}/prop-activeApp"
    elif [ -f "${VERSO_TEST_DIR}/sh-active" ]; then
        echo com.notmarek.shell_integration.launcher
    else
        echo com.lab126.KPPMainApp
    fi
    exit 0
fi
# Queued replies for a property, one line per read; the last one stays.
q="${VERSO_TEST_DIR}/prop-$2"
if [ -s "${q}" ]; then
    head -n 1 "${q}"
    if [ "$(wc -l <"${q}")" -gt 1 ]; then
        tail -n +2 "${q}" >"${q}.new"
        cat "${q}.new" >"${q}"
    fi
    exit 0
fi
echo active
EOF
    cat >"${B}/killall" <<'EOF'
#!/bin/sh
echo "killall $*" >>"${VERSO_TEST_DIR}/calls"
if [ -f "${VERSO_TEST_DIR}/no-status-bar" ]; then
    case " $* " in
        *" JunoStatusBarDriver "*) exit 1 ;;
    esac
fi
EOF
    chmod +x "${B}/killall"
    for c in lipc-set-prop eips eips_v2; do
        printf '#!/bin/sh\necho "%s $*" >>"${VERSO_TEST_DIR}/calls"\n' "${c}" >"${B}/${c}"
    done
    # powerd's unlock after the PIN dialog, unless no-unlock says it never came
    # (as the real one, only the event's arguments, and 0 when it came).
    cat >"${B}/lipc-wait-event" <<'EOF'
#!/bin/sh
echo "lipc-wait-event $*" >>"${VERSO_TEST_DIR}/calls"
if [ -f "${VERSO_TEST_DIR}/block-unlock" ]; then
    : >"${VERSO_TEST_DIR}/waiting"
    exec sleep 30
fi
[ -f "${VERSO_TEST_DIR}/no-unlock" ] && exit 255
echo 1
EOF
    cat >"${B}/dmesg" <<'EOF'
#!/bin/sh
[ -f "${VERSO_TEST_DIR}/fake-dmesg" ] && cat "${VERSO_TEST_DIR}/fake-dmesg"
EOF
    # /tmp's free space in KiB, from a file.
    cat >"${B}/df" <<'EOF'
#!/bin/sh
echo "Filesystem 1024-blocks Used Available Capacity Mounted on"
echo "tmpfs 65536 0 $(cat "${VERSO_TEST_DIR}/tmp-free" 2>/dev/null || echo 50000) 0% /var"
EOF
    # A firewall that keeps its rules in a file, one per line.
    cat >"${B}/iptables" <<'EOF'
#!/bin/sh
echo "iptables $*" >>"${VERSO_TEST_DIR}/calls"
f="${VERSO_TEST_DIR}/rules"
op="$1"
shift
touch "${f}"
case "${op}" in
    -A) echo "$*" >>"${f}" ;;
    -C) grep -qxF -- "$*" "${f}" ;;
    -D)
        grep -qxF -- "$*" "${f}" || exit 1
        awk -v r="$*" 'd || $0 != r { print; next } { d = 1 }' "${f}" >"${f}.new"
        cat "${f}.new" >"${f}"
        ;;
    *) exit 2 ;;
esac
EOF
    for c in mv rm cp mkdir sync; do
        real="$(command -v "${c}")"
        if [ "${c}" = sync ] && [ -z "${REAL_SYNC:-}" ]; then
            finish="exit 0" # Don't sync this machine's disks hundreds of times.
        else
            finish="exec ${real} \"\$@\""
        fi
        cat >"${B}/${c}" <<EOF
#!/bin/sh
if [ "\${COUNT_STEPS:-}" = 1 ] && [ -z "\${VERSO_TEST_STAGE:-}" ]; then
    count=0
    if [ "\${PPID}" = "\${VERSO_LAUNCHER_PID:-}" ]; then
        count=1
    else
        case "\$(tr '\\0' ' ' </proc/\${PPID}/cmdline 2>/dev/null)" in
            */verso-launcher-[0-9]*.sh*) count=1 ;;
        esac
    fi
    if [ "\${count}" = 1 ]; then
        T="\${VERSO_TEST_DIR}"
        read -r n <"\${T}/steps" 2>/dev/null || n=0
        n=\$((n + 1))
        echo "\${n}" >"\${T}/steps"
        if [ "\${n}" = "\${CRASH_AT:-}" ]; then
            echo "power loss before step \${n}: ${c} \$*" >>"\${T}/calls"
            kill -KILL 0
        fi
    fi
fi
EOF
        if [ "${c}" = mv ]; then
            cat >>"${B}/${c}" <<'EOF'
if [ -f "${VERSO_TEST_DIR}/deny-docs-rename" ]; then
    mv_src=""
    mv_dst=""
    for mv_arg in "$@"; do
        case "${mv_arg}" in -*) continue ;; esac
        mv_src="${mv_dst}"
        mv_dst="${mv_arg}"
    done
    mv_s=0
    mv_d=0
    case "${mv_src}" in "${VERSO_STORAGE_ROOT}/documents/"*) mv_s=1 ;; esac
    case "${mv_dst}" in "${VERSO_STORAGE_ROOT}/documents/"*) mv_d=1 ;; esac
    if [ -n "${mv_src}" ] && [ "${mv_s}" != "${mv_d}" ]; then
        echo "mv: can't rename '${mv_src}': Operation not permitted" >&2
        exit 1
    fi
fi
EOF
        fi
        printf '%s\n' "${finish}" >>"${B}/${c}"
    done
    chmod 755 "${B}"/*
}

# The files of version 1 (0.1.0) or 2 (0.2.0) as installed under $1. Version
# 2 changes the app, the launcher, a font, the KUAL menu and the library
# scriptlet, removes a font, adds one, and turns the hyph folder into a file.
install_files() {
    d="$1"
    mkdir -p "${d}/verso-redesign/fonts" "${d}/verso-redesign/cre" "${d}/verso-redesign/tools" "${d}/extensions/verso-redesign" "${d}/documents"
    echo "user settings" >"${d}/verso-redesign/settings.json"
    echo "a book" >"${d}/documents/book.epub"
    echo "user font" >"${d}/verso-redesign/fonts/Mine.ttf"
    if [ -f "${HERE}/../dist/kindle/verso/tools/report.sh" ]; then
        cp "${HERE}/../dist/kindle/verso/tools/report.sh" "${d}/verso-redesign/tools/report.sh"
        chmod 755 "${d}/verso-redesign/tools/report.sh"
    fi
    if [ "$2" = 1 ]; then
        make_app 0.1.0 >"${d}/verso-redesign/verso-redesign"
        cp "${W}/launcher-1.sh" "${d}/verso-redesign/verso-redesign.sh"
        echo A1 >"${d}/verso-redesign/fonts/A.ttf"
        echo B1 >"${d}/verso-redesign/fonts/B.ttf"
        mkdir -p "${d}/verso-redesign/cre/hyph"
        echo pattern >"${d}/verso-redesign/cre/hyph/a.pat"
        echo menu1 >"${d}/extensions/verso-redesign/menu.json"
        echo scriptlet1 >"${d}/documents/Verso Redesign.sh"
        echo "installed 0.1.0" >"${d}/verso-redesign/installed.json"
    else
        make_app 0.2.0 >"${d}/verso-redesign/verso-redesign"
        cp "${W}/launcher-1.sh" "${d}/verso-redesign/verso-redesign.sh"
        echo A2 >"${d}/verso-redesign/fonts/A.ttf"
        echo C2 >"${d}/verso-redesign/fonts/C.ttf"
        echo hyph2 >"${d}/verso-redesign/cre/hyph"
        echo menu1 >"${d}/extensions/verso-redesign/menu.json"
        echo scriptlet1 >"${d}/documents/Verso Redesign.sh"
        echo "installed 0.2.0" >"${d}/verso-redesign/installed.json"
    fi
    chmod 755 "${d}/verso-redesign/verso-redesign" "${d}/verso-redesign/verso-redesign.sh" "${d}/documents/Verso Redesign.sh"
}

# Version 2, staged the way Verso stages it (crates/verso-update/src/stage.rs).
stage_v2() {
    s="${U}/staged"
    mkdir -p "${s}/app" "${s}/fonts" "${s}/crengine-data"
    make_app 0.2.0 >"${s}/app/verso-redesign"
    chmod 755 "${s}/app/verso-redesign"
    echo A2 >"${s}/fonts/A.ttf"
    echo C2 >"${s}/fonts/C.ttf"
    echo hyph2 >"${s}/crengine-data/hyph"
    echo "installed 0.2.0" >"${s}/installed.json"
    {
        printf 'verso-plan\t1\nidentity\tverso-redesign\nversion\t0.2.0\nfrom\t0.1.0\n'
        printf 'remove\tverso-redesign/cre/hyph/a.pat\nremove\tverso-redesign/fonts/B.ttf\n'
        p="verso-redesign/update/staged"
        printf 'install\t%s/app/verso-redesign\tverso-redesign/verso-redesign\n' "${p}"
        printf 'install\t%s/fonts/A.ttf\tverso-redesign/fonts/A.ttf\n' "${p}"
        printf 'install\t%s/fonts/C.ttf\tverso-redesign/fonts/C.ttf\n' "${p}"
        printf 'install\t%s/crengine-data/hyph\tverso-redesign/cre/hyph\n' "${p}"
        printf 'install\t%s/installed.json\tverso-redesign/installed.json\n' "${p}"
    } >"${s}/plan.txt"
    echo '{"format":1}' >"${s}/staged.json"
}

# A module install on version 1, staged as Staged::install_module does: the
# version stays 0.1.0 and the module's file goes into a new folder.
stage_module() {
    s="${U}/staged"
    mkdir -p "${s}/fonts-serif"
    echo S1 >"${s}/fonts-serif/S.ttf"
    echo "installed 0.1.0 with serif" >"${s}/installed.json"
    {
        printf 'verso-plan\t1\nidentity\tverso-redesign\nversion\t0.1.0\nfrom\t0.1.0\n'
        printf 'install\tverso-redesign/update/staged/fonts-serif/S.ttf\tverso-redesign/fonts/serif/S.ttf\n'
        printf 'install\tverso-redesign/update/staged/installed.json\tverso-redesign/installed.json\n'
    } >"${s}/plan.txt"
    echo '{"format":1}' >"${s}/staged.json"
}

# A module removal on version 1 (B.ttf standing in for its file), staged as
# Staged::remove_module does: only remove lines and the new installed.json.
stage_removal() {
    s="${U}/staged"
    mkdir -p "${s}"
    echo "installed 0.1.0 without B" >"${s}/installed.json"
    {
        printf 'verso-plan\t1\nidentity\tverso-redesign\nversion\t0.1.0\nfrom\t0.1.0\n'
        printf 'remove\tverso-redesign/fonts/B.ttf\n'
        printf 'install\tverso-redesign/update/staged/installed.json\tverso-redesign/installed.json\n'
    } >"${s}/plan.txt"
    echo '{"format":1}' >"${s}/staged.json"
}

if [ -n "${VERSO_TEST_STAGE:-}" ]; then
    case "${VERSO_TEST_STAGE}" in
        module) stage_module ;;
        removal) stage_removal ;;
        *) stage_v2 ;;
    esac
    exit
fi

# Every file under $1 with its checksum, leaving out the log, update/ and reports/.
snapshot() {
    (
        cd "$1" || exit 1
        files="$(find . -type f ! -path './verso-redesign/update/*' ! -path './verso-redesign/reports/*' ! -name 'verso-redesign.log*' ! -path './verso-redesign/data/.writer.lock' | sort)"
        [ -z "${files}" ] || printf '%s\n' "${files}" | while IFS= read -r file; do cksum "$file"; done
    )
}

# A fresh pretend Kindle with version 1 installed; $1 = 2 for version 2
# installed by an update (previous/ holding version 1's files).
fresh() {
    rm -rf "${R}" "${W}/tmp" "${W}/runs" "${W}/calls" "${W}/protocol" "${W}/steps" "${W}/rules" "${W}/rules.new" "${W}/sh-active" "${W}/ssh-running" "${W}/verso-running" "${W}/stock-running" "${W}/wifi-launch-state" "${W}"/prop-* "${W}/fake-dmesg" "${W}/deny-docs-rename" "${W}"/queue-* \
        "${W}"/default-* "${W}/tmp-free" "${W}/sysfs" "${W}/prettyversion" "${W}/no-unlock" "${W}/no-status-bar" "${W}/block-unlock" "${W}/waiting"
    mkdir -p "${R}" "${W}/tmp" "${W}/sysfs"
    : >"${W}/runs"
    : >"${W}/calls"
    install_files "${R}" 1
    # A 4-byte stride, 3 visible rows of 6; the landscape mode comes first.
    printf 'abcdefghijklmnopqrstuvwx' >"${W}/fb"
    echo 4 >"${W}/sysfs/stride"
    echo 4,6 >"${W}/sysfs/virtual_size"
    echo 0,0 >"${W}/sysfs/pan"
    printf 'U:6x4p-0\nU:4x3p-0\n' >"${W}/sysfs/modes"
    echo boot-1 >"${W}/boot-id"
}

# Runs the installed launcher like KUAL does, in its own process group;
# CRASH_AT=$1 loses power at that step.
launch() {
    : >"${W}/steps"
    (
        COUNT_STEPS="${COUNT_STEPS:-}" CRASH_AT="${1:-}" VERSO_TEST_DIR="${W}" VERSO_TEST_SCRIPT="${SELF}" VERSO_TEST_SHELL="${SH}" \
            VERSO_STORAGE_ROOT="${R}" VERSO_TMP="${TEST_TMP:-${W}/tmp}" VERSO_FB="${W}/fb" VERSO_FB_SYSFS="${W}/sysfs" VERSO_LAUNCHER_BIN="${W}/bin" \
            VERSO_LAUNCHER_SHELL="${SH}" VERSO_START_TIMEOUT=2 VERSO_REFUSAL_WAIT=0 \
            VERSO_BOOT_ID="${W}/boot-id" VERSO_PRETTYVERSION="${W}/prettyversion" \
            setsid ${SH} "${R}/verso-redesign/verso-redesign.sh" </dev/null >/dev/null 2>&1 &
        wait $!
    ) 2>/dev/null
}

# Runs the library scriptlet (documents/Verso Redesign.sh) like SH_Integration does.
# Verso Redesign.sh detaches and returns immediately; call wait_scriptlet to wait for
# the launched verso.sh to complete.
launch_scriptlet() {
    cp "${SCRIPTLET}" "${R}/documents/Verso Redesign.sh"
    chmod 755 "${R}/documents/Verso Redesign.sh"
    (
        VERSO_TEST_DIR="${W}" VERSO_TEST_SCRIPT="${SELF}" VERSO_TEST_SHELL="${SH}" \
            VERSO_STORAGE_ROOT="${R}" VERSO_TMP="${W}/tmp" VERSO_FB="${W}/fb" VERSO_FB_SYSFS="${W}/sysfs" VERSO_LAUNCHER_BIN="${W}/bin" \
            VERSO_LAUNCHER_SHELL="${SH}" VERSO_START_TIMEOUT=2 VERSO_REFUSAL_WAIT=0 \
            ${SH} "${R}/documents/Verso Redesign.sh" </dev/null >/dev/null 2>&1
    )
}

# Waits until verso.sh started by launch_scriptlet has run and finished restoring.
wait_scriptlet() {
    want_runs="${1:-1}"
    i=0
    while [ "${i}" -lt 80 ]; do
        got_runs="$(wc -l <"${W}/runs" | tr -d ' ')"
        if [ "${got_runs}" -ge "${want_runs}" ] &&
            [ ! -e "${W}/tmp/verso-launcher.lock" ] &&
            [ ! -e "${W}/tmp/verso-launcher.pid" ] &&
            [ -z "$(ls "${W}/tmp"/verso-launcher-*.sh 2>/dev/null)" ]; then
            return 0
        fi
        usleep 100000 2>/dev/null || sleep 0.1 2>/dev/null || sleep 1
        i=$((i + 1))
    done
    return 1
}

# A reboot after a power loss: /tmp is empty again.
reboot() {
    echo boot-2 >"${W}/boot-id"
    rm -rf "${W}/tmp"
    mkdir -p "${W}/tmp"
}

# --- Checks --------------------------------------------------------------------

fail() {
    echo "FAIL [${CASE}]: $*"
    FAILED=$((FAILED + 1))
}

begin() {
    CASE="$1"
    CASES=$((CASES + 1))
}

runs_are() {
    got="$(tr '\n' ' ' <"${W}/runs" | sed 's/ $//')"
    [ "${got}" = "$1" ] || fail "runs: expected '$1', got '${got}'"
}

installed_is() {
    snapshot "${R}" >"${W}/got.snap"
    if ! cmp -s "${W}/got.snap" "${W}/expect-$1.snap"; then
        fail "installed files aren't version $1:"
        diff "${W}/expect-$1.snap" "${W}/got.snap" | sed 's/^/    /' | head -n 20
    fi
}

absent() {
    for p in "$@"; do
        [ ! -e "${p}" ] || fail "${p#"${W}"/} should be gone"
    done
}

present() {
    for p in "$@"; do
        [ -e "${p}" ] || fail "${p#"${W}"/} is missing"
    done
}

no_update_state() {
    absent "${U}/journal-install" "${U}/journal-rollback" "${U}/journal-cleanup" "${U}/trial" \
        "${U}/staged" "${U}/rollback.json.new"
}

# The previous/ folder holds exactly version 1's replaced and removed files.
previous_is_v1() {
    present "${U}/previous/plan.txt"
    (
        cd "${U}/previous/files" 2>/dev/null || exit 0
        files="$(find . -type f | sort)"
        [ -z "${files}" ] || printf '%s\n' "${files}" | while IFS= read -r file; do cksum "$file"; done
    ) >"${W}/got-prev.snap"
    cmp -s "${W}/got-prev.snap" "${W}/expect-prev.snap" || {
        fail "previous/ isn't version 1's replaced files:"
        diff "${W}/expect-prev.snap" "${W}/got-prev.snap" | sed 's/^/    /' | head -n 20
    }
}

rollback_says() {
    f="${U}/rollback.json"
    [ -f "${f}" ] || {
        fail "no rollback.json"
        return
    }
    for want in "$@"; do
        grep -qF -- "${want}" "${f}" || fail "rollback.json lacks ${want}: $(cat "${f}")"
    done
}

ui_restored_once() {
    n="$(grep -c 'appmgrd start' "${W}/calls")"
    [ "${n}" = 1 ] || fail "the Kindle UI came back ${n} times"
    n="$(grep -c 'killall -STOP awesome' "${W}/calls")"
    [ "${n}" = 1 ] || fail "the Kindle UI was paused ${n} times"
    grep -q 'killall -CONT volumd' "${W}/calls" || fail "volumd wasn't resumed"
}

# --- Setup ---------------------------------------------------------------------

# Bind just the two exact fake images in the fixture launchers. Production
# accepts no runtime override. The real Rust fd contract is tested separately.
fixture_launcher() {
    first="$(make_app 0.1.0 | shasum -a 256 | cut -d' ' -f1)"
    second="$(make_app 0.2.0 | shasum -a 256 | cut -d' ' -f1)"
    sed -e "s/^LEGACY_ARM=.*/LEGACY_ARM=$first/" -e "s/^CURRENT_ARM=.*/CURRENT_ARM=$second/" \
        -e "s/\"Kindle:\\$/\"$2:\\$/g" "$1" >"${W}/launcher-1.sh"
}
fixture_launcher "$LAUNCHER" Kindle
# Version 2's launcher says so in the log.
sed '/^trap restore EXIT$/a\
log "launcher version 2"' "${LAUNCHER}" >"${W}/launcher-2.sh"
grep -q 'launcher version 2' "${W}/launcher-2.sh" || {
    echo "couldn't make the second launcher" >&2
    exit 1
}
make_bin
fresh
snapshot "${R}" >"${W}/expect-1.snap"
rm -rf "${W}/v2" && install_files "${W}/v2" 2
snapshot "${W}/v2" >"${W}/expect-2.snap"
(
    mkdir -p "${W}/prev/verso-redesign/fonts" "${W}/prev/verso-redesign/cre/hyph" "${W}/prev/extensions/verso-redesign" "${W}/prev/documents"
    cd "${W}/prev" || exit 1
    make_app 0.1.0 >verso-redesign/verso-redesign
    chmod 755 verso-redesign/verso-redesign
    echo A1 >verso-redesign/fonts/A.ttf
    echo B1 >verso-redesign/fonts/B.ttf
    echo pattern >verso-redesign/cre/hyph/a.pat
    echo "installed 0.1.0" >verso-redesign/installed.json
    find . -type f | sort | while IFS= read -r file; do cksum "$file"; done
) >"${W}/expect-prev.snap"
rm -rf "${W}/prev" "${W}/v2"

echo "==> launcher tests in ${W} with ${SH}"

# --- Cases ---------------------------------------------------------------------

# B1.1: bounded startup/handoff/recovery cases; no update/power-loss sweep.
if [ -n "${VERSO_TEST_STARTUP:-}" ]; then
    begin "startup phase order and normal Exit"
    fresh
    launch
    runs_are "0.1.0"
    ui_restored_once
    absent "${W}/tmp/verso-launcher.lock" "${W}/tmp/verso-launcher.pid"
    timing_log="${R}/verso-redesign/verso-redesign.log"
    sed -n 's/^launcher-startup: .* stage=\([^ ]*\) uptime_s=.*/\1/p' "$timing_log" >"${W}/startup-stages"
    awk '
      BEGIN { n=split("launcher-storage-entry launcher-private-entry handoff-complete framebuffer-save-enter framebuffer-save-ready pillow-disable-enter pillow-disable-ready stop-drawing-enter stop-drawing-ready prepare-enter admission-deferred prepare-ready environment-enter environment-ready run-admission-enter admission-enter pin-enter pin-copy-enter pin-copy-ready pin-private-hash-ready pin-ready admission-preflight-enter admission-ready run-admission-ready app-spawn restore-enter restore-home-requested restore-complete", expected, " ") }
      { if ($0 != expected[NR]) bad=1 }
      END { exit bad || NR != n }' "${W}/startup-stages" || fail "unexpected phase order: $(cat "${W}/startup-stages")"
    cp "$timing_log" "${W}/startup-normal.log"

    # Change only the disposable bootstrap. The real ARM digest never
    # comes from the environment, installation manifest or test executable.
    buffered_fixture() {
        fresh
        fixture_hash="$(make_app 0.1.0 | shasum -a 256 | cut -d' ' -f1)"
        sed "s/^BUFFERED_ARM=.*/BUFFERED_ARM=$fixture_hash/" "$W/launcher-1.sh" >"$R/verso-redesign/verso-redesign.sh"
    }

    begin "live checks bracket preflight only on the first ordinary launch"
    buffered_fixture
    echo restart >"$W/queue-0.1.0"
    launch
    runs_are "0.1.0 0.1.0"
    ui_restored_once
    awk '
      /stage=live-compare-ready / { matches++ }
      /stage=admission-preflight-enter / { if (++checks == 1 && matches != 1) bad=1 }
      /stage=app-spawn / { if (matches != 2) bad=1 }
      END { exit bad || checks != 2 || matches != 2 }' "$timing_log" || fail "incorrect live rechecks"

    for race in early replace silent failed; do
        begin "buffered check refuses $race"
        buffered_fixture
        (export VERSO_TEST_RACE="$race"; launch)
        runs_are ""
        ui_restored_once
        grep -q 'Writer admission refused' "$timing_log" || fail "missing refusal"
        ! grep -q 'stage=app-spawn ' "$timing_log" || fail "reached spawn"
        comparisons=1
        [ "$race" != replace ] || comparisons=2
        [ "$(grep -c 'stage=live-compare-enter ' "$timing_log")" = "$comparisons" ] || fail "wrong boundary"
        absent "$W/tmp/verso-launcher.lock" "$W/tmp/verso-launcher.pid"
    done

    begin "buffered-capable hand install keeps full live hashes"
    buffered_fixture
    mkdir -p "$U"
    : >"$U/hand-install"
    launch
    runs_are "0.1.0"
    ui_restored_once
    ! grep -q 'stage=live-compare-enter ' "$timing_log" || fail "changed installation admission"
    absent "$U/hand-install"

    # Only the disposable bootstrap accepts the host-built helper.
    if [ -n "${VERSO_TEST_PIN_TOOL:-}" ]; then
        tool="$R/verso-redesign/tools/vrd-pin"
        tool_hash="$(shasum -a 256 "$VERSO_TEST_PIN_TOOL" | cut -d' ' -f1)"
        pin_fixture() {
            buffered_fixture
            mkdir -p "$(dirname "$tool")"
            cp "$VERSO_TEST_PIN_TOOL" "$tool"
            sed -i "s/^PIN_TOOL_SHA256=.*/PIN_TOOL_SHA256=$tool_hash/" "$R/verso-redesign/verso-redesign.sh"
        }

        # Bind a distinct image to the new literal in the disposable launcher.
        compact_fixture() {
            pin_fixture
            image="$R/verso-redesign/verso-redesign"
            printf '\n# compact fixture\n' >>"$image"
            compact_hash="$(shasum -a 256 "$image" | cut -d' ' -f1)"
            sed -i "s/^COMPACT_ARM=.*/COMPACT_ARM=$compact_hash/" "$R/verso-redesign/verso-redesign.sh"
        }

        # Hold a restore just as Home becomes visible. Leave the genuine
        # launcher lock, fd 9 and private directory in the previous session.
        cp "$W/bin/lipc-set-prop" "$W/lipc-normal"
        cat >>"$W/bin/lipc-set-prop" <<'EOF'
if [ "$2" = start ] && [ "$3" = app://com.lab126.booklet.home ]; then
    : >"$VERSO_TEST_DIR/at-home"
    tick=0
    while [ -f "$VERSO_TEST_DIR/hold-home" ] && [ "$tick" -lt 160 ]; do
        sleep 0.04
        tick=$((tick+1))
    done
fi
EOF
        wait_log_count() {
            tick=0
            while [ "$(grep -c "$1" "$timing_log")" -lt "$2" ] && [ "$tick" -lt 100 ]; do
                sleep 0.04
                tick=$((tick+1))
            done
            [ "$(grep -c "$1" "$timing_log")" -eq "$2" ] || fail "expected $2 of $1"
        }
        for reopen in once twice timeout; do
            begin "Library reopen at Home during restore: $reopen"
            compact_fixture
            : >"$timing_log"
            rm -f "$W/at-home"
            : >"$W/hold-home"
            launch_scriptlet || fail "first entry failed"
            tick=0
            while [ ! -e "$W/at-home" ] && [ "$tick" -lt 100 ]; do
                sleep 0.04
                tick=$((tick+1))
            done
            present "$W/at-home"
            previous="$(cat "$W/tmp/verso-launcher.lock")"
            launch_scriptlet || fail "reopen failed"
            wait_log_count 'stage=reopen-wait-enter ' 1
            wait_log_count '^launcher-entry: .* stage=request ' 2
            if [ "$reopen" = twice ]; then
                : >"$W/sh-active"
                launch_scriptlet || fail "second reopen failed"
                wait_log_count 'stage=reopen-wait-enter ' 2
            elif [ "$reopen" = timeout ]; then
                wait_log_count 'stage=reopen-wait-timeout ' 1
                wait_log_count 'Verso is already running or' 1
            fi
            [ "$(cat "$W/tmp/verso-launcher.lock")" = "$previous" ] || fail "displaced restore"
            runs_are "0.1.0"
            wait_log_count 'stage=home-wait-enter ' 1
            rm "$W/hold-home"
            if [ "$reopen" = twice ]; then
                wait_log_count 'Verso is already running or' 1
                rm "$W/sh-active"
            fi
            if [ "$reopen" = timeout ]; then
                wait_scriptlet 1 || fail "timed out request left a launcher"
                runs_are "0.1.0"
                ui_restored_once
            else
                wait_scriptlet 2 || fail "lost reopen"
                runs_are "0.1.0 0.1.0"
                wait_log_count 'stage=restore-complete ' 2
                wait_log_count 'stage=admission-ready ' 2
                [ "$(grep -c 'appmgrd start' "$W/calls")" = 2 ] || fail "wrong Home restores"
            fi
            [ -z "$(ls "$W/tmp"/*.restoring 2>/dev/null)" ] || fail "leaked restore link"
        done
        mv "$W/lipc-normal" "$W/bin/lipc-set-prop"
        rm -f "$W/at-home"

        begin "active Integration service without pidof keeps UI and rejects duplicate entry"
        compact_fixture
        : >"$timing_log"
        echo app://tech.hackerdude.shell_integration.launcher >"$W/prop-activeApp"
        launch_scriptlet || fail "entry failed"
        wait_log_count 'stage=library-copy-ready ' 1
        launch_scriptlet || fail "duplicate entry failed"
        wait_log_count 'Verso is already running or' 1
        ! grep -q 'stage=reopen-wait-enter ' "$timing_log" || fail "queued duplicate behind startup"
        [ ! -s "$W/calls" ] || fail "early UI handoff"
        rm "$W/prop-activeApp"
        wait_scriptlet 1 || fail "Home did not release entry"
        runs_are "0.1.0"
        ui_restored_once

        # Hold Home in the fake SH_Integration process until the private
        # copy is complete. No UI, app, lock fd or data access may get ahead.
        waiting_copy() {
            compact_fixture
            mkdir -p "$U"
            echo 0.1.0 >"$U/seen-version"
            : >"$W/sh-active"
            launch_scriptlet || fail "Library entry refused"
            n=0
            while ! grep -q 'stage=library-copy-ready ' "$timing_log" 2>/dev/null && [ "$n" -lt 70 ]; do
                n=$((n+1))
                sleep 0.04
            done
            grep -q 'stage=library-copy-ready ' "$timing_log" || fail "did not overlap Home"
            ! grep -Eq 'stage=(handoff-complete|admission-preflight-enter|app-spawn) ' "$timing_log" || fail "early admission"
            [ ! -s "$W/calls" ] || fail "early UI"
            absent "$R/verso-redesign/data/.writer.lock"
            runs_are ""
        }

        begin "one private copy while waiting, fresh verification after handoff"
        waiting_copy
        rm "$W/sh-active"
        wait_scriptlet 1 || fail "prepared launch did not complete"
        runs_are "0.1.0"
        ui_restored_once
        awk '
          /stage=library-copy-ready / { ready++ }
          /stage=handoff-complete / { if (!ready) bad=1; handoff++ }
          /stage=parallel-pin-ready / { if (!handoff) bad=1; verified++ }
          /stage=admission-preflight-enter / { if (!verified) bad=1; checked++ }
          /stage=live-compare-ready / { if (!checked) bad=1; matched++ }
          /stage=app-spawn / { if (!matched) bad=1; launched++ }
          END { exit bad || ready!=1 || verified!=1 || checked!=1 || matched!=1 || launched!=1 }' "$timing_log" || fail "prepared launch order"
        [ -z "$(ls -d "$W/tmp"/writer.* 2>/dev/null)" ] || fail "leaked prepared image"

        for change in source helper private pending; do
            begin "Library rejects changed $change during Home wait"
            waiting_copy
            case "$change" in
                source) cp "$image" "$image.copy"; mv "$image.copy" "$image" ;;
                helper) printf x >>"$tool" ;;
                private) for file in "$W/tmp"/writer.*/new; do chmod 700 "$file"; printf x >>"$file"; done ;;
                pending) : >"$U/journal-install" ;;
            esac
            rm "$W/sh-active"
            wait_scriptlet 0 || fail "refused entry did not finish"
            runs_are ""
            ui_restored_once
            grep -q 'Writer admission refused' "$timing_log" || fail "no refusal"
            ! grep -Eq 'stage=(admission-preflight-enter|app-spawn) ' "$timing_log" || fail "reached preflight"
            [ "$change" != pending ] || present "$U/journal-install"
            [ -z "$(ls -d "$W/tmp"/writer.* 2>/dev/null)" ] || fail "leaked refused copy"
        done

        begin "unconfirmed Home cannot pause UI even after a successful copy"
        waiting_copy
        wait_scriptlet 0 || fail "Home timeout left a running launcher"
        rm -f "$W/sh-active"
        runs_are ""
        [ ! -s "$W/calls" ] || fail "changed UI during timeout"
        grep -q 'Home not confirmed' "$timing_log" || fail "missing timeout"
        absent "$R/verso-redesign/data/.writer.lock" "$W/tmp/verso-launcher.lock"
        [ -z "$(ls -d "$W/tmp"/writer.* 2>/dev/null)" ] || fail "leaked timed out copy"

        begin "Library hand install retains original recovery"
        compact_fixture
        mkdir -p "$U"
        : >"$U/hand-install"
        launch_scriptlet || fail "hand install failed"
        wait_scriptlet 1 || fail "hand install stalled"
        runs_are "0.1.0"
        ui_restored_once
        ! grep -q 'stage=library-copy-enter ' "$timing_log" || fail "early copy during install"
        absent "$U/hand-install"

        begin "compact admission overlaps identity collection without lending fd 9"
        compact_fixture
        cat >"$R/verso-redesign/tools/collect-diagnostics.sh" <<'EOF'
#!/bin/sh
[ "$1" = --identity ] || exit 1
if ( : >&9 ) 2>/dev/null; then exit 1; fi
i=0
while [ "$i" -lt 40 ]; do
    grep -q 'stage=pin-enter ' verso-redesign.log && { echo "overlap observed"; exit 0; }
    sleep 0.025
    i=$((i+1))
done
exit 1
EOF
        launch
        runs_are "0.1.0"
        ui_restored_once
        awk '
          /stage=environment-enter / { started++ }
          /stage=pin-enter / { if (!started) bad=1 }
          /env: overlap observed/ { stamp++ }
          /stage=parallel-pin-ready / { pinned++ }
          /stage=environment-joined / { if (!stamp || !pinned) bad=1; joined++ }
          /stage=admission-preflight-enter / { if (!joined) bad=1; checked++ }
          /stage=live-compare-ready / { if (!checked) bad=1; matched++ }
          /stage=app-spawn / { if (!matched) bad=1 }
          END { exit bad || joined != 1 || checked != 1 || matched != 1 }' "$timing_log" || fail "incorrect diagnostic or lock order"

        begin "compact diagnostic failure is non-fatal"
        compact_fixture
        printf '#!/bin/sh\n# --identity\nexit 5\n' >"$R/verso-redesign/tools/collect-diagnostics.sh"
        launch
        runs_are "0.1.0"
        ui_restored_once
        grep -q 'stage=environment-joined ' "$timing_log" || fail "unreaped diagnostic"

        for race in replace journal; do
            begin "compact launch refuses late $race"
            compact_fixture
            (export VERSO_TEST_RACE="$race"; launch)
            runs_are ""
            ui_restored_once
            grep -q 'Writer admission refused' "$timing_log" || fail "missing refusal"
            ! grep -q 'stage=app-spawn ' "$timing_log" || fail "late change reached spawn"
            [ "$race" != journal ] || present "$U/journal-install"
        done

        begin "failed compact pin collects the diagnostic before USB restoration"
        compact_fixture
        printf '\n# invalidated\n' >>"$image"
        printf '#!/bin/sh\n# --identity\nsleep 0.1\necho on-refusal\n' >"$R/verso-redesign/tools/collect-diagnostics.sh"
        launch
        runs_are ""
        ui_restored_once
        awk '
          /env: on-refusal/ { stamp++ }
          /stage=environment-joined / { if (!stamp) bad=1; joined++ }
          /launcher: done/ { if (!joined) bad=1; done++ }
          /stage=app-spawn / { bad=1 }
          END { exit bad || joined != 1 || done != 1 }' "$timing_log" || fail "orphan diagnostic after refusal"

        begin "authenticated helper once, post-lock recheck, sequential restart"
        pin_fixture
        echo restart >"$W/queue-0.1.0"
        launch
        runs_are "0.1.0 0.1.0"
        ui_restored_once
        awk '
          /stage=parallel-pin-ready / { pins++ }
          /stage=pin-copy-enter / { copies++ }
          /stage=admission-preflight-enter / { if (++checks == 1 && (pins != 1 || matches)) bad=1 }
          /stage=live-compare-ready / { matches++ }
          /stage=app-spawn / { if (matches != 1 || pins != 1) bad=1 }
          END { exit bad || checks != 2 || copies != 1 || matches != 1 || pins != 1 }' "$timing_log" || fail "incorrect pin or restart"

        for race in tamper redirect unlisted replace journal silent failed; do
            begin "parallel pin refuses $race and restores UI"
            pin_fixture
            case "$race" in
                tamper) printf '#!/bin/sh\ntouch "$VERSO_TEST_DIR/untrusted"\n' >"$tool" ;;
                redirect) rm "$tool"; ln -s "$VERSO_TEST_PIN_TOOL" "$tool" ;;
                unlisted) printf '\n# changed\n' >>"$R/verso-redesign/verso-redesign" ;;
            esac
            (export VERSO_TEST_RACE="$race"; launch)
            runs_are ""
            ui_restored_once
            absent "$W/untrusted" "$W/tmp/verso-launcher.lock" "$W/tmp/verso-launcher.pid"
            grep -q 'Writer admission refused' "$timing_log" || fail "missing refusal"
            ! grep -Eq 'stage=(pin-copy-enter|app-spawn) ' "$timing_log" || fail "retried or reached spawn"
            case "$race" in
                tamper|redirect|unlisted) ! grep -q 'stage=admission-preflight-enter ' "$timing_log" || fail "reached preflight" ;;
                journal) present "$U/journal-install" ;;
            esac
        done

        begin "hand install keeps sequential checks even with the helper"
        pin_fixture
        mkdir -p "$U"
        : >"$U/hand-install"
        launch
        runs_are "0.1.0"
        ui_restored_once
        ! grep -q 'stage=pin-tool-enter ' "$timing_log" || fail "changed installation admission"
        absent "$U/hand-install"
    fi

    begin "seen-version is idle and restart takes fresh admission"
    fresh
    mkdir -p "$U"
    echo 0.1.0 >"$U/seen-version"
    echo restart >"$W/queue-0.1.0"
    launch
    runs_are "0.1.0 0.1.0"
    ui_restored_once
    [ "$(grep -c 'stage=admission-deferred ' "$timing_log")" = 1 ] || fail "expected one deferral"
    [ "$(grep -c 'stage=admission-ready ' "$timing_log")" = 2 ] || fail "expected one admission per run"
    [ "$(cat "$U/seen-version")" = 0.1.0 ] || fail "changed bookkeeping"

    for race in replace journal; do
        begin "refuse late $race before spawn"
        fresh
        (export VERSO_TEST_RACE="$race"; launch)
        runs_are ""
        ui_restored_once
        grep -q 'stage=admission-deferred ' "$timing_log" || fail "missed ordinary launch path"
        grep -q 'Writer admission refused' "$timing_log" || fail "missing refusal"
        ! grep -q 'stage=app-spawn ' "$timing_log" || fail "race reached spawn"
        absent "$W/tmp/verso-launcher.lock" "$W/tmp/verso-launcher.pid"
        [ "$race" != journal ] || present "$U/journal-install"
    done

    begin "hand install admits before cleanup and again at execution"
    fresh
    mkdir -p "$U"
    : >"$U/hand-install"
    launch
    runs_are "0.1.0"
    ui_restored_once
    absent "$U/hand-install"
    [ "$(grep -c 'stage=admission-ready ' "$timing_log")" = 2 ] || fail "lost hand-install admission"

    begin "staged install retains pre-mutation admission and trial"
    fresh
    stage_v2
    launch
    runs_are "0.2.0"
    ui_restored_once
    installed_is 2
    previous_is_v1
    no_update_state
    ! grep -q 'stage=admission-deferred ' "$timing_log" || fail "deferred pending install"

    begin "unbound executable fails before app start and restores UI"
    fresh
    printf '\n# unbound\n' >>"${R}/verso-redesign/verso-redesign"
    launch
    runs_are ""
    ui_restored_once
    ! grep -q 'stage=app-spawn ' "${R}/verso-redesign/verso-redesign.log" || fail "unbound image reached app spawn"
    absent "${W}/tmp/verso-launcher.lock" "${W}/tmp/verso-launcher.pid"

    begin "failed app startup restores UI and releases locks"
    fresh
    echo fail >"${W}/default-0.1.0"
    launch
    runs_are "0.1.0"
    ui_restored_once
    grep -q 'stage=app-spawn ' "${R}/verso-redesign/verso-redesign.log" || fail "missing spawn boundary"
    absent "${W}/tmp/verso-launcher.lock" "${W}/tmp/verso-launcher.pid"

    # Simulate the first firmware repaint and a new user action as soon
    # as the window manager resumes. Saved pixels must already be in place.
    cp "$W/bin/killall" "$W/normal-killall"
    cat >>"$W/bin/killall" <<'EOF'
if [ "$*" = "-CONT awesome" ]; then
    test -f "$VERSO_TMP/verso-fb.dump" && echo "resume with pending snapshot" >>"$VERSO_TEST_DIR/calls"
    printf fresh-redraw >"$VERSO_FB"
    case "$(cat "$VERSO_TEST_DIR/handoff")" in
        active|failed) : >"$VERSO_TEST_DIR/sh-active" ;;
        uri)
            : >"$VERSO_TEST_DIR/sh-active"
            echo app://tech.hackerdude.shell_integration.launcher >"$VERSO_TEST_DIR/prop-activeApp" ;;
        process)
            : >"$VERSO_TEST_DIR/sh-active"
            echo com.lab126.KPPMainApp >"$VERSO_TEST_DIR/prop-activeApp" ;;
        id) echo com.notmarek.shell_integration.launcher >"$VERSO_TEST_DIR/prop-activeApp" ;;
    esac
fi
EOF
    for handoff in ordinary active uri process id failed; do
        begin "Library repaint on resume: $handoff"
        fresh
        echo "$handoff" >"$W/handoff"
        if [ "$handoff" = failed ]; then echo fail >"$W/default-0.1.0"; fi
        launch_scriptlet || fail "Library launch failed"
        wait_scriptlet 1 || fail "handoff stalled"
        runs_are "0.1.0"
        [ "$(cat "$W/fb")" = fresh-redraw ] || fail "overwrote fresh firmware pixels"
        ! grep -q 'pending snapshot' "$W/calls" || fail "late snapshot restore"
        grep -q 'disableEnablePillow enable' "$W/calls" || fail "Pillow left disabled"
        grep -q 'killall -CONT volumd' "$W/calls" || fail "USB not restored"
        absent "$W/tmp/verso-launcher.lock" "$W/tmp/verso-launcher.pid" "$W/tmp/verso-fb.dump"
        case "$handoff" in
            active|uri)
                ! grep -q 'appmgrd start' "$W/calls" || fail "interrupted new foreground launch"
                grep -q 'stage=restore-library-active ' "$timing_log" || fail "missing foreground observation"
                # A second Library request must still wait for Home and go through admission.
                launch_scriptlet || fail "reopen failed"
                echo ordinary >"$W/handoff"
                n=0
                while [ "$(grep -c 'stage=home-wait-enter ' "$timing_log")" -lt 2 ] && [ "$n" -lt 60 ]; do
                    sleep 0.04
                    n=$((n+1))
                done
                [ "$n" -lt 60 ] || fail "reopen did not reach Home wait"
                runs_are "0.1.0"
                rm -f "$W/prop-activeApp" "$W/sh-active"
                wait_scriptlet 2 || fail "reopen stalled"
                runs_are "0.1.0 0.1.0"
                [ "$(grep -c 'stage=admission-ready ' "$timing_log")" = 2 ] || fail "reopen skipped admission"
                [ "$(grep -c 'appmgrd start' "$W/calls")" = 1 ] || fail "wrong number of Home requests" ;;
            *)
                ui_restored_once
                grep -q 'stage=restore-home-requested ' "$timing_log" || fail "missing normal return" ;;
        esac
    done
    mv "$W/normal-killall" "$W/bin/killall"
    rm "$W/handoff"

    begin "Library detaches and waits for SH Integration before pausing UI"
    fresh
    : >"${W}/sh-active"
    launch_scriptlet || fail "entry failed"
    sleep 0.3
    [ ! -s "${W}/calls" ] || fail "paused before SH Integration returned"
    rm -f "${W}/sh-active"
    wait_scriptlet 1 || fail "entry did not finish"
    runs_are "0.1.0"
    ui_restored_once
    grep -q 'launched from library (waited [1-9]' "${R}/verso-redesign/verso-redesign.log" || fail "no Home wait recorded"
    cp "${R}/verso-redesign/verso-redesign.log" "${W}/startup-library.log"

    echo "${CASES} focused startup cases, ${FAILED} failed"
    [ "$FAILED" -eq 0 ]
    exit $?
fi

begin "plain start"
fresh
launch
runs_are "0.1.0"
installed_is 1
ui_restored_once
no_update_state
! grep -q 'iptables\|preventScreenSaver' "${W}/calls" || fail "touched the firewall or keep-awake"
grep -q "Verso ended: bye (code 0)" "${R}/verso-redesign/verso-redesign.log" || fail "clean exit not logged as bye"
grep -q "launched from an unknown source" "${R}/verso-redesign/verso-redesign.log" || fail "launch without a name not logged"
grep -q "active app at pause: com.lab126.KPPMainApp$" "${R}/verso-redesign/verso-redesign.log" || fail "the active app isn't logged"
! grep -q "has no end" "${R}/verso-redesign/verso-redesign.log" || fail "a first launch said the last session has no end"
absent "${R}/verso-redesign/running"
[ -z "$(ls "${R}/verso-redesign/reports"/crash-*.txt 2>/dev/null)" ] || fail "clean exit created a crash report"
# Only the visible screen was saved, and put back.
[ "$(cat "${W}/fb")" = abcdefghijkl ] || fail "screen not restored as saved: $(cat "${W}/fb")"
absent "${W}/tmp/verso-fb.dump"

if [ -n "${VERSO_TEST_AUTHORITY:-}" ]; then
    for target in data/books/id.json data/stats/books.json data/.writer.lock DATA/Stats/Books.json books/user.epub update/journal-rollback; do
        for owner in staged install rollback; do
            begin "preserve $target against $owner plan"
            fresh
            stage_v2
            path="$R/verso-redesign/$target"
            mkdir -p "$(dirname "$path")"
            echo retained >"$path"
            printf 'remove\tverso-redesign/%s\n' "$target" >>"$U/staged/plan.txt"
            if [ "$owner" != staged ]; then
                mkdir -p "$U/previous"
                cp "$U/staged/plan.txt" "$U/previous/plan.txt"
                [ -f "$U/journal-$owner" ] || : >"$U/journal-$owner"
            fi
            launch
            runs_are ""
            [ "$(cat "$path")" = retained ] || fail "modified protected destination"
            [ -f "$U/staged/staged.json" ] || fail "lost stage"
        done
    done
    for target in verso-redesign/verso-redesign.sh verso-redesign/bin/helper verso-redesign/tools/report.sh verso-redesign/tools/vrd-pin \
        'documents/Verso Redesign.sh' extensions/verso-redesign/menu.json nm/verso-redesign kfmon/config/verso-redesign.ini; do
        for owner in staged install rollback; do
            begin "protected bootstrap $target against $owner"
            fresh
            stage_v2
            sed '$d' "$U/staged/plan.txt" >"$W/plan"
            printf 'replace\tverso-redesign/update/staged/launcher/new\t%s\n' "$target" >>"$W/plan"
            tail -n 1 "$U/staged/plan.txt" >>"$W/plan"
            cp "$W/plan" "$U/staged/plan.txt"
            mkdir -p "$U/staged/launcher"
            echo untrusted >"$U/staged/launcher/new"
            if [ "$owner" != staged ]; then
                mkdir -p "$U/previous"
                cp "$W/plan" "$U/previous/plan.txt"
                : >"$U/journal-$owner"
            fi
            launch
            runs_are ""
            installed_is 1
            cmp "$W/plan" "$U/staged/plan.txt" || fail "lost plan"
            [ "$owner" = staged ] || present "$U/journal-$owner"
        done
    done
    begin "component plans cannot replace a custom data namespace"
    fresh
    stage_v2
    (export VERSO_DATA="$R/verso-redesign/fonts"
     launch)
    runs_are ""
    [ -f "$U/staged/staged.json" ] || fail "lost stage"
    installed_is 1
    for damage in missing corrupt; do
        begin "refuse $damage trial authority twice and retry after repair"
        fresh
        mkdir -p "$U/previous"
        echo 2 >"$U/trial"
        if [ "$damage" = corrupt ]; then
            printf 'verso-plan\t1\nidentity\tverso-redesign\nversion\t0.1.0\n' >"$U/previous/plan.txt"
            echo unknown >"$U/trial"
        fi
        launch
        launch
        runs_are ""
        [ -f "$U/trial" ] || fail "lost trial"
        rm -f "$U/trial" "$U/previous/plan.txt"
        launch
        runs_are "0.1.0"
    done
    echo "$CASES admission cases including initial clean start, $FAILED failed"
    [ "$FAILED" -eq 0 ]
    exit $?
fi

begin "fork refuses stock activity before touching firmware"
fresh
: >"${W}/stock-running"
launch
runs_are ""
! grep -q 'killall\|lipc-set-prop' "${W}/calls" || fail "touched firmware while stock was active"

for boundary in install remove previous symlink journal fat-alias; do
    begin "fork refuses foreign ${boundary} state"
    fresh
    mkdir -p "${R}/verso/data" "${R}/verso/fonts"
    echo stock >"${R}/verso/data/settings.json"
    stage_v2
    case "${boundary}" in
        install) printf 'install\tverso-redesign/update/staged/app/verso-redesign\tverso/data/settings.json\n' >>"${U}/staged/plan.txt" ;;
        remove) printf 'remove\tverso/data/settings.json\n' >>"${U}/staged/plan.txt" ;;
        previous)
            mkdir -p "${U}/previous"
            cp "${U}/staged/plan.txt" "${U}/previous/plan.txt"
            printf 'remove\tverso/data/settings.json\n' >>"${U}/previous/plan.txt" ;;
        symlink)
            rm -rf "${R}/verso-redesign/fonts"
            ln -s "${R}/verso/fonts" "${R}/verso-redesign/fonts" ;;
        fat-alias) printf 'remove\tverso-redesign/.. /verso/data/settings.json\n' >>"${U}/staged/plan.txt" ;;
        journal) ln -s "${R}/verso/data/settings.json" "${U}/journal-install" ;;
    esac
    launch
    runs_are ""
    [ "$(cat "${R}/verso/data/settings.json")" = stock ] || fail "modified stock state"
    [ ! -e "${R}/verso/fonts/A.ttf" ] || fail "followed a link into stock fonts"
done

# Map only the fixed firmware anchors in a fixture copy of the assembled
# launcher. Production has no environment override for this trust boundary.
runtime_alias_fixture() {
    fresh
    rm -rf "${W}/var" "${W}/foreign-tmp"
    mkdir -p "${W}/var/tmp" "${W}/foreign-tmp"
    rmdir "${W}/tmp"
    ln -s "${W}/var/tmp" "${W}/tmp"
    TEST_TMP="${W}/tmp/verso-redesign"
    sed 's@no_links_with_tmp "$1" /tmp /var/tmp@no_links_with_tmp "$1" "${VERSO_TEST_DIR}/tmp" "${VERSO_TEST_DIR}/var/tmp"@' \
        "${W}/launcher-1.sh" >"${R}/verso-redesign/verso-redesign.sh"
    echo stock >"${W}/foreign-tmp/sentinel"
}

begin "firmware tmp alias starts and restores the assembled launcher"
runtime_alias_fixture
launch
runs_are "0.1.0"
ui_restored_once
absent "${TEST_TMP}/verso-launcher.lock" "${TEST_TMP}/verso-launcher.pid" "${R}/verso-redesign/running"
[ "$(cat "${W}/foreign-tmp/sentinel")" = stock ] || fail "modified foreign data"

for boundary in unexpected relative broken newline target ancestor runtime pid log sibling stock traversal; do
    begin "firmware tmp alias refuses ${boundary} redirection before writes"
    runtime_alias_fixture
    case "${boundary}" in
        unexpected) rm "${W}/tmp"; ln -s "${W}/foreign-tmp" "${W}/tmp" ;;
        relative) rm "${W}/tmp"; ln -s var/tmp "${W}/tmp" ;;
        broken) rm "${W}/tmp"; ln -s "${W}/missing-tmp" "${W}/tmp" ;;
        newline)
            rm "${W}/tmp"
            newline_target="$(printf '%s\nx' "${W}/var/tmp")"
            ln -s "${newline_target%x}" "${W}/tmp"
            ;;
        target) rmdir "${W}/var/tmp"; ln -s "${W}/foreign-tmp" "${W}/var/tmp" ;;
        ancestor)
            rmdir "${W}/var/tmp" "${W}/var"
            mkdir "${W}/foreign-tmp/tmp"
            ln -s "${W}/foreign-tmp" "${W}/var"
            ;;
        runtime) ln -s "${W}/foreign-tmp" "${TEST_TMP}" ;;
        pid) mkdir "${TEST_TMP}"; ln -s "${W}/foreign-tmp/sentinel" "${TEST_TMP}/verso-launcher.pid" ;;
        log) ln -s "${W}/foreign-tmp/sentinel" "${R}/verso-redesign/verso-redesign.log" ;;
        sibling) TEST_TMP="${W}/tmp/verso-redesign-other" ;;
        stock) TEST_TMP="${W}/tmp/verso" ;;
        traversal) TEST_TMP="${W}/tmp/verso-redesign/../outside" ;;
    esac
    launch
    runs_are ""
    [ ! -s "${W}/calls" ] || fail "touched firmware before rejecting a path"
    [ "$(cat "${W}/foreign-tmp/sentinel")" = stock ] || fail "modified foreign data"
    [ "$(find "${W}/foreign-tmp" -type f | wc -l | tr -d ' ')" = 1 ] || fail "wrote into a redirected target"
    case "${boundary}" in
        runtime | pid) ;; # This directory/link was deliberately seeded.
        *) [ ! -d "${TEST_TMP}" ] || fail "created runtime before validating ancestors" ;;
    esac
done
if [ -n "${KOBO_LAUNCHER:-}" ]; then
    begin "assembled Kobo rejects redirected tmp before creating runtime"
    runtime_alias_fixture
    rm "${W}/tmp"
    ln -s "${W}/foreign-tmp" "${W}/tmp"
    sed 's@no_links_with_tmp "$1" /tmp /var/tmp@no_links_with_tmp "$1" "${VERSO_TEST_DIR}/tmp" "${VERSO_TEST_DIR}/var/tmp"@' \
        "${KOBO_LAUNCHER}" >"${W}/kobo-guard.sh"
    VERSO_TEST_DIR="${W}" VERSO_STORAGE_ROOT="${R}" VERSO_TMP="${TEST_TMP}" \
        VERSO_LAUNCHER_BIN="${W}/bin" ${SH} "${W}/kobo-guard.sh" >/dev/null 2>&1
    [ "$?" -ne 0 ] || fail "Kobo accepted a redirected runtime"
    [ ! -d "${TEST_TMP}" ] || fail "Kobo created runtime before validating ancestors"
    [ ! -s "${W}/calls" ] || fail "Kobo touched firmware before rejecting a path"
fi
TEST_TMP=""

if [ -n "${VERSO_TEST_FORK_PATHS:-}" ]; then
    echo "${CASES} focused fork path cases, ${FAILED} failed"
    [ "${FAILED}" -eq 0 ]
    exit $?
fi

begin "Amazon's screensaver unloaded while Verso runs"
fresh
echo "screensaver langpicker blankwindow usb" >"${W}/prop-load"
launch
got="$(grep -E 'blanket|awesome' "${W}/calls" | tr '\n' '|')"
[ "${got}" = "killall -STOP awesome|lipc-set-prop com.lab126.blanket unload screensaver|lipc-set-prop com.lab126.blanket load screensaver|killall -CONT awesome|" ] ||
    fail "screensaver calls out of order: ${got}"
absent "${W}/tmp/verso-screensaver-unloaded"
# Special Offers: the ad screensaver instead.
: >"${W}/calls"
echo "langpicker blankwindow ad_screensaver usb" >"${W}/prop-load"
launch
got="$(grep blanket "${W}/calls" | tr '\n' '|')"
[ "${got}" = "lipc-set-prop com.lab126.blanket unload ad_screensaver|lipc-set-prop com.lab126.blanket load ad_screensaver|" ] ||
    fail "ad screensaver calls: ${got}"
# A killed launcher left it unloaded: the next one loads it back.
: >"${W}/calls"
echo "langpicker blankwindow usb" >"${W}/prop-load"
echo screensaver >"${W}/tmp/verso-screensaver-unloaded"
launch
[ "$(grep -c blanket "${W}/calls")" = 1 ] && grep -q 'blanket load screensaver' "${W}/calls" ||
    fail "a screensaver left unloaded wasn't loaded back: $(grep blanket "${W}/calls")"
absent "${W}/tmp/verso-screensaver-unloaded"
# Not loaded and no marker (another hack's choice): left alone.
: >"${W}/calls"
launch
! grep -q blanket "${W}/calls" || fail "touched a screensaver Verso didn't unload"

begin "title bar shrunk below firmware 5.12.4"
fresh
mkdir -p "${R}/verso-redesign/bin"
cat >"${R}/verso-redesign/bin/vrd-titlebar" <<'EOF'
#!/bin/sh
echo "titlebar $*" >>"${VERSO_TEST_DIR}/calls"
# Height: 41, or what a test left in titlebar-height (1 when a bar is still shrunk).
[ "$1" = shrink ] && { cat "${VERSO_TEST_DIR}/titlebar-height" 2>/dev/null || echo 41; }
[ "$1" = restore ] && [ -f "${VERSO_TEST_DIR}/titlebar-restore-fails" ] && exit 1
exit 0
EOF
chmod 755 "${R}/verso-redesign/bin/vrd-titlebar"
echo "Kindle 5.12.2.2 (2955280010)" >"${W}/prettyversion"
launch
runs_are "0.1.0"
# Shrunk while awesome runs, restored after it runs again.
got="$(grep -E 'titlebar|awesome|appmgrd' "${W}/calls" | tr '\n' '|')"
[ "${got}" = "titlebar shrink|killall -STOP awesome|killall -CONT awesome|lipc-set-prop com.lab126.appmgrd start app://com.lab126.booklet.home|titlebar restore 41|" ] ||
    fail "title bar calls out of order: ${got}"
[ -z "$(ls -d "${W}/tmp"/titlebar-* 2>/dev/null)" ] || fail "the tool's session directory was left in /tmp"
absent "${W}/tmp/verso-title-bar-height"
for fw in 5.12.4 5.13.6; do
    : >"${W}/calls"
    echo "Kindle ${fw} (x)" >"${W}/prettyversion"
    launch
    ! grep -q titlebar "${W}/calls" || fail "title bar changed on ${fw}"
done

begin "title bar still shrunk by a launch that never restored it"
fresh
mkdir -p "${R}/verso-redesign/bin"
cat >"${R}/verso-redesign/bin/vrd-titlebar" <<'EOF'
#!/bin/sh
echo "titlebar $*" >>"${VERSO_TEST_DIR}/calls"
[ "$1" = shrink ] && { cat "${VERSO_TEST_DIR}/titlebar-height" 2>/dev/null || echo 41; }
[ "$1" = restore ] && [ -f "${VERSO_TEST_DIR}/titlebar-restore-fails" ] && exit 1
exit 0
EOF
chmod 755 "${R}/verso-redesign/bin/vrd-titlebar"
echo "Kindle 5.12.2.2 (2955280010)" >"${W}/prettyversion"
# The restore fails, as when the launcher is killed first: the height stays noted.
: >"${W}/titlebar-restore-fails"
launch
[ "$(cat "${W}/tmp/verso-title-bar-height")" = 41 ] || fail "real height not noted"
# The next launch finds the bar at 1 px and puts back the noted height.
rm -f "${W}/titlebar-restore-fails"
echo 1 >"${W}/titlebar-height"
: >"${W}/calls"
launch
grep -q '^titlebar restore 41$' "${W}/calls" || fail "not restored to the noted height: $(cat "${W}/calls")"
! grep -q '^titlebar restore 1$' "${W}/calls" || fail "restored to the shrunk height"
absent "${W}/tmp/verso-title-bar-height"
# With nothing noted, 1 px isn't a height to restore: leave the bar alone.
: >"${W}/calls"
launch
! grep -q '^titlebar restore' "${W}/calls" || fail "restored an unknown height: $(cat "${W}/calls")"
grep -q "height is unknown" "${R}/verso-redesign/verso-redesign.log" || fail "unknown height not logged"
absent "${W}/tmp/verso-title-bar-height"

begin "no room in /tmp to save the screen"
fresh
echo 16000 >"${W}/tmp-free"
launch
runs_are "0.1.0"
ui_restored_once
[ "$(cat "${W}/fb")" = abcdefghijklmnopqrstuvwx ] || fail "screen written back: $(cat "${W}/fb")"
grep -q "not saving the screen: 16000 KiB free" "${R}/verso-redesign/verso-redesign.log" || fail "skipped save not logged"

if [ -f "${SCRIPTLET}" ]; then
    begin "scriptlet headers and SH_Integration handoff"
    fresh
    # readScriptHeader in SH_Integration stops after 6 lines.
    hdr="$(head -n 6 "${SCRIPTLET}")"
    printf '%s\n' "${hdr}" | grep -qx "# Name: Verso Redesign" || fail "missing '# Name: Verso' in first 6 lines"
    printf '%s\n' "${hdr}" | grep -qx "# Author: Verso" || fail "missing '# Author: Verso' in first 6 lines"
    printf '%s\n' "${hdr}" | grep -qx "# DontUseFBInk" || fail "missing '# DontUseFBInk' in first 6 lines"
    printf '%s\n' "${hdr}" | grep -q "^# Icon: data:image/png;base64," || fail "missing '# Icon:' data URI in first 6 lines"
    : >"${W}/sh-active"
    launch_scriptlet || fail "Verso Redesign.sh exited non-zero"
    usleep 250000 2>/dev/null || sleep 0.25 2>/dev/null || sleep 1
    [ ! -s "${W}/calls" ] || fail "verso.sh paused Kindle UI before SH_Integration unloaded: $(cat "${W}/calls")"
    rm -f "${W}/sh-active"
    wait_scriptlet 1 || fail "scriptlet launch did not finish"
    runs_are "0.1.0"
    ui_restored_once
    absent "${W}/tmp/verso-launcher.lock" "${W}/tmp/verso-launcher.pid"
    [ -z "$(ls "${W}/tmp"/verso-launcher* 2>/dev/null)" ] || fail "leftover launcher tmp files: $(ls "${W}/tmp"/verso-launcher*)"
    grep -q "launched from library (waited [1-9][0-9]* of 50 times for Home)" "${R}/verso-redesign/verso-redesign.log" ||
        fail "library launch and its wait not logged: $(grep 'launched from' "${R}/verso-redesign/verso-redesign.log")"

    begin "scriptlet repeated launches leave clean state"
    fresh
    for i in 1 2 3; do
        launch_scriptlet || fail "Verso Redesign.sh failed on run ${i}"
        wait_scriptlet "${i}" || fail "scriptlet run ${i} did not finish"
    done
    runs_are "0.1.0 0.1.0 0.1.0"
    [ "$(grep -c "launched from library (waited 0 of 50 times for Home)" "${R}/verso-redesign/verso-redesign.log")" = 3 ] ||
        fail "library launches not logged: $(grep 'launched from' "${R}/verso-redesign/verso-redesign.log")"
    [ "$(grep -c 'killall -STOP awesome' "${W}/calls")" = 3 ] || fail "expected 3 UI pauses"
    [ "$(grep -c 'appmgrd start' "${W}/calls")" = 3 ] || fail "expected 3 UI restores"
    [ "$(grep -c 'killall -CONT volumd' "${W}/calls")" = 3 ] || fail "expected 3 volumd resumes"
    absent "${W}/tmp/verso-launcher.lock" "${W}/tmp/verso-launcher.pid"
    [ -z "$(ls "${W}/tmp"/verso-launcher* 2>/dev/null)" ] || fail "leftover launcher tmp files: $(ls "${W}/tmp"/verso-launcher*)"
fi

if [ -d "${KPM_DIR}" ]; then
    # Builds an unpacked KPM package folder matching verso-<v>.kpkg layout.
    make_kpm_pkg() {
        pkg="$1"
        ver="$2"
        rm -rf "${pkg}"
        mkdir -p "${pkg}/payload/documents" "${pkg}/payload/extensions/verso-redesign" \
            "${pkg}/payload/verso-redesign/bin" "${pkg}/payload/verso-redesign/data/cre/hyph" \
            "${pkg}/payload/verso-redesign/fonts" "${pkg}/payload/verso-redesign/update" \
            "${pkg}/payload/verso-redesign/wordforms"
        cp "${KPM_DIR}/install.sh" "${KPM_DIR}/launch.sh" "${KPM_DIR}/uninstall.sh" "${pkg}/"
        chmod 755 "${pkg}/install.sh" "${pkg}/launch.sh" "${pkg}/uninstall.sh"
        if [ "${ver}" = 1 ]; then
            make_app 0.1.0 >"${pkg}/payload/verso-redesign/verso-redesign"
            cp "${W}/launcher-1.sh" "${pkg}/payload/verso-redesign/verso-redesign.sh"
            printf '#!/bin/sh\n# Name: Verso Redesign\n# v1\n' >"${pkg}/payload/documents/Verso Redesign.sh"
            echo "config v1" >"${pkg}/payload/extensions/verso-redesign/config.xml"
            echo "menu v1" >"${pkg}/payload/extensions/verso-redesign/menu.json"
            echo "mdns v1" >"${pkg}/payload/verso-redesign/bin/vrd-mdns"
            echo "css v1" >"${pkg}/payload/verso-redesign/data/cre/epub.css"
            echo "pat v1" >"${pkg}/payload/verso-redesign/data/cre/hyph/en.pat"
            echo "literata v1" >"${pkg}/payload/verso-redesign/fonts/Literata-Regular.ttf"
            echo "old font v1" >"${pkg}/payload/verso-redesign/fonts/Old.ttf"
            echo "ru v1" >"${pkg}/payload/verso-redesign/wordforms/ru.vwf"
            echo '{"format":1,"version":"0.1.0","dev":false,"components":[]}' >"${pkg}/payload/verso-redesign/installed.json"
        else
            make_app 0.2.0 >"${pkg}/payload/verso-redesign/verso-redesign"
            cp "${W}/launcher-2.sh" "${pkg}/payload/verso-redesign/verso-redesign.sh"
            printf '#!/bin/sh\n# Name: Verso Redesign\n# v2\n' >"${pkg}/payload/documents/Verso Redesign.sh"
            echo "config v2" >"${pkg}/payload/extensions/verso-redesign/config.xml"
            echo "menu v2" >"${pkg}/payload/extensions/verso-redesign/menu.json"
            echo "mdns v2" >"${pkg}/payload/verso-redesign/bin/vrd-mdns"
            echo "css v2" >"${pkg}/payload/verso-redesign/data/cre/epub.css"
            echo "pat v2" >"${pkg}/payload/verso-redesign/data/cre/hyph/en.pat"
            echo "literata v2" >"${pkg}/payload/verso-redesign/fonts/Literata-Regular.ttf"
            echo "new font v2" >"${pkg}/payload/verso-redesign/fonts/New.ttf"
            echo "ru v2" >"${pkg}/payload/verso-redesign/wordforms/ru.vwf"
            echo '{"format":1,"version":"0.2.0","dev":false,"components":[]}' >"${pkg}/payload/verso-redesign/installed.json"
        fi
        : >"${pkg}/payload/verso-redesign/update/hand-install"
        chmod 755 "${pkg}/payload/verso-redesign/verso-redesign" "${pkg}/payload/verso-redesign/verso-redesign.sh" \
            "${pkg}/payload/documents/Verso Redesign.sh" "${pkg}/payload/verso-redesign/bin/vrd-mdns"
        (cd "${pkg}/payload" && find . -type f | sed 's|^\./||' | sort) >"${pkg}/files.txt"
    }

    # kpm_run PKG SCRIPT [ARG]: runs a package hook like KPM does.
    kpm_run() {
        (cd "$1" && VERSO_TEST_DIR="${W}" VERSO_LAUNCHER_BIN="${W}/bin" VERSO_STORAGE_ROOT="${R}" \
            ${SH} "./$2" ${3:+"$3"} >/dev/null 2>&1)
    }

    make_kpm_pkg "${W}/kpm-v1" 1
    make_kpm_pkg "${W}/kpm-v2" 2

    begin "kpm install.sh installs required files and preserves verso-redesign/data and verso-redesign/ssh"
    rm -rf "${R}" "${W}/tmp" "${W}/runs" "${W}/calls"
    mkdir -p "${R}/verso-redesign/data/books" "${R}/verso-redesign/ssh" "${R}/verso-redesign/fonts" \
        "${R}/documents" "${R}/extensions/other" "${W}/tmp"
    echo "user settings" >"${R}/verso-redesign/data/settings.json"
    echo "book state" >"${R}/verso-redesign/data/books/b1.json"
    echo "ssh-ed25519 AAAA" >"${R}/verso-redesign/ssh/authorized_keys"
    echo "user font" >"${R}/verso-redesign/fonts/User.ttf"
    echo "a book" >"${R}/documents/book.epub"
    echo "other ext" >"${R}/extensions/other/menu.json"
    kpm_run "${W}/kpm-v1" install.sh || fail "install.sh exited non-zero"
    present "${R}/verso-redesign/verso-redesign" "${R}/verso-redesign/verso-redesign.sh" "${R}/verso-redesign/installed.json" \
        "${R}/verso-redesign/update/hand-install" "${R}/documents/Verso Redesign.sh" \
        "${R}/extensions/verso-redesign/config.xml" "${R}/extensions/verso-redesign/menu.json" \
        "${R}/verso-redesign/bin/vrd-mdns" "${R}/verso-redesign/data/cre/epub.css" \
        "${R}/verso-redesign/fonts/Literata-Regular.ttf" "${R}/verso-redesign/fonts/Old.ttf" \
        "${R}/verso-redesign/wordforms/ru.vwf"
    [ -x "${R}/verso-redesign/verso-redesign" ] && [ -x "${R}/verso-redesign/verso-redesign.sh" ] && [ -x "${R}/documents/Verso Redesign.sh" ] ||
        fail "installed executables lost +x bit"
    [ "$(cat "${R}/verso-redesign/data/settings.json")" = "user settings" ] || fail "settings.json modified"
    [ "$(cat "${R}/verso-redesign/data/books/b1.json")" = "book state" ] || fail "book state modified"
    [ "$(cat "${R}/verso-redesign/ssh/authorized_keys")" = "ssh-ed25519 AAAA" ] || fail "ssh keys modified"
    [ "$(cat "${R}/verso-redesign/fonts/User.ttf")" = "user font" ] || fail "user font modified"
    [ "$(cat "${R}/documents/book.epub")" = "a book" ] || fail "book modified"
    [ -z "$(find "${R}" -name '*.kpm-tmp')" ] || fail "staging files left: $(find "${R}" -name '*.kpm-tmp')"

    begin "kpm upgrade replaces app files without touching verso-redesign/data or verso-redesign/ssh"
    kpm_run "${W}/kpm-v1" uninstall.sh upgrade || fail "uninstall.sh upgrade exited non-zero"
    kpm_run "${W}/kpm-v2" install.sh upgrade || fail "install.sh upgrade exited non-zero"
    present "${R}/verso-redesign/verso-redesign" "${R}/verso-redesign/verso-redesign.sh" "${R}/verso-redesign/installed.json" \
        "${R}/verso-redesign/update/hand-install" "${R}/documents/Verso Redesign.sh" \
        "${R}/extensions/verso-redesign/menu.json" "${R}/verso-redesign/fonts/New.ttf"
    absent "${R}/verso-redesign/fonts/Old.ttf"
    grep -q '"0.2.0"' "${R}/verso-redesign/installed.json" || fail "installed.json not updated to 0.2.0"
    grep -q '# v2' "${R}/documents/Verso Redesign.sh" || fail "Verso Redesign.sh not updated to v2"
    [ "$(cat "${R}/verso-redesign/data/cre/epub.css")" = "css v2" ] || fail "crengine-data not updated to v2"
    [ "$(cat "${R}/verso-redesign/data/settings.json")" = "user settings" ] || fail "settings.json touched by upgrade"
    [ "$(cat "${R}/verso-redesign/data/books/b1.json")" = "book state" ] || fail "book state touched by upgrade"
    [ "$(cat "${R}/verso-redesign/ssh/authorized_keys")" = "ssh-ed25519 AAAA" ] || fail "ssh keys touched by upgrade"
    [ "$(cat "${R}/verso-redesign/fonts/User.ttf")" = "user font" ] || fail "user font touched by upgrade"

    begin "kpm refuses to install or uninstall while Verso runs"
    : >"${W}/verso-running"
    ! kpm_run "${W}/kpm-v1" install.sh upgrade || fail "install.sh ran while Verso runs"
    ! kpm_run "${W}/kpm-v2" uninstall.sh || fail "uninstall.sh ran while Verso runs"
    rm -f "${W}/verso-running"
    grep -q '"0.2.0"' "${R}/verso-redesign/installed.json" || fail "installed.json changed while Verso runs"
    present "${R}/verso-redesign/verso-redesign" "${R}/documents/Verso Redesign.sh" "${R}/extensions/verso-redesign/menu.json"

    begin "kpm full uninstall removes app, KUAL, scriptlet and what updates added, keeping user data"
    mkdir -p "${R}/documents/Verso Redesign.sh.sdr" "${R}/verso-redesign/cache" "${R}/verso-redesign/update/staged"
    echo "thumb" >"${R}/documents/Verso Redesign.sh.sdr/icon.png"
    echo "cache" >"${R}/verso-redesign/cache/book.cr3"
    echo "plan" >"${R}/verso-redesign/update/staged/plan.txt"
    echo "log" >"${R}/verso-redesign/verso-redesign.log"
    # Files that updates and Downloads added, which no package lists.
    for f in bin/sftp-server tools/report.sh fonts/serif/Charis.ttf wordforms/de.vwf data/cre/hyph/de.pat \
        dictionaries/wordnet/wordnet.ifo licenses/OFL.txt; do
        mkdir -p "${R}/verso-redesign/${f%/*}"
        echo "added by an update" >"${R}/verso-redesign/${f}"
    done
    mkdir -p "${R}/verso-redesign/sleep" "${R}/verso-redesign/reports"
    echo "picture" >"${R}/verso-redesign/sleep/cat.png"
    echo "report" >"${R}/verso-redesign/reports/report-1.txt"
    kpm_run "${W}/kpm-v2" uninstall.sh || fail "uninstall.sh exited non-zero"
    absent "${R}/verso-redesign/verso-redesign" "${R}/verso-redesign/verso-redesign.sh" "${R}/verso-redesign/installed.json" \
        "${R}/verso-redesign/update" "${R}/verso-redesign/cache" "${R}/verso-redesign/verso-redesign.log" \
        "${R}/verso-redesign/bin" "${R}/verso-redesign/tools" "${R}/verso-redesign/fonts" "${R}/verso-redesign/wordforms" \
        "${R}/verso-redesign/data/cre" "${R}/verso-redesign/dictionaries" "${R}/verso-redesign/licenses" \
        "${R}/extensions/verso-redesign" "${R}/documents/Verso Redesign.sh" "${R}/documents/Verso Redesign.sh.sdr"
    present "${W}/kpm-v2/uninstall.sh" "${R}/verso-redesign/data/settings.json" "${R}/verso-redesign/data/books/b1.json" \
        "${R}/verso-redesign/ssh/authorized_keys" "${R}/verso-redesign/sleep/cat.png" "${R}/verso-redesign/reports/report-1.txt" \
        "${R}/documents/book.epub" "${R}/extensions/other/menu.json"
    [ "$(cat "${R}/verso-redesign/data/settings.json")" = "user settings" ] || fail "settings.json damaged on uninstall"
    [ "$(cat "${R}/verso-redesign/data/books/b1.json")" = "book state" ] || fail "book state damaged on uninstall"
    [ "$(cat "${R}/verso-redesign/ssh/authorized_keys")" = "ssh-ed25519 AAAA" ] || fail "ssh keys damaged on uninstall"

    begin "kpm launch.sh invokes verso.sh cleanly"
    fresh
    # Direct launch (e.g. kpm launch verso from search bar / SSH without SH_Integration).
    (
        cd "${W}/kpm-v1" || exit 1
        VERSO_TEST_DIR="${W}" VERSO_TEST_SCRIPT="${SELF}" VERSO_TEST_SHELL="${SH}" \
            VERSO_STORAGE_ROOT="${R}" VERSO_TMP="${W}/tmp" VERSO_FB="${W}/fb" VERSO_FB_SYSFS="${W}/sysfs" VERSO_LAUNCHER_BIN="${W}/bin" \
            VERSO_LAUNCHER_SHELL="${SH}" VERSO_START_TIMEOUT=2 VERSO_REFUSAL_WAIT=0 \
            ${SH} ./launch.sh </dev/null >/dev/null 2>&1
    ) || fail "launch.sh exited non-zero"
    wait_scriptlet 1 || fail "launch.sh did not finish running verso.sh"
    runs_are "0.1.0"
    grep -q "launched from kpm" "${R}/verso-redesign/verso-redesign.log" || fail "KPM launch not logged"
    ui_restored_once
    # Launch while SH_Integration is active must wait until it unloads.
    : >"${W}/calls"
    : >"${W}/sh-active"
    (
        cd "${W}/kpm-v1" || exit 1
        VERSO_TEST_DIR="${W}" VERSO_TEST_SCRIPT="${SELF}" VERSO_TEST_SHELL="${SH}" \
            VERSO_STORAGE_ROOT="${R}" VERSO_TMP="${W}/tmp" VERSO_FB="${W}/fb" VERSO_FB_SYSFS="${W}/sysfs" VERSO_LAUNCHER_BIN="${W}/bin" \
            VERSO_LAUNCHER_SHELL="${SH}" VERSO_START_TIMEOUT=2 VERSO_REFUSAL_WAIT=0 \
            ${SH} ./launch.sh </dev/null >/dev/null 2>&1
    ) || fail "launch.sh (sh-active) exited non-zero"
    usleep 250000 2>/dev/null || sleep 0.25 2>/dev/null || sleep 1
    [ ! -s "${W}/calls" ] || fail "launch.sh paused Kindle UI before SH_Integration unloaded: $(cat "${W}/calls")"
    rm -f "${W}/sh-active"
    wait_scriptlet 2 || fail "launch.sh (sh-active) did not finish"
    runs_are "0.1.0 0.1.0"
    ui_restored_once
    absent "${W}/tmp/verso-launcher.lock" "${W}/tmp/verso-launcher.pid"
    [ -z "$(ls "${W}/tmp"/verso-launcher* 2>/dev/null)" ] || fail "leftover launcher tmp files: $(ls "${W}/tmp"/verso-launcher*)"
    # Missing verso.sh fails cleanly.
    rm -f "${R}/verso-redesign/verso-redesign.sh"
    if (cd "${W}/kpm-v1" && VERSO_STORAGE_ROOT="${R}" ${SH} ./launch.sh </dev/null >/dev/null 2>&1); then
        fail "launch.sh should fail when verso.sh is missing"
    fi
    rm -rf "${W}/kpm-v1" "${W}/kpm-v2"
fi

begin "a session without an end is noted at the next launch"
fresh
echo powerloss >"${W}/queue-0.1.0"
launch
present "${R}/verso-redesign/running"
launch
grep -q "the last session, started 20.*Z, has no end; the Kindle hasn't restarted since" "${R}/verso-redesign/verso-redesign.log" ||
    fail "a killed launcher isn't noted"
echo powerloss >"${W}/queue-0.1.0"
launch
reboot
launch
grep -q "has no end; the Kindle has restarted since" "${R}/verso-redesign/verso-redesign.log" || fail "a restart isn't noted"
launch
[ "$(grep -c "has no end" "${R}/verso-redesign/verso-redesign.log")" = 2 ] || fail "a session that ended was noted too"

begin "crash report on signal exit"
fresh
echo crash >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
ui_restored_once
grep -q "launcher: env:" "${R}/verso-redesign/verso-redesign.log" || fail "launcher env line missing"
grep -q "Verso ended: crash (SIGSEGV, code 139)" "${R}/verso-redesign/verso-redesign.log" || fail "SIGSEGV not logged by name"
crash_file="$(ls "${R}/verso-redesign/reports"/crash-*.txt 2>/dev/null | head -n 1)"
[ -n "${crash_file}" ] || fail "no crash report created on SIGSEGV"
grep -q "Ended: crash (SIGSEGV, code 139)" "${crash_file}" || fail "crash report missing Ended line"
grep -q "== Device identity ==" "${crash_file}" || fail "crash report missing Device identity section"

begin "zero-output signal crash captures filtered dmesg without ld.so probe"
fresh
printf 'unrelated wifi message\nverso[42]: unhandled fault at 0x0\n' >"${W}/fake-dmesg"
echo silent_crash >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
ui_restored_once
grep -q "launcher: env:.*host libc:" "${R}/verso-redesign/verso-redesign.log" || fail "launcher env missing host libc label"
crash_file="$(ls "${R}/verso-redesign/reports"/crash-*.txt 2>/dev/null | head -n 1)"
[ -n "${crash_file}" ] || fail "no crash report created on silent SIGSEGV"
grep -q "0B logged" "${crash_file}" || fail "expected 0B logged marker"
grep -q "dmesg (filtered):" "${crash_file}" || fail "filtered dmesg missing"
grep -q "unhandled fault at 0x0" "${crash_file}" || fail "dmesg fault line missing"
! grep -q "unrelated wifi message" "${crash_file}" || fail "unrelated dmesg line leaked"
! grep -qE "ld\.so probe|LD_DEBUG" "${R}/verso-redesign/verso-redesign.log" "${crash_file}" || fail "ld.so probe ran unexpectedly"
! grep -q "version-probe" "${W}/calls" || fail "verso --version probe was invoked on crash"

begin "crash report on panic exit"
fresh
echo panic >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
ui_restored_once
grep -q "Verso ended: panic (SIGABRT, code 134)" "${R}/verso-redesign/verso-redesign.log" || fail "panic not classified"
crash_file="$(ls "${R}/verso-redesign/reports"/crash-*.txt 2>/dev/null | head -n 1)"
[ -n "${crash_file}" ] || fail "no crash report created on panic"
grep -q "Ended: panic (SIGABRT, code 134)" "${crash_file}" || fail "panic report missing Ended line"
grep -q "panicked at" "${crash_file}" || fail "panic report missing panic message"

begin "crash report rotation keeps newest 5"
fresh
for i in 1 2 3 4 5 6 7; do
    echo crash >"${W}/queue-0.1.0"
    launch
done
n_reports="$(ls "${R}/verso-redesign/reports"/crash-*.txt 2>/dev/null | wc -l | tr -d ' ')"
[ "${n_reports}" = 5 ] || fail "expected 5 crash reports after 7 crashes, got ${n_reports}"

begin "unsupported screen: problem report, then the Kindle UI"
fresh
echo unsupported >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
ui_restored_once
grep -q "Verso ended: unsupported (code 88)" "${R}/verso-redesign/verso-redesign.log" || fail "unsupported exit not logged"
report_file="$(ls "${R}/verso-redesign/reports"/report-*.txt 2>/dev/null | head -n 1)"
[ -n "${report_file}" ] || fail "no problem report written"
grep -q "isn't supported yet: 32 bpp" "${report_file}" || fail "report lacks Verso's reason"
[ -z "$(ls "${R}/verso-redesign/reports"/crash-*.txt 2>/dev/null)" ] || fail "unsupported exit counted as a crash"

begin "Wi-Fi transfer left on"
fresh
# Port 80 opened twice (a rule piled up), also the way older Kindles take it
# (-m state), and SSH's port 22, which stays.
open80="VRD_IN -p tcp --dport 80 -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT"
printf '%s\n' "${open80}" "VRD_OUT -p tcp --sport 80 -m conntrack --ctstate ESTABLISHED -j ACCEPT" "${open80}" \
    "VRD_IN -p tcp --dport 80 -m state --state NEW,ESTABLISHED -j ACCEPT" \
    "VRD_OUT -p tcp --sport 80 -m state --state ESTABLISHED -j ACCEPT" \
    "INPUT -p tcp --dport 22 -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT" \
    "INPUT -p tcp --dport 80 -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT" >"${W}/rules"
: >"${W}/tmp/verso-transfer-firewall"
echo crash >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
ui_restored_once
absent "${W}/tmp/verso-transfer-firewall"
! grep -q 'preventScreenSaver' "${W}/calls" || fail "touched keep-awake"
[ "$(cat "${W}/rules")" = "INPUT -p tcp --dport 22 -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT
INPUT -p tcp --dport 80 -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT" ] ||
    fail "firewall rules left: $(cat "${W}/rules")"

begin "Automatic Wi-Fi: a crash restores the launch state"
fresh
echo "1 1" >"${W}/wifi-launch-state"
echo crash >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
ui_restored_once
absent "${W}/tmp/verso-wifi-restore"
[ "$(grep -E 'wirelessEnable|wifid' "${W}/calls" | tr '\n' '|')" = \
    "lipc-set-prop -i com.lab126.cmd wirelessEnable 1|lipc-set-prop -i com.lab126.wifid enable 1|" ] ||
    fail "Wi-Fi not restored in order: $(cat "${W}/calls")"
grep -q "restored Wi-Fi to its launch state" "${R}/verso-redesign/verso-redesign.log" || fail "restore not logged"

begin "Automatic Wi-Fi: going back to airplane mode keeps Bluetooth on"
fresh
echo "0 0" >"${W}/wifi-launch-state"
echo 1 >"${W}/prop-wirelessEnable"
# On before the switch, still on just after it, then taken down.
printf '1\n1\n0\n' >"${W}/prop-BTstate"
launch
runs_are "0.1.0"
[ "$(grep -E 'wirelessEnable|wifid|BTenable' "${W}/calls" | tr '\n' '|')" = \
    "lipc-set-prop -i com.lab126.wifid enable 0|lipc-set-prop -i com.lab126.cmd wirelessEnable 0|lipc-set-prop com.lab126.btfd BTenable 1:1|" ] ||
    fail "Bluetooth not brought back: $(cat "${W}/calls")"
[ "$(cat "${W}/prop-BTstate")" = 0 ] || fail "didn't wait for Bluetooth to go down"

begin "Automatic Wi-Fi: a running SSH server keeps Wi-Fi on"
fresh
echo "0 0" >"${W}/wifi-launch-state"
: >"${W}/ssh-running"
launch
runs_are "0.1.0"
absent "${W}/tmp/verso-wifi-restore"
! grep -qE 'wirelessEnable|wifid' "${W}/calls" || fail "Wi-Fi switched: $(cat "${W}/calls")"
grep -q "an SSH server is running; leaving Wi-Fi" "${R}/verso-redesign/verso-redesign.log" || fail "kept Wi-Fi not logged"

begin "Automatic Wi-Fi: with SSH running, Wi-Fi is still turned back on"
fresh
echo "1 1" >"${W}/wifi-launch-state"
: >"${W}/ssh-running"
launch
runs_are "0.1.0"
grep -q "restored Wi-Fi to its launch state" "${R}/verso-redesign/verso-redesign.log" || fail "not restored"

begin "Automatic Wi-Fi: no marker, no change"
fresh
launch
runs_are "0.1.0"
! grep -qE 'wirelessEnable|wifid' "${W}/calls" || fail "Wi-Fi switched: $(cat "${W}/calls")"

begin "Automatic Wi-Fi: a killed launcher's marker is restored before Verso runs"
fresh
echo "0 1" >"${W}/tmp/verso-wifi-restore"
launch
runs_are "0.1.0"
[ "$(grep -E 'wirelessEnable|wifid' "${W}/calls" | tr '\n' '|')" = \
    "lipc-set-prop -i com.lab126.wifid enable 1|lipc-set-prop -i com.lab126.cmd wirelessEnable 0|" ] ||
    fail "Wi-Fi not restored in order: $(cat "${W}/calls")"
restored="$(grep -n 'restored Wi-Fi' "${R}/verso-redesign/verso-redesign.log" | head -n 1 | cut -d: -f1)"
started="$(grep -n 'starting Verso' "${R}/verso-redesign/verso-redesign.log" | head -n 1 | cut -d: -f1)"
[ -n "${restored}" ] && [ "${restored}" -lt "${started}" ] || fail "not restored before Verso started"

begin "driver night mode left on"
fresh
echo 1 >"${W}/tmp/verso-fb-grayscale"
echo crash >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
ui_restored_once
absent "${W}/tmp/verso-fb-grayscale"
grep -q '^restore-fb-grayscale 1$' "${W}/calls" || fail "grayscale not restored: $(cat "${W}/calls")"
restore_line="$(grep -n '^restore-fb-grayscale 1$' "${W}/calls" | head -n 1 | cut -d: -f1)"
cont_line="$(grep -n '^killall -CONT awesome$' "${W}/calls" | head -n 1 | cut -d: -f1)"
[ "${restore_line}" -lt "${cont_line}" ] || fail "grayscale restored after awesome resumed"

begin "framebuffer rotation left turned"
fresh
echo 0 >"${W}/tmp/verso-fb-rotate"
echo crash >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
ui_restored_once
absent "${W}/tmp/verso-fb-rotate"
grep -q '^restore-fb-rotate 0$' "${W}/calls" || fail "rotation not restored: $(cat "${W}/calls")"
restore_line="$(grep -n '^restore-fb-rotate 0$' "${W}/calls" | head -n 1 | cut -d: -f1)"
cont_line="$(grep -n '^killall -CONT awesome$' "${W}/calls" | head -n 1 | cut -d: -f1)"
[ "${restore_line}" -lt "${cont_line}" ] || fail "rotation restored after awesome resumed"

begin "update"
fresh
echo stage >"${W}/queue-0.1.0"
launch
runs_are "0.1.0 0.2.0"
installed_is 2
previous_is_v1
no_update_state
absent "${U}/rollback.json"
ui_restored_once
grep -q "installed Verso 0.2.0" "${R}/verso-redesign/verso-redesign.log" || fail "no 'installed' line in the log"
grep -q "launcher version 2" "${R}/verso-redesign/verso-redesign.log" && fail "the new launcher ran in the same session"
# The next start must still use the same trusted bootstrap.
: >"${W}/runs"
launch
runs_are "0.2.0"
cmp "${W}/launcher-1.sh" "${R}/verso-redesign/verso-redesign.sh" || fail "trusted launcher replaced on restart"
installed_is 2
previous_is_v1

begin "staged update left over"
fresh
stage_v2
launch
runs_are "0.2.0"
installed_is 2
no_update_state

begin "a staged update with a file missing isn't installed"
# A power loss after staging lost a file whose folder wasn't synced.
fresh
stage_v2
rm "${U}/staged/crengine-data/hyph"
launch
runs_are ""
installed_is 1
present "$U/staged/staged.json" "$U/staged/plan.txt"
absent "${U}/previous"
grep -q "the staged update is missing" "${R}/verso-redesign/verso-redesign.log" || fail "no 'missing' line in the log"

begin "an update that can't go on trial is undone"
fresh
echo stage >"${W}/queue-0.1.0"
mkdir -p "${U}/trial.tmp" # writing the trial fails
launch
runs_are "0.1.0 0.1.0"
installed_is 1
no_update_state
absent "${U}/previous" "${U}/trial.tmp"
rollback_says '"reason":"install"' '"from":"0.2.0"'

begin "stale launcher lock and PID file"
# A killed launcher's PID, now some other process's, and a recovery folder
# left by a launcher killed while it cleaned up.
fresh
sleep 30 &
other=$!
echo "${other}" >"${W}/tmp/verso-launcher.lock"
echo "${other}" >"${W}/tmp/verso-launcher.pid"
mkdir "${W}/tmp/verso-launcher.lock.recovery"
touch -t 202001010000 "${W}/tmp/verso-launcher.lock.recovery"
launch
kill "${other}" 2>/dev/null
wait "${other}" 2>/dev/null
runs_are "0.1.0"
absent "${W}/tmp/verso-launcher.lock" "${W}/tmp/verso-launcher.lock.recovery" "${W}/tmp/verso-launcher.pid"

begin "crash before the marker"
fresh
echo stage >"${W}/queue-0.1.0"
echo crash >"${W}/default-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.1.0"
installed_is 1
no_update_state
absent "${U}/previous"
rollback_says '"from":"0.2.0"' '"to":"0.1.0"' '"reason":"exit"' '"status":139' 'fake Verso 0.2.0 running'
ui_restored_once

begin "rollback never adds an absent scriptlet"
fresh
rm -f "${R}/documents/Verso Redesign.sh"
echo stage >"${W}/queue-0.1.0"
echo crash >"${W}/default-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.1.0"
absent "${R}/documents/Verso Redesign.sh" "${U}/previous"
no_update_state
rollback_says '"from":"0.2.0"' '"to":"0.1.0"' '"reason":"exit"'
[ "$(cat "${R}/verso-redesign/installed.json")" = "installed 0.1.0" ] || fail "installed.json wasn't restored"
present "${R}/documents/book.epub"

begin "panic"
fresh
echo stage >"${W}/queue-0.1.0"
echo panic >"${W}/default-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.1.0"
installed_is 1
rollback_says '"status":134' "panicked at crates/verso/src/main.rs:12:5:" '\"None\" value \\ here'

begin "error exit"
fresh
echo stage >"${W}/queue-0.1.0"
echo fail >"${W}/default-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.1.0"
installed_is 1
rollback_says '"status":3' 'opening the framebuffer'

begin "hang"
fresh
echo stage >"${W}/queue-0.1.0"
echo hang >"${W}/default-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.1.0"
installed_is 1
no_update_state
rollback_says '"reason":"hang"'
ui_restored_once

begin "power loss twice on trial"
fresh
echo stage >"${W}/queue-0.1.0"
echo powerloss >"${W}/default-0.2.0"
launch
reboot
[ "$(cat "${U}/trial" 2>/dev/null)" = 1 ] || fail "first attempt not counted"
launch
reboot
[ "$(cat "${U}/trial" 2>/dev/null)" = 2 ] || fail "second attempt not counted"
launch
runs_are "0.1.0 0.2.0 0.2.0 0.1.0"
installed_is 1
no_update_state
rollback_says '"reason":"interrupted"' '"from":"0.2.0"'

begin "power loss once on trial"
fresh
echo stage >"${W}/queue-0.1.0"
echo powerloss >"${W}/queue-0.2.0"
launch
reboot
launch
runs_are "0.1.0 0.2.0 0.2.0"
installed_is 2
no_update_state
previous_is_v1

begin "go back"
fresh
echo stage >"${W}/queue-0.1.0"
echo goback >"${W}/queue-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.1.0"
installed_is 1
no_update_state
absent "${U}/previous"
rollback_says '"reason":"requested"' '"from":"0.2.0"' '"to":"0.1.0"'
ui_restored_once
# Nothing left to go back to: Verso exits and the Kindle UI comes back.
: >"${W}/runs"
: >"${W}/calls"
echo goback >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
installed_is 1
ui_restored_once

begin "restart to apply"
fresh
printf 'restart\nrestart\n' >"${W}/queue-0.1.0"
launch
runs_are "0.1.0 0.1.0 0.1.0"
installed_is 1
no_update_state
ui_restored_once
[ "$(tr '\n' ' ' <"${W}/protocol")" = "4 4 " ] || fail "protocol told: $(cat "${W}/protocol")"
grep -q "restarting Verso" "${R}/verso-redesign/verso-redesign.log" || fail "no 'restarting' line in the log"

begin "passcode: the Kindle's PIN dialog, then Verso again"
fresh
for _ in 1 2 3 4 5 6 7 8; do echo passcode; done >"${W}/queue-0.1.0"
echo 1 >"${W}/tmp/verso-fb-rotate"
launch
# Not counted as restarts: an unlock each.
runs_are "0.1.0 0.1.0 0.1.0 0.1.0 0.1.0 0.1.0 0.1.0 0.1.0 0.1.0"
[ "$(grep -c 'appmgrd start' "${W}/calls")" = 1 ] || fail "Home started on a passcode handover"
[ "$(grep -c 'killall -STOP awesome' "${W}/calls")" = 9 ] || fail "the Kindle UI wasn't paused again after each unlock"
[ "$(grep -c 'killall -CONT awesome' "${W}/calls")" = 9 ] || fail "the Kindle UI didn't draw for each PIN dialog"
[ "$(grep -c 'disableEnablePillow enable' "${W}/calls")" = 9 ] || fail "pillow wasn't enabled for each PIN dialog"
grep -q '^restore-fb-rotate 1$' "${W}/calls" || fail "the PIN dialog came up on a turned framebuffer"
wait_line="$(grep -n '^lipc-wait-event' "${W}/calls" | head -n 1 | cut -d: -f1)"
cont_line="$(grep -n '^killall -CONT awesome$' "${W}/calls" | head -n 1 | cut -d: -f1)"
[ "${wait_line}" -lt "${cont_line}" ] || fail "listened for the unlock only after the PIN dialog could show"
grep -q "passcode: unlocked; starting Verso again" "${R}/verso-redesign/verso-redesign.log" || fail "no unlock line in the log"
grep -q "Verso ended: bye (code 89)" "${R}/verso-redesign/verso-redesign.log" || fail "a passcode exit not logged as bye"
[ "$(cat "${W}/fb")" = abcdefghijkl ] || fail "screen not restored as saved: $(cat "${W}/fb")"
absent "${W}/tmp/verso-reopen"

begin "passcode: no unlock, the Kindle UI stays"
fresh
echo passcode >"${W}/queue-0.1.0"
: >"${W}/no-unlock"
launch
runs_are "0.1.0"
ui_restored_once
grep -q "lost track of the unlock (code 255)" "${R}/verso-redesign/verso-redesign.log" || fail "no line about the missing unlock"
absent "${W}/tmp/verso-reopen"

begin "passcode: unlock on a Kindle without JunoStatusBarDriver"
fresh
echo passcode >"${W}/queue-0.1.0"
: >"${W}/no-status-bar"
launch
runs_are "0.1.0 0.1.0"
[ "$(grep -c 'appmgrd start' "${W}/calls")" = 1 ] || fail "Home started on a passcode handover"
[ "$(grep -c 'killall -STOP awesome' "${W}/calls")" = 2 ] || fail "the Kindle UI wasn't paused again after unlock"
[ "$(grep -c 'killall -CONT awesome' "${W}/calls")" = 2 ] || fail "the Kindle UI didn't draw for the PIN dialog"
grep -q 'killall -CONT volumd' "${W}/calls" || fail "volumd wasn't resumed"
grep -q "passcode: unlocked; starting Verso again" "${R}/verso-redesign/verso-redesign.log" || fail "no unlock line without status bar"

begin "passcode: SIGTERM while waiting for unlock cleans up"
fresh
echo passcode >"${W}/queue-0.1.0"
: >"${W}/block-unlock"
: >"${W}/tmp/verso-reopen"
launch &
launch_pid=$!
i=0
while [ ! -f "${W}/waiting" ] && [ "${i}" -lt 50 ]; do
    usleep 100000 2>/dev/null || sleep 0.1 2>/dev/null || sleep 1
    i=$((i + 1))
done
[ -f "${W}/waiting" ] || fail "never reached lipc-wait-event"
term_pid="$(cat "${W}/tmp/verso-launcher.pid" 2>/dev/null)"
[ -n "${term_pid}" ] || fail "no launcher pid while waiting"
kill -TERM "${term_pid}"
wait "${launch_pid}" 2>/dev/null || true
absent "${W}/tmp/verso-reopen" "${W}/tmp/verso-launcher.pid" "${W}/tmp/verso-launcher.lock"
ui_restored_once

begin "restart doesn't loop"
fresh
echo restart >"${W}/default-0.1.0"
launch
runs_are "0.1.0 0.1.0 0.1.0 0.1.0 0.1.0 0.1.0 0.1.0 0.1.0"
installed_is 1
ui_restored_once

begin "restart after an update"
fresh
echo stage >"${W}/queue-0.1.0"
echo restart >"${W}/queue-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.2.0"
installed_is 2
no_update_state
previous_is_v1
absent "${U}/rollback.json"
ui_restored_once

# Version 1's files apart from installed.json and the given paths.
others_are_v1() {
    snapshot "${R}" | grep -v -e ' ./verso-redesign/installed.json$' "$@" >"${W}/got.snap"
    grep -v -e ' ./verso-redesign/installed.json$' "$@" "${W}/expect-1.snap" >"${W}/want.snap"
    cmp -s "${W}/want.snap" "${W}/got.snap" || {
        fail "other files changed:"
        diff "${W}/want.snap" "${W}/got.snap" | sed 's/^/    /' | head -n 20
    }
}

begin "module install keeps the version"
fresh
echo stage-module >"${W}/queue-0.1.0"
launch
runs_are "0.1.0 0.1.0"
no_update_state
absent "${U}/rollback.json"
[ "$(cat "${R}/verso-redesign/fonts/serif/S.ttf" 2>/dev/null)" = S1 ] || fail "the module's file isn't installed"
[ "$(cat "${R}/verso-redesign/installed.json")" = "installed 0.1.0 with serif" ] || fail "installed.json wasn't switched"
others_are_v1 -e ' ./verso-redesign/fonts/serif/S.ttf$'
grep -q "installed Verso 0.1.0" "${R}/verso-redesign/verso-redesign.log" || fail "no 'installed' line in the log"
ui_restored_once

begin "module removal keeps the version"
fresh
echo stage-removal >"${W}/queue-0.1.0"
launch
runs_are "0.1.0 0.1.0"
no_update_state
absent "${U}/rollback.json" "${R}/verso-redesign/fonts/B.ttf"
[ "$(cat "${U}/previous/files/verso-redesign/fonts/B.ttf" 2>/dev/null)" = B1 ] || fail "the removed file isn't kept in previous/"
[ "$(cat "${R}/verso-redesign/installed.json")" = "installed 0.1.0 without B" ] || fail "installed.json wasn't switched"
others_are_v1 -e ' ./verso-redesign/fonts/B.ttf$'

for kind in module removal; do
    begin "a ${kind} that doesn't start is undone"
    fresh
    printf 'stage-%s\ncrash\n' "${kind}" >"${W}/queue-0.1.0"
    launch
    runs_are "0.1.0 0.1.0 0.1.0"
    installed_is 1
    no_update_state
    absent "${U}/previous"
    rollback_says '"from":"0.1.0"' '"to":"0.1.0"' '"reason":"exit"' '"status":139'
    ui_restored_once
done

begin "update code with nothing staged"
fresh
echo update >"${W}/queue-0.1.0"
launch
runs_are "0.1.0"
installed_is 1
ui_restored_once

begin "unreadable plan is retained and refused"
fresh
stage_v2
printf 'verso-plan\t9\n' >"${U}/staged/plan.txt"
launch
runs_are ""
installed_is 1
present "${U}/staged"

begin "hand install clears old update state"
fresh
stage_v2
mkdir -p "${U}/previous" "${U}/download"
printf 'verso-plan\t1\nidentity\tverso-redesign\nversion\t0.1.0\nfrom\t0.0.9\ninstall\tverso-redesign/update/staged/installed.json\tverso-redesign/installed.json\n' >"${U}/previous/plan.txt"
printf '2\n' >"${U}/trial"
printf '{"format":1,"from":"0.2.0","to":"0.1.0","reason":"hang","status":null,"time":0,"log":[]}\n' >"${U}/rollback.json"
: >"${U}/journal-install"
: >"${U}/hand-install"
launch
runs_are "0.1.0"
installed_is 1
no_update_state
absent "${U}/previous" "${U}/download" "${U}/rollback.json" "${U}/hand-install"
ui_restored_once

if [ "$(id -u)" != 0 ]; then
    begin "install fails halfway"
    fresh
    echo stage >"${W}/queue-0.1.0"
    chmod 555 "${R}/verso-redesign/fonts"
    launch
    chmod 755 "${R}/verso-redesign/fonts"
    runs_are "0.1.0 0.1.0"
    installed_is 1
    no_update_state
    absent "${U}/previous"
    rollback_says '"reason":"install"' '"from":"0.2.0"'

    begin "install fails before replacing directory with file"
    fresh
    echo stage >"${W}/queue-0.1.0"
    chmod 555 "${R}/verso-redesign/cre"
    launch
    chmod 755 "${R}/verso-redesign/cre"
    runs_are "0.1.0 0.1.0"
    installed_is 1
    no_update_state
    absent "${U}/previous"
    rollback_says '"reason":"install"' '"from":"0.2.0"'

    begin "going back fails: Verso doesn't start until it can"
    fresh
    echo stage >"${W}/queue-0.1.0"
    launch
    installed_is 2
    : >"${W}/runs"
    : >"${W}/calls"
    : >"${U}/journal-rollback" # going back was under way
    chmod 555 "${R}/verso-redesign/fonts"
    launch
    runs_are ""
    present "${U}/journal-rollback"
    grep -q "^eips_v2 text --scale 5 -x 60 -y 160 Verso could not finish$" "${W}/calls" || fail "the screen didn't say why"
    ls "${R}/verso-redesign/reports/"*report* >/dev/null 2>&1 || fail "no problem report"
    ui_restored_once
    chmod 755 "${R}/verso-redesign/fonts"
    : >"${W}/calls"
    launch
    runs_are "0.1.0"
    installed_is 1
    no_update_state
    absent "${U}/previous"
    grep -q "^eips" "${W}/calls" && fail "the message came up again"
else
    echo "    (skipping permission failure cases: root ignores folder permissions)"
fi

begin "fscrypt EPERM across documents/: update, crash rollback and go back"
# Kernel 4.9 rejects rename(2) across encrypted documents/ and unencrypted verso-redesign/ with EPERM.
fresh
: >"${W}/deny-docs-rename"
echo stage >"${W}/queue-0.1.0"
launch
runs_are "0.1.0 0.2.0"
installed_is 2
previous_is_v1
no_update_state
! grep -q "Operation not permitted" "${R}/verso-redesign/verso-redesign.log" || fail "cross-docs rename failed on update"
absent "${R}/documents/.Verso Redesign.sh.tmp"

fresh
: >"${W}/deny-docs-rename"
echo stage >"${W}/queue-0.1.0"
echo crash >"${W}/default-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.1.0"
installed_is 1
no_update_state
absent "${U}/previous" "${R}/documents/.Verso Redesign.sh.tmp"
! grep -q "Operation not permitted" "${R}/verso-redesign/verso-redesign.log" || fail "cross-docs rename failed on crash rollback"

fresh
: >"${W}/deny-docs-rename"
echo stage >"${W}/queue-0.1.0"
echo goback >"${W}/queue-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.1.0"
installed_is 1
no_update_state
absent "${U}/previous" "${R}/documents/.Verso Redesign.sh.tmp"
! grep -q "Operation not permitted" "${R}/verso-redesign/verso-redesign.log" || fail "cross-docs rename failed on go back"

fresh
: >"${W}/deny-docs-rename"
rm -f "${R}/documents/Verso Redesign.sh"
echo stage >"${W}/queue-0.1.0"
echo crash >"${W}/default-0.2.0"
launch
runs_are "0.1.0 0.2.0 0.1.0"
absent "${R}/documents/Verso Redesign.sh" "${R}/documents/.Verso Redesign.sh.tmp" "${U}/previous"
no_update_state
! grep -q "Operation not permitted" "${R}/verso-redesign/verso-redesign.log" || fail "cross-docs rename failed on first-time scriptlet rollback"

# Power loss before every step of a job, then a normal start: the job is
# finished (or undone) and nothing is lost.
sweep_step() {
    name="$1"
    setup="$2"
    verify="$3"
    n="$4"
    total="$5"
    begin "power loss: ${name}, before step ${n} of ${total}"
    fresh
    ${setup}
    COUNT_STEPS=1 launch "${n}"
    # KUAL and the library scriptlet can always start the launcher, which finishes the job.
    present "${R}/verso-redesign/verso-redesign.sh" "${R}/extensions/verso-redesign/menu.json" "${R}/documents/Verso Redesign.sh"
    reboot
    launch
    ${verify}
}

sweep() {
    name="$1"
    setup="$2"
    verify="$3"
    case "${name}" in *"${SWEEP:-}"*) ;; *) return ;; esac
    fresh
    ${setup}
    COUNT_STEPS=1 launch
    total="$(cat "${W}/steps")"
    if [ "${total:-0}" -lt 5 ]; then
        begin "power loss: ${name}"
        fail "only ${total:-0} launcher steps were counted; can this shell's mv be wrapped?"
        return
    fi
    if [ "${JOBS}" -le 1 ]; then
        n="${STEP_FROM:-1}"
        while [ "${n}" -le "$((total + 1))" ]; do
            sweep_step "${name}" "${setup}" "${verify}" "${n}" "${total}"
            n=$((n + STEP_EVERY))
        done
    else
        w_parent="${W}"
        pids=""
        j=0
        while [ "${j}" -lt "${JOBS}" ]; do
            (
                W="${w_parent}/w-${j}"
                R="${W}/root"
                U="${R}/verso-redesign/update"
                mkdir -p "${W}"
                cp "${w_parent}/launcher-1.sh" "${w_parent}/launcher-2.sh" \
                    "${w_parent}/expect-1.snap" "${w_parent}/expect-2.snap" \
                    "${w_parent}/expect-prev.snap" "${W}/"
                make_bin
                CASES=0
                FAILED=0
                n=$((1 + j * STEP_EVERY))
                stride=$((JOBS * STEP_EVERY))
                while [ "${n}" -le "$((total + 1))" ]; do
                    sweep_step "${name}" "${setup}" "${verify}" "${n}" "${total}"
                    n=$((n + stride))
                done
                printf '%s %s\n' "${CASES}" "${FAILED}" >"${w_parent}/res-${j}"
            ) >"${w_parent}/out-${j}" 2>&1 &
            pids="${pids} $!"
            j=$((j + 1))
        done
        for p in ${pids}; do
            wait "${p}"
        done
        j=0
        while [ "${j}" -lt "${JOBS}" ]; do
            [ -s "${w_parent}/out-${j}" ] && cat "${w_parent}/out-${j}"
            if read -r c f <"${w_parent}/res-${j}" 2>/dev/null; then
                CASES=$((CASES + c))
                FAILED=$((FAILED + f))
            else
                fail "worker ${j} exited without reporting results"
            fi
            j=$((j + 1))
        done
        rm -rf "${w_parent}"/w-* "${w_parent}"/res-* "${w_parent}"/out-*
    fi
    echo "    ${name}: ${total} steps"
}

setup_update() {
    echo stage >"${W}/queue-0.1.0"
}
verify_update() {
    installed_is 2
    no_update_state
    previous_is_v1
    tail -n 1 "${W}/runs" | grep -qx "0.2.0" || fail "0.2.0 didn't run last: $(tr '\n' ' ' <"${W}/runs")"
}
sweep "install" setup_update verify_update

setup_crash() {
    setup_update
    echo crash >"${W}/default-0.2.0"
}
verify_crash() {
    installed_is 1
    no_update_state
    absent "${U}/previous"
    rollback_says '"from":"0.2.0"' '"to":"0.1.0"'
    tail -n 1 "${W}/runs" | grep -qx "0.1.0" || fail "0.1.0 didn't run last: $(tr '\n' ' ' <"${W}/runs")"
}
sweep "rollback after a crash" setup_crash verify_crash

setup_go_back() {
    setup_update
    echo goback >"${W}/default-0.2.0"
}
verify_go_back() {
    installed_is 1
    no_update_state
    absent "${U}/previous"
    rollback_says '"from":"0.2.0"'
}
sweep "go back" setup_go_back verify_go_back

# --- Kobo ----------------------------------------------------------------------
#
# The Kobo launcher on a pretend Kobo: storage in onboard/ (components in
# onboard/.adds), the firmware's files under sys/ (VERSO_SYSROOT), and fake
# Kobo commands in kbin/. Nickel runs while the nickel-running flag exists;
# killall clears it. Only when this script assembled the launchers.

# The fake Kobo commands, with make_bin's counting file tools.
make_kobo_bin() {
    KB="${W}/kbin"
    rm -rf "${KB}"
    mkdir -p "${KB}"
    for c in mv rm cp mkdir sync iptables; do
        cp "${W}/bin/${c}" "${KB}/${c}"
    done
    # Kobo resets PATH too; its fake app needs the same GNU semantics.
    if [ "$(uname -s)" = Darwin ]; then
        for c in stat sed; do
            ln -s "$(command -v "g${c}")" "${KB}/${c}"
        done
    fi
    cat >"${KB}/pidof" <<'EOF'
#!/bin/sh
case "$1" in
    nickel) [ -f "${VERSO_TEST_DIR}/nickel-running" ] && echo 1234 && exit 0 ;;
    udevd) echo 1300 && exit 0 ;;
    verso-redesign) [ -f "${VERSO_TEST_DIR}/verso-running" ] && echo 4444 && exit 0 ;;
esac
exit 1
EOF
    cat >"${KB}/killall" <<'EOF'
#!/bin/sh
echo "killall $*" >>"${VERSO_TEST_DIR}/calls"
for a in "$@"; do
    [ "${a}" = nickel ] && [ ! -f "${VERSO_TEST_DIR}/nickel-ignores-term" ] && rm -f "${VERSO_TEST_DIR}/nickel-running"
done
exit 0
EOF
    for c in rmmod umount udevadm reboot mkfifo animator.sh; do
        printf '#!/bin/sh\necho "%s $*" >>"${VERSO_TEST_DIR}/calls"\n' "${c}" >"${KB}/${c}"
    done
    printf '#!/bin/sh\nexit 0\n' >"${KB}/usleep"
    printf '#!/bin/sh\nexit 1\n' >"${KB}/ntx_hwconfig"
    chmod 755 "${KB}"/*
}

# A fresh pretend Kobo on firmware line $1 (4, 5 or 6) with Nickel running
# and version 1 installed.
kobo_fresh() {
    fresh
    rm -rf "${W}/sys" "${W}/onboard/.kobo" "${W}/env" "${W}/nickel-running" "${W}/nickel-ignores-term"
    S="${W}/sys"
    mkdir -p "${S}/proc/1234" "${S}/proc/1300" "${S}/etc/init.d" "${S}/etc/images" "${S}/usr/local/Kobo" \
        "${W}/onboard/.kobo/Kobo"
    printf 'WIFI_MODULE=sdio_wifi_pwr\000LANG=de_DE.UTF-8\000INTERFACE=eth0\000HOME=/\000' >"${S}/proc/1234/environ"
    printf 'PRODUCT=nova\000PLATFORM=mx6sll-ntx\000' >"${S}/proc/1300/environ"
    printf 'sdio_wifi_pwr 16384 0 - Live 0x0\nsdio_bt_pwr 16384 0 - Live 0x0\n' >"${S}/proc/modules"
    # rc.local mentions pulseaudio, as FW 5's does.
    for f in usr/local/Kobo/hindenburg usr/local/Kobo/nickel etc/init.d/z-nickel-hardware-status etc/rc.local; do
        printf '#!/bin/sh\n# pulseaudio\necho "%s $*" >>"${VERSO_TEST_DIR}/calls"\n' "${f##*/}" >"${S}/${f}"
        chmod 755 "${S}/${f}"
    done
    [ "$1" -ge 5 ] && : >"${S}/etc/init.d/display-init.sh"
    [ "$1" = 4 ] && rm -f "${S}/etc/init.d/z-nickel-hardware-status"
    if [ "$1" = 6 ]; then
        mkdir -p "${S}/run/kobo/udev"
        : >"${S}/run/kobo/udev/fifo"
    fi
    : >"${S}/etc/images/nova-on-1.raw.gz"
    printf '[PowerOptions]\nAutoOffMinutes=60\n\n[FeatureSettings]\nFullBookPageRefresh=6\n' >"${W}/onboard/.kobo/Kobo/Kobo eReader.conf"
    echo 32 >"${W}/sysfs/bits_per_pixel"
    echo 3 >"${W}/sysfs/rotate"
    mkdir -p "${R}/verso-redesign/tools"
    printf '#!/bin/sh\necho "wifi-off ${WIFI_MODULE}" >>"${VERSO_TEST_DIR}/calls"\n' >"${R}/verso-redesign/tools/wifi-off.sh"
    : >"${W}/nickel-running"
}

# Runs the installed Kobo launcher like NickelMenu does.
kobo_launch() {
    (
        VERSO_TEST_KOBO=1 VERSO_TEST_DIR="${W}" VERSO_TEST_SCRIPT="${SELF}" VERSO_TEST_SHELL="${SH}" \
            VERSO_STORAGE_ROOT="${W}/onboard" VERSO_SYSROOT="${W}/sys" VERSO_TMP="${W}/tmp" \
            VERSO_FB_SYSFS="${W}/sysfs" VERSO_LAUNCHER_BIN="${W}/kbin" VERSO_LAUNCHER_SHELL="${SH}" \
            VERSO_START_TIMEOUT=2 VERSO_REFUSAL_WAIT=0 VERSO_BOOT_ID="${W}/boot-id" \
            setsid ${SH} "${R}/verso-redesign/verso-redesign.sh" nickelmenu </dev/null >/dev/null 2>&1 &
        wait $!
    ) 2>/dev/null
}

# Waits up to 5 s for a call the launcher started in the background.
wait_call() {
    n=0
    while ! grep -q -- "$1" "${W}/calls"; do
        [ "${n}" -ge 50 ] && return 1
        sleep 0.1
        n=$((n + 1))
    done
}

called() {
    grep -q -- "$1" "${W}/calls" || fail "no call matching '$1' in: $(tr '\n' ';' <"${W}/calls")"
}

not_called() {
    ! grep -q -- "$1" "${W}/calls" || fail "unexpected call matching '$1'"
}

logged() {
    grep -qF -- "$1" "${R}/verso-redesign/verso-redesign.log" || fail "the log lacks '$1'"
}

# Nickel was stopped (Bluetooth first), Verso got Nickel's environment, and
# Wi-Fi was turned off before Nickel came back.
nickel_stopped() {
    called '^rmmod sdio_bt_pwr'
    called '^killall -q -TERM nickel hindenburg'
    for v in LANG=de_DE.UTF-8 WIFI_MODULE=sdio_wifi_pwr INTERFACE=eth0 PRODUCT=nova PLATFORM=mx6sll-ntx; do
        grep -qx "${v}" "${W}/env" 2>/dev/null || fail "Verso didn't get ${v}"
    done
    called '^wifi-off sdio_wifi_pwr'
}

# FW 4: Nickel, hindenburg and udev's replay, with a new hardware FIFO.
nickel_started_fw4() {
    wait_call '^nickel -platform kobo -skipFontLoad' || fail "Nickel wasn't started"
    wait_call '^hindenburg' || fail "hindenburg wasn't started"
    wait_call '^udevadm trigger' || fail "udev wasn't replayed"
    called "^mkfifo ${W}/tmp/nickel-hardware-status"
    n="$(grep -c '^nickel ' "${W}/calls")"
    [ "${n}" = 1 ] || fail "Nickel started ${n} times"
}

if [ -n "${KOBO_LAUNCHER:-}" ]; then
    R="${W}/onboard/.adds"
    U="${R}/verso-redesign/update"
    conf="${W}/onboard/.kobo/Kobo/Kobo eReader.conf"
    exclude='ExcludeSyncFolders=(\\.(?!kobo|adobe).+|([^.][^/]*/)+\\..+)'
    fixture_launcher "$KOBO_LAUNCHER" Kobo
    sed '/^trap restore EXIT$/a\
log "launcher version 2"' "${KOBO_LAUNCHER}" >"${W}/launcher-2.sh"
    grep -q 'launcher version 2' "${W}/launcher-2.sh" || {
        echo "couldn't make the second Kobo launcher" >&2
        exit 1
    }
    make_kobo_bin
    kobo_fresh 4
    snapshot "${R}" >"${W}/expect-1.snap"

    begin "kobo: firmware 4"
    kobo_fresh 4
    kobo_launch
    runs_are "0.1.0"
    nickel_stopped
    not_called 'pulseaudio'
    nickel_started_fw4
    not_called '^reboot'
    logged "firmware 4.x, product nova, platform mx6sll-ntx"
    logged "launched from nickelmenu"
    installed_is 1
    no_update_state

    begin "kobo: firmware 5"
    kobo_fresh 5
    kobo_launch
    runs_are "0.1.0"
    nickel_stopped
    called '^killall -q -TERM nickel .* pulseaudio speech-dispatcher$'
    wait_call '^rc.local' || fail "rc.local wasn't run"
    wait_call "^animator.sh ${W}/sys/etc/images/nova-on-1.raw.gz" || fail "the boot animation wasn't shown"
    called '^z-nickel-hardware-status'
    called '^killall -q pulseaudio$'
    not_called '^nickel '
    not_called '^mkfifo'
    not_called '^reboot'

    # rc.local's shebang has -e: a failing line (its "killall animator.sh"
    # without an animation) mustn't keep Nickel from starting.
    begin "kobo: firmware 5, rc.local with a failing line"
    kobo_fresh 5
    printf '#!/bin/sh -e\necho "rc.local" >>"${VERSO_TEST_DIR}/calls"\nfalse\necho "rc.local-went-on" >>"${VERSO_TEST_DIR}/calls"\n' >"${S}/etc/rc.local"
    kobo_launch
    wait_call '^rc.local-went-on' || fail "a failing line stopped rc.local"

    # Tolino's 5.12: hwdetect and utils.sh without get_product_name, nothing
    # in udev's environment; hwdetect.sh knows the product and the SoC.
    begin "kobo: Tolino 5.12 product and platform"
    kobo_fresh 5
    : >"${S}/proc/1300/environ"
    mkdir -p "${S}/usr/bin" "${S}/usr/libexec/platform"
    : >"${S}/usr/bin/hwdetect"
    : >"${S}/usr/libexec/platform/utils.sh"
    printf '#!/bin/sh\n[ "$1" = --platform ] && echo mt8113t-ntx || echo monzaTolino\n' >"${S}/usr/bin/hwdetect.sh"
    chmod 755 "${S}/usr/bin/hwdetect.sh"
    : >"${S}/etc/images/monzaTolino-on-1.raw.gz"
    kobo_launch
    logged "product monzaTolino, platform mt8113t-ntx"
    wait_call "^animator.sh ${W}/sys/etc/images/monzaTolino-on-1.raw.gz" || fail "the boot animation wasn't shown"

    # Nothing of Verso keeps running under Nickel: its Dropbear goes (the
    # pidfile is KOReader's too, so a foreign one stays).
    begin "kobo: SSH server left on"
    kobo_fresh 5
    mkdir -p "${W}/tmp/ssh" "${S}/proc/4194303"
    echo 4194303 >"${W}/tmp/ssh/dropbear.pid"
    echo vrd-dropbear >"${S}/proc/4194303/comm"
    printf '%s\0-F\0' "${R}/verso-redesign/bin/vrd-dropbear" >"${S}/proc/4194303/cmdline"
    kobo_launch
    absent "${W}/tmp/ssh/dropbear.pid"
    absent "${W}/tmp/ssh"
    logged "stopping the SSH server"
    kobo_fresh 5
    mkdir -p "${S}/proc/4194303" "${W}/tmp/ssh"
    echo 4194303 >"${W}/tmp/ssh/dropbear.pid"
    echo vrd-dropbear >"${S}/proc/4194303/comm"
    printf '%s\0-F\0' "/mnt/onboard/.adds/koreader/dropbear" >"${S}/proc/4194303/cmdline"
    kobo_launch
    [ -f "${W}/tmp/ssh/dropbear.pid" ] || fail "stopped KOReader's SSH server"

    begin "kobo: firmware 6"
    kobo_fresh 6
    kobo_launch
    runs_are "0.1.0"
    nickel_stopped
    called '^reboot'
    sleep 0.3
    not_called '^nickel '
    not_called '^rc.local'
    logged "firmware 6.x"

    begin "kobo: Nickel not running"
    kobo_fresh 4
    rm -f "${W}/nickel-running"
    kobo_launch
    runs_are "0.1.0"
    not_called '^killall -q -TERM nickel'
    sleep 0.3
    not_called '^nickel '
    not_called '^reboot'
    logged "leaving it stopped"

    begin "kobo: Nickel ignores SIGTERM"
    kobo_fresh 4
    : >"${W}/nickel-ignores-term"
    : >"${W}/tmp/nickel-hardware-status"
    ! kobo_launch || fail "launcher succeeded when Nickel stayed alive"
    runs_are ""
    called '^killall -q -TERM nickel'
    not_called '^nickel '
    not_called '^hindenburg'
    not_called '^reboot'
    not_called '^wifi-off'
    present "${W}/tmp/nickel-hardware-status"
    absent "${W}/tmp/verso-launcher.lock" "${W}/tmp/verso-launcher.pid" "${R}/verso-redesign/running"
    logged "Nickel is still running after 4 s; not starting Verso"
    logged "Nickel is still running; not starting another"
    kobo_fresh 6
    : >"${W}/nickel-ignores-term"
    ! kobo_launch || fail "FW 6 launcher succeeded when Nickel stayed alive"
    runs_are ""
    not_called '^reboot'

    begin "kobo: crash"
    kobo_fresh 4
    echo crash >"${W}/default-0.1.0"
    kobo_launch
    runs_are "0.1.0"
    nickel_started_fw4

    begin "kobo: Wi-Fi transfer left on"
    kobo_fresh 4
    printf '%s\n' "${open80}" "VRD_OUT -p tcp --sport 80 -m conntrack --ctstate ESTABLISHED -j ACCEPT" \
        "INPUT -p tcp --dport 22 -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT" \
    "INPUT -p tcp --dport 80 -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT" >"${W}/rules"
    : >"${W}/tmp/verso-transfer-firewall"
    echo crash >"${W}/default-0.1.0"
    kobo_launch
    absent "${W}/tmp/verso-transfer-firewall"
    [ "$(cat "${W}/rules")" = "INPUT -p tcp --dport 22 -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT
INPUT -p tcp --dport 80 -m conntrack --ctstate NEW,ESTABLISHED -j ACCEPT" ] ||
        fail "firewall rules left: $(cat "${W}/rules")"
    logged "closed port 80"
    # Nothing added (INPUT let everything in): nothing to remove, nothing logged.
    kobo_fresh 4
    : >"${W}/tmp/verso-transfer-firewall"
    kobo_launch
    absent "${W}/tmp/verso-transfer-firewall"
    ! grep -qF "closed port 80" "${R}/verso-redesign/verso-redesign.log" || fail "logged a port it didn't close"

    begin "kobo: update rollback"
    kobo_fresh 4
    echo stage >"${W}/queue-0.1.0"
    echo crash >"${W}/default-0.2.0"
    kobo_launch
    installed_is 1
    no_update_state
    absent "${U}/previous"
    rollback_says '"from":"0.2.0"' '"to":"0.1.0"'
    tail -n 1 "${W}/runs" | grep -qx "0.1.0" || fail "0.1.0 didn't run last: $(tr '\n' ' ' <"${W}/runs")"
    nickel_started_fw4

    begin "kobo: ExcludeSyncFolders added"
    kobo_fresh 4
    kobo_launch
    printf '[PowerOptions]\nAutoOffMinutes=60\n\n[FeatureSettings]\n%s\nFullBookPageRefresh=6\n' "${exclude}" >"${W}/expect.conf"
    cmp -s "${conf}" "${W}/expect.conf" || fail "Kobo eReader.conf: $(cat "${conf}")"
    # Without a [FeatureSettings] section, the launcher adds one.
    kobo_fresh 4
    printf '[PowerOptions]\nAutoOffMinutes=60\n' >"${conf}"
    kobo_launch
    printf '[PowerOptions]\nAutoOffMinutes=60\n\n[FeatureSettings]\n%s\n' "${exclude}" >"${W}/expect.conf"
    cmp -s "${conf}" "${W}/expect.conf" || fail "Kobo eReader.conf without the section: $(cat "${conf}")"

    begin "kobo: ExcludeSyncFolders already there"
    kobo_fresh 4
    printf '[FeatureSettings]\nExcludeSyncFolders=mine\n' >"${conf}"
    cp "${conf}" "${W}/expect.conf"
    kobo_launch
    cmp -s "${conf}" "${W}/expect.conf" || fail "changed the user's ExcludeSyncFolders: $(cat "${conf}")"

    begin "kobo: framebuffer put back without markers"
    kobo_fresh 4
    echo fbswitch >"${W}/default-0.1.0"
    kobo_launch
    called '^restore-fb-rotate 3$'
    called '^restore-fb-bpp 32$'
    [ "$(cat "${W}/sysfs/bits_per_pixel")" = 32 ] || fail "the framebuffer stayed at $(cat "${W}/sysfs/bits_per_pixel") bpp"

    begin "kobo: a killed session's marker wins"
    kobo_fresh 4
    # The last session switched to 8 bpp and was killed before restoring.
    echo 8 >"${W}/sysfs/bits_per_pixel"
    echo 16 >"${W}/tmp/verso-fb-bpp"
    kobo_launch
    n="$(grep -c '^restore-fb-bpp' "${W}/calls")"
    [ "${n}" = 1 ] || fail "the depth was restored ${n} times"
    called '^restore-fb-bpp 16$'
    absent "${W}/tmp/verso-fb-bpp"
    nickel_started_fw4
fi

echo "==> ${CASES} cases, ${FAILED} failures"
if [ "${FAILED}" = 0 ] && [ -z "${KEEP:-}" ]; then
    rm -rf "${W}"
fi
[ "${FAILED}" = 0 ]
