# Verso launcher: the part every device's launcher shares. scripts/stage.sh
# --launcher puts it in place of the "# @include shared.sh" line of
# dist/<device>/verso-redesign/verso-redesign.sh, so each launcher stays one file (it runs from
# a copy in /tmp) and the update, trial and rollback logic never forks.
#
# Before that line the device part sets ROOT (the folder components install
# into; plan paths are relative to it), TMP and DEVICE (the device's name in
# the log). It defines restore, the EXIT trap that brings its UI back, and
# unlock_with_device_ui, which run_loop calls after EXIT_PASSCODE: it returns
# 0 once the device is unlocked and Verso may start again.
#
# For scripts/test-launcher.sh only: VERSO_LAUNCHER_SHELL replaces /bin/sh,
# VERSO_BOOT_ID the kernel's boot id file, VERSO_START_TIMEOUT the 120 s a new
# version gets to start and VERSO_REFUSAL_WAIT the 8 s an "unsupported"
# message stays up.

# Fork destinations are an authorization boundary, not only path syntax.
owned_path() {
    case "$1" in *'~'* | *./* | *. | *' '/* | *' ') return 1 ;; esac
    case "$1" in
        '' | /* | *'//'* | .. | ../* | */.. | */../* | . | ./* | */. | */./*) return 1 ;;
    esac
    case "$1" in
        verso-redesign/* | extensions/verso-redesign/* | 'documents/Verso Redesign.sh' | nm/verso-redesign | kfmon/config/verso-redesign.ini) return 0 ;;
    esac
    return 1
}
# Keep in step with stage.rs. In particular, neither an install nor any
# recovery journal may use a fork-local path to move books, data or the lock.
component_destination() {
    owned_path "$1" || return 1
    case "$1" in
        verso-redesign/verso-redesign | verso-redesign/installed.json | \
        verso-redesign/LICENSE | verso-redesign/NOTICE.md | \
        verso-redesign/data/cre/* | verso-redesign/cre/* | verso-redesign/fonts/* | \
        verso-redesign/licenses/* | verso-redesign/wordforms/*) return 0 ;;
        *) return 1 ;;
    esac
}

# Only the verified firmware alias may precede the fork runtime directory.
# Anchor arguments keep filesystem fixtures separate from the real /tmp.
no_links_with_tmp() {
    link_path="$1"
    while [ -n "${link_path}" ] && [ "${link_path}" != / ]; do
        if [ -L "${link_path}" ]; then
            [ "${link_path}" = "$2" ] || return 1
            case "$1" in "$2"/verso-redesign | "$2"/verso-redesign/*) ;; *) return 1 ;; esac
            case "$1" in */../* | */.. | */./* | */. | *//*) return 1 ;; esac
            # Keep a sentinel so command substitution cannot trim a target's
            # trailing newline into the approved spelling.
            [ "$(readlink "$2" && printf x)" = "$(printf '%s\nx' "$3")" ] && [ -d "$3" ] || return 1
            link_target="$3"
            while [ -n "${link_target}" ] && [ "${link_target}" != / ]; do
                [ ! -L "${link_target}" ] || return 1
                link_target="${link_target%/*}"
            done
        fi
        link_path="${link_path%/*}"
    done
}
no_links() {
    no_links_with_tmp "$1" /tmp /var/tmp
}

APP_DIR="${ROOT}/verso-redesign"
LOG="${APP_DIR}/verso-redesign.log"
PIDFILE="${TMP}/verso-launcher.pid"
LOCKFILE="${TMP}/verso-launcher.lock"
OWNERFILE="${TMP}/verso-launcher-$$.owner"
SELF="${TMP}/verso-launcher-$$.sh"
# Which boot the running session started in, and when; see note_last_session.
RUNNING="${APP_DIR}/running"
BOOT_ID="${VERSO_BOOT_ID:-/proc/sys/kernel/random/boot_id}"

# Updates (crates/verso-update/src/launcher.rs has the same names).
UPDATE_DIR="${APP_DIR}/update"
AWAKE_MARKER="${UPDATE_DIR}/awake"
STAGED="${UPDATE_DIR}/staged"
PREVIOUS="${UPDATE_DIR}/previous"
TRIAL="${UPDATE_DIR}/trial"
ROLLBACK="${UPDATE_DIR}/rollback.json"
HAND_INSTALL="${UPDATE_DIR}/hand-install"
STARTED="${TMP}/verso-started"
HUNG="${TMP}/verso-hung-$$"
START_TIMEOUT="${VERSO_START_TIMEOUT:-120}"
# What Verso found and changed of the framebuffer, while it has it changed
# (crates/verso-redesign/src/platform/eink/display.rs): driver night mode, the
# rotation it turned upright and the bit depth it switched.
FB_GRAYSCALE_MARKER="${TMP}/verso-fb-grayscale"
FB_ROTATE_MARKER="${TMP}/verso-fb-rotate"
FB_BPP_MARKER="${TMP}/verso-fb-bpp"
EXIT_INSTALL=85
EXIT_GO_BACK=86
EXIT_RESTART=87
EXIT_UNSUPPORTED=88
EXIT_PASSCODE=89
# The screens to reopen after a passcode unlock (crates/verso-redesign/src/screens/books/resume.rs).
REOPEN="${TMP}/verso-reopen"
REFUSAL_WAIT="${VERSO_REFUSAL_WAIT:-8}"
TAB="$(printf '\t')"

export VERSO_LAUNCHER_PID=$$
# What this launcher understands (crates/verso-update/src/launcher.rs).
export VERSO_LAUNCHER_PROTOCOL=4
export VERSO_STARTED_MARKER="${STARTED}"

# These constants belong to the separately installed bootstrap. They describe
# reviewed builds that implement locked legacy admission. No slot, filename,
# environment variable or installed.json supplies capabilities.
LEGACY_ARM=4c61e7a34117081048072ac6f914a6d2e1a35fc08df78648f43f6e1c412621e8
CURRENT_ARM=2fc7edd7dfa786334cf132835ed0f8e468d5f9f554f56f47ed3febceb5651722
# Accepted D7 source 03269cef; retain both R05 recovery identities above.
D7_ARM=de614a084b799c4859d8bd3107896fc9e4725ada3a960549f9b371235ba72822
# Owner-requested read-only shared books and pure-black UI, source 84755a78.
SHARED_BOOKS_ARM=7c8f951210a74723251b97b05e01fd8e06019f845c05625f98d63d33f43b707f
# Explicit configured-library Web Books writes, source 51849f86.
WEB_BOOKS_ARM=4d525a19136695507c9aabb5bbde032906927ab96972fc088567e7f3dca58312
# Owner-authorized fresh PPW5 B1–B4 + scoped Web Books, source a6d08838.
PPW5_REFINED_ARM=b7ebc214d936de8f3092bb82bf681bad302435ca749ee9dc263810b5ef13b48f
# The following reviewed builds implement the read-only self comparison.
# PPW5 source 286f21a5.
BUFFERED_ARM=d15e7a46f8d17a9128b29f4d166c30f9b59261696f7e589872d8c0a7913f28be
# Same application sources, size-optimized application crate, 12c0d4d6.
COMPACT_ARM=539ac12acafb1f464e1701d3bbff09e4a69ae8075dfb96b934dd71261f74caa2
# PPW5 physical UI refinements including Library & Home density, aa8b87b5.
PPW5_UI_ARM=28efe7988ca7dd87fc56ba1954ed81ee93b46cec1d24f8ae68f88506693273db
# PPW5 Reader source pin and confirmed save recovery, ce776145.
PPW5_SAVE_ARM=24f45e4f321e6320c609d4c13c1d6af4fa82bd410a9f4365e8339b2468442725
# PPW5 list, drawer and interaction performance, fbfdfecb.
PPW5_INAPP_ARM=e023e73e144a339591634fef74d83e056fc48145fe72984cc917b4aea5f61857
# PPW5 Library folder creation and UI updates, b18fe7bb.
PPW5_FOLDER_ARM=665bf3d82efadeb231aef429fda18128d3ab528e13ec9e1e4786d01f566dc6e9
# PPW5 Library and File Transfer permissions, 7e77e950.
PPW5_PERMISSIONS_ARM=0e83d7e4e9be4bb2bc3f81403f184d452e77462358d78080626f9c9579f26ec5
# PPW5 Library layout and 7B cleanup, f8a6e665.
PPW5_PHASE8_ARM=e6c5c9ea277714f5b151fd929e21b23306a8566644d2db3aea671a8d0cf0e082
# Separate trusted bootstrap tool (verso-pin b9f1875e), never an app identity.
PIN_TOOL_SHA256=9e0b96caaa95c0490d3b4cba4fb64742ae15a4b9cd6e613918abba12b3d29a81
PIN_TOOL="$APP_DIR/tools/vrd-pin"
APP_IMAGE="$APP_DIR/verso-redesign"
BACKUP_IMAGE="$PREVIOUS/files/verso-redesign/verso-redesign"
STAGE_IMAGE="$STAGED/app/verso-redesign"
PRIVATE_DIR=
PREPARED_STAMP=
VERIFIED=
PINNED_DIGEST=
WRITER_OPEN=
ENV_WORKER=
DEFERRED_ADMISSION=
REFUSED=

refuse_writer() {
    REFUSED=yes
    log "Writer admission refused ($1). Keep both slots and data. Close other instances or restore a reviewed compatible installation offline."
    return 1
}

image_hash() {
    [ -f "$1" ] && no_links "$1" || return 1
    if command -v sha256sum >/dev/null 2>&1; then
        sum="$(sha256sum <"$1")" || return 1
    else
        sum="$(shasum -a 256 <"$1")" || return 1
    fi
    sum="${sum%% *}"
    [ "${#sum}" -eq 64 ] || return 1
    case "$sum" in *[!0-9a-f]*) return 1 ;; esac
    printf '%s\n' "$sum"
}

supports_live_compare() {
    [ "$1" = "$BUFFERED_ARM" ] || [ "$1" = "$COMPACT_ARM" ] || [ "$1" = "$PPW5_UI_ARM" ] || [ "$1" = "$PPW5_SAVE_ARM" ] || [ "$1" = "$PPW5_INAPP_ARM" ] || [ "$1" = "$PPW5_FOLDER_ARM" ] || [ "$1" = "$PPW5_PERMISSIONS_ARM" ] || [ "$1" = "$PPW5_PHASE8_ARM" ]
}

# Called only after hashing the private copy and matching a literal above.
# On the ordinary first launch, compare the live image byte-for-byte with
# that copy, before and after writer preflight. Never execute the live file.
# All older builds, restarts and slot operations keep the two live hashes.
live_image_matches() {
    if [ "$DEVICE" = Kindle ] && [ "$DEFERRED_ADMISSION" = yes ] &&
        [ "$1" = "$APP_IMAGE" ] && supports_live_compare "$digest"; then
        [ -f "$1" ] && [ -x "$1" ] && no_links "$1" && no_links "$2" || return 1
        startup_mark live-compare-enter
        match_reply="$(cd "$APP_DIR" && "$2" --check-launch-image 9>&- 2>>"$LOG")" &&
            [ "$match_reply" = image-matches ] || return 1
        startup_mark live-compare-ready
    else
        [ "$(image_hash "$1")" = "$digest" ]
    fi
}

# The helper is outside the application slots. Authenticate its private
# copy before execution. It produces only a candidate digest, never authority.
# A failed helper or mismatched comparison must not retry on another path.
authenticate_pin_tool() {
    [ -f "$PIN_TOOL" ] && [ -x "$PIN_TOOL" ] && no_links "$PIN_TOOL" &&
        no_links "$PRIVATE_DIR/pin" && no_links "$PRIVATE_DIR/new" || return 1
    if [ -z "$PREPARED_STAMP" ]; then
        cp "$PIN_TOOL" "$PRIVATE_DIR/pin" && chmod 500 "$PRIVATE_DIR/pin" || return 1
    fi
    [ "$(image_hash "$PRIVATE_DIR/pin")" = "$PIN_TOOL_SHA256" ] &&
        [ "$(image_hash "$PIN_TOOL")" = "$PIN_TOOL_SHA256" ]
}

parallel_pin() {
    startup_mark pin-tool-enter
    authenticate_pin_tool || return 1
    startup_mark pin-tool-ready
    startup_mark parallel-pin-enter
    if [ -n "$PREPARED_STAMP" ]; then
        digest="$(cd "$PRIVATE_DIR" && ./pin "$APP_IMAGE" --finish "$PREPARED_STAMP" 9>&- 2>>"$LOG")" || return 1
        PREPARED_STAMP=
    else
        digest="$(cd "$PRIVATE_DIR" && ./pin "$APP_IMAGE" 9>&- 2>>"$LOG")" || return 1
    fi
    [ -f "$PRIVATE_DIR/new" ] && [ -x "$PRIVATE_DIR/new" ] && no_links "$PRIVATE_DIR/new" &&
        [ -f "$APP_IMAGE" ] && [ -x "$APP_IMAGE" ] && no_links "$APP_IMAGE" || return 1
    startup_mark parallel-pin-ready
}

# TMP is the launcher's trusted runtime area. Neither slot controls it.
# Keep the verified copy alive for prelayout, Wi-Fi and framebuffer helpers.
pin_image() {
    startup_mark pin-enter
    [ -f "$1" ] && [ -x "$1" ] && no_links "$1" && no_links "$TMP" || return 1
    if [ -z "$PRIVATE_DIR" ]; then
        PRIVATE_DIR="$(mktemp -d "$TMP/writer.XXXXXXXX")" || return 1
    fi
    VERIFIED="$PRIVATE_DIR/verso-redesign"
    # Older installations without the tool, restarts and all activation
    # or recovery paths use the original sequential checks.
    compared=
    if [ "$DEVICE" = Kindle ] && [ "$DEFERRED_ADMISSION" = yes ] &&
        [ "$1" = "$APP_IMAGE" ] && [ -z "$WRITER_OPEN" ] &&
        { [ -n "$PREPARED_STAMP" ] || [ -e "$PIN_TOOL" ] || [ -L "$PIN_TOOL" ]; }; then
        parallel_pin || return 1
        compared=yes
    else
        [ -z "$PREPARED_STAMP" ] || return 1
        startup_mark pin-copy-enter
        cp "$1" "$PRIVATE_DIR/new" && chmod 500 "$PRIVATE_DIR/new" || return 1
        startup_mark pin-copy-ready
        digest="$(image_hash "$PRIVATE_DIR/new")" || return 1
        startup_mark pin-private-hash-ready
    fi
    case "$DEVICE:$digest" in
        "Kindle:$LEGACY_ARM" | "Kindle:$CURRENT_ARM" | "Kindle:$D7_ARM" | "Kindle:$SHARED_BOOKS_ARM" | "Kindle:$WEB_BOOKS_ARM" | "Kindle:$PPW5_REFINED_ARM" | "Kindle:$BUFFERED_ARM" | "Kindle:$COMPACT_ARM" | "Kindle:$PPW5_UI_ARM" | "Kindle:$PPW5_SAVE_ARM" | "Kindle:$PPW5_INAPP_ARM" | "Kindle:$PPW5_FOLDER_ARM" | "Kindle:$PPW5_PERMISSIONS_ARM" | "Kindle:$PPW5_PHASE8_ARM") ;;
        *) return 1 ;;
    esac
    # Only the first live comparison for the buffered app was performed
    # alongside the private SHA-256. Keep every legacy live hash as well.
    if [ -z "$compared" ] || ! supports_live_compare "$digest"; then
        live_image_matches "$1" "$PRIVATE_DIR/new" || return 1
    fi
    mv -f "$PRIVATE_DIR/new" "$VERIFIED" || return 1
    PINNED_DIGEST="$digest"
    startup_mark pin-ready
    finish_environment
}

# First preflight locks this open file description. The shell retains it
# through slot changes, child exit and restarts. The executable verifies the
# device/inode, lock contention and effective namespace again on every entry.
admit_image() {
    startup_mark admission-enter
    activation_layout || { refuse_writer "unsupported launcher data root"; return 1; }
    pin_image "$1" || { refuse_writer "missing or unreviewed executable"; return 1; }
    if [ -z "$WRITER_OPEN" ]; then
        writer_root="${VERSO_DATA-$APP_DIR/data}"
        case "$writer_root" in /*) ;; *) refuse_writer "relative namespace"; return 1 ;; esac
        writer_lock="$writer_root/.writer.lock"
        no_links "$writer_lock" && { [ ! -e "$writer_lock" ] || [ -f "$writer_lock" ]; } &&
            mkdir -p "$writer_root" || { refuse_writer "unsafe lock path"; return 1; }
        exec 9>>"$writer_lock"
        WRITER_OPEN=yes
    fi
    startup_mark admission-preflight-enter
    reply="$(cd "$APP_DIR" && "$VERIFIED" --check-writer 2>>"$LOG")" && [ "$reply" = writer-locked ] &&
        live_image_matches "$1" "$VERIFIED" || { refuse_writer "ownership, data or executable changed"; return 1; }
    startup_mark admission-ready
}

# Keep the original slot until journal cleanup. A cut after publication can
# repeat the same operation without guessing whether a missing slot was moved.
publish_image() {
    dest="$1"
    no_links "$dest" && no_links "$dest.tmp" && [ ! -d "$dest" ] && [ ! -d "$dest.tmp" ] &&
        mkdir -p "${dest%/*}" && rm -f "$dest.tmp" && cp "$VERIFIED" "$dest.tmp" &&
        chmod 755 "$dest.tmp" && [ "$(image_hash "$dest.tmp")" = "$digest" ] &&
        sync && mv -f "$dest.tmp" "$dest" && sync && [ "$(image_hash "$dest")" = "$digest" ]
}

select_image() {
    validate_plan "$1" || { refuse_writer "unsafe or incomplete plan"; return 1; }
    if grep -q "^install${TAB}verso-redesign/update/staged/app/verso-redesign${TAB}verso-redesign/verso-redesign$" "$1"; then
        case "$2" in
            rollback) admit_image "$BACKUP_IMAGE" ;;
            install)
                if [ -f "$STAGE_IMAGE" ]; then
                    admit_image "$STAGE_IMAGE"
                else
                    refuse_writer "missing installation image"
                fi ;;
        esac
    else
        if [ "$2" = rollback ] && [ -e "$BACKUP_IMAGE" ]; then
            refuse_writer "inconsistent rollback plan"
            return 1
        fi
        admit_image "$APP_IMAGE"
    fi
}

verified_helper() {
    if [ -z "$VERIFIED" ] || [ -z "$PINNED_DIGEST" ] || [ "$(image_hash "$VERIFIED")" != "$PINNED_DIGEST" ]; then
        pin_image "$APP_IMAGE" || return 1
    fi
    "$VERIFIED" "$@" 9>&-
}

# Run from a copy in /tmp. If this file were replaced on the storage (by a
# deploy or an update) while running, the rest of this run could break.
run_from_tmp() {
    no_links "${SELF}" || return 1
    if [ "$0" != "${SELF}" ]; then
        cp -f "$0" "${SELF}" && exec "${VERSO_LAUNCHER_SHELL:-/bin/sh}" "${SELF}" "$@"
        # If the copy failed, carry on from the original.
    fi
}

# Log times are UTC, like Verso's own lines.
now() {
    date -u '+%Y-%m-%dT%H:%M:%SZ'
}

log() {
    echo "$(now) launcher: $*" >>"${LOG}"
}

# Writes a full problem report (tools/report.sh).
save_report() {
    [ -f "${APP_DIR}/tools/report.sh" ] || return
    REPORT_FILE="$(VERSO_STORAGE_ROOT="${ROOT}" sh "${APP_DIR}/tools/report.sh" report 2>>"${LOG}")"
    [ -n "${REPORT_FILE}" ] && log "saved problem report: ${REPORT_FILE}"
}

# Diagnostic boundaries only. Never supply time/readiness/admission authority.
# /proc/uptime is monotonic and read with shell builtins; no per-mark date process.
startup_mark() {
    [ "${DEVICE}" = Kindle ] || return 0
    vrd_startup_uptime=unavailable
    if [ -r /proc/uptime ]; then
        read -r vrd_startup_uptime vrd_startup_idle </proc/uptime || vrd_startup_uptime=unavailable
    fi
    case "$vrd_startup_uptime" in ''|*[!0-9.]*) vrd_startup_uptime=unavailable ;; esac
    { printf 'launcher-startup: pid=%s stage=%s uptime_s=%s\n' "$$" "$1" "$vrd_startup_uptime" >>"${LOG}"; } 2>/dev/null || :
    return 0
}

# Installed version string from installed.json, if present.
installed_version() {
    [ -r "${APP_DIR}/installed.json" ] || return 0
    awk '
        { content = content " " $0 }
        END {
            if (match(content, /"version"[ \t]*:[ \t]*"[^"]*"/)) {
                v = substr(content, RSTART, RLENGTH)
                sub(/^"version"[ \t]*:[ \t]*"/, "", v); sub(/"$/, "", v)
                print v
            }
        }
    ' "${APP_DIR}/installed.json" 2>/dev/null
}

# Diagnostic work never owns fd 9. Join before writer preflight and, on
# early failure, before storage is released. Its result cannot admit a slot.
finish_environment() {
    if [ -n "$ENV_WORKER" ]; then
        wait "$ENV_WORKER" || :
        ENV_WORKER=
        startup_mark environment-joined
    fi
    return 0
}

# Logs a single-line runtime environment stamp (model, firmware, kernel, host libc).
log_env() {
    collector="${APP_DIR}/tools/collect-diagnostics.sh"
    if [ -r "${collector}" ] && grep -q -- '--identity' "${collector}" 2>/dev/null; then
        info="$(sh "${collector}" --identity 2>/dev/null | tr '\n' '|' | sed 's/|$//; s/|/ | /g')"
    else
        libc_ver="$(getconf GNU_LIBC_VERSION 2>/dev/null || true)"
        info="Kernel and architecture: $(uname -srm 2>/dev/null || echo unknown) | host libc: ${libc_ver:-unknown}"
    fi
    [ -n "${info}" ] && log "env: ${info}"
}

# On signal crashes, capture filtered kernel fault/OOM lines.
probe_crash_context() {
    [ "${VERSO_NO_CRASH_PROBES:-0}" = 1 ] && return 0
    if command -v dmesg >/dev/null 2>&1; then
        dm="$(dmesg 2>/dev/null | grep -Ei 'verso|segfault|unhandled|alignment|out of memory|killed process' | tail -n 15 | cut -c 1-256)"
        if [ -n "${dm}" ]; then
            log "dmesg (filtered):"
            printf '%s\n' "${dm}" >>"${LOG}"
        fi
    fi
}

# Whether process $1 is a Verso launcher. A killed launcher's PID can be
# reused by something else; without /proc to tell, any live process counts.
launcher_alive() {
    case "$1" in '' | *[!0-9]*) return 1 ;; esac
    kill -0 "$1" 2>/dev/null || return 1
    [ -r "/proc/$1/cmdline" ] || return 0
    tr '\0' '\n' <"/proc/$1/cmdline" 2>/dev/null | awk -v app="${APP_DIR}/verso-redesign.sh" -v tmp="${TMP}/verso-launcher-" '
        $0 == app || (index($0, tmp) == 1 && substr($0, length(tmp) + 1) ~ /^[0-9]+[.]sh$/) { found=1 }
        END { exit !found }
    '

}

# Takes the launcher lock; returns 1 if another launcher holds it. The owner
# is prepared before claiming the lock, so even a kill at the instant of
# acquisition leaves a recoverable owner. A hard link is atomic on /tmp.
take_lock() {
    no_links "${OWNERFILE}" && no_links "${LOCKFILE}" || return 1
    echo $$ >"${OWNERFILE}"
    ln "${OWNERFILE}" "${LOCKFILE}" 2>/dev/null && return 0
    # Serialise stale-lock removal: two contenders must not both decide that
    # an old owner died and remove each other's newly acquired lock. A
    # launcher killed inside this leaves the folder; after a minute it's
    # stale.
    recovery_made="$(stat -c %Y "${LOCKFILE}.recovery" 2>/dev/null)"
    if [ -n "${recovery_made}" ] && [ $(($(date +%s) - recovery_made)) -gt 60 ]; then
        rmdir "${LOCKFILE}.recovery" 2>/dev/null
    fi
    if mkdir "${LOCKFILE}.recovery" 2>/dev/null; then
        OWNER="$(cat "${LOCKFILE}" 2>/dev/null)"
        if [ -n "${OWNER}" ] && ! launcher_alive "${OWNER}"; then
            rm -f "${LOCKFILE}"
        fi
        rmdir "${LOCKFILE}.recovery" 2>/dev/null || true
    fi
    ln "${OWNERFILE}" "${LOCKFILE}" 2>/dev/null && return 0
    log "Verso is already running or its launcher lock needs cleanup"
    rm -f "${SELF}" "${OWNERFILE}"
    return 1
}

release_lock() {
    if [ -n "$PRIVATE_DIR" ]; then rm -rf "$PRIVATE_DIR"; fi
    if [ -n "$WRITER_OPEN" ]; then exec 9>&-; fi
    if [ "$(cat "${LOCKFILE}" 2>/dev/null)" = "$$" ]; then
        rm -f "${LOCKFILE}"
    fi
    rm -f "${SELF}" "${OWNERFILE}"
}

# Starts a new log when it's grown big. Only after we own the launch: a
# refused second launch must leave the running process's log inode and the
# stream followed by deploy intact.
rotate_log() {
    if [ -f "${LOG}" ] && [ "$(stat -c %s "${LOG}" 2>/dev/null || echo 0)" -gt 262144 ]; then
        mv -f "${LOG}" "${LOG}.old"
    fi
}

# restore_fb MARKER OPTION WHAT: if Verso died with the framebuffer changed,
# puts back the value its marker holds with `verso OPTION`.
restore_fb() {
    [ -f "$1" ] || return 0
    orig="$(cat "$1" 2>/dev/null)"
    case "${orig}" in
        '' | *[!0-9]*) ;;
        *)
            if verified_helper "$2" "${orig}" >>"${LOG}" 2>&1; then
                rm -f "$1"
                log "restored framebuffer $3 to ${orig} after exit"
            else
                log "could not restore framebuffer $3; retaining recovery marker"
            fi
            ;;
    esac
}

# Puts back what Verso changed of the framebuffer, if it died before it could.
restore_framebuffer() {
    restore_fb "${FB_GRAYSCALE_MARKER}" --restore-fb-grayscale grayscale
    restore_fb "${FB_ROTATE_MARKER}" --restore-fb-rotate rotation
    restore_fb "${FB_BPP_MARKER}" --restore-fb-bpp depth
}

# --- Updates -----------------------------------------------------------------
#
# Verso stages an update in update/staged/ with plan.txt, the list of moves
# (crates/verso-update/src/stage.rs, Staged::plan_text), and staged.json
# written last. Installing moves each replaced file to previous/files/ and
# each staged file into place; going back moves them the other way. Each
# step checks what is on disk first, so a job cut short by a power loss is
# finished by running it again (scripts/test-launcher.sh cuts each step). The journal says which job was running: an
# empty file, journal-install, journal-rollback or journal-cleanup, renamed
# from one to the next, so it can never be half written.

# Writes a file durably: synced, then renamed into place.
write_file() {
    no_links "$1" && no_links "$1.tmp" || return 1
    printf '%s\n' "$2" >"$1.tmp" && sync && mv -f "$1.tmp" "$1" && sync
}

# put_copy SRC DST: moves a file across an fscrypt encryption boundary
# (e.g. unencrypted verso/ <-> encrypted documents/) by copying into DST's
# folder first and renaming atomically within it. Dotfile + .tmp avoids
# Kindle indexing and is also cleaned on boot by userstore_common_utils.
put_copy() {
    tmp="${2%/*}/.${2##*/}.tmp"
    if { rm -f "${tmp}" && cp -p "$1" "${tmp}" && sync && mv -f "${tmp}" "$2"; } 2>>"${LOG}"; then
        rm -f "$1" 2>>"${LOG}"
    else
        rm -f "${tmp}" 2>/dev/null
        return 1
    fi
}

# put SRC DST: moves a file to DST, creating its folder. An empty folder
# where the file goes (one version's folder, another's file) is removed.
# Crossing the documents/ fscrypt boundary copies into DST's folder first;
# other moves try zero-copy rename and fall back to put_copy on error.
put() {
    mkdir -p "${2%/*}" 2>>"${LOG}" && { [ ! -d "$2" ] || rmdir "$2" 2>>"${LOG}"; } || return 1
    src_in_docs=0
    dst_in_docs=0
    case "$1" in "${ROOT}/documents/"*) src_in_docs=1 ;; esac
    case "$2" in "${ROOT}/documents/"*) dst_in_docs=1 ;; esac
    if [ "${src_in_docs}" != "${dst_in_docs}" ]; then
        put_copy "$1" "$2"
    else
        mv -f "$1" "$2" 2>>"${LOG}" || put_copy "$1" "$2"
    fi
}

# plan_value KEY FILE: a header value from a plan.
plan_value() {
    sed -n "s/^$1${TAB}//p" "$2" 2>/dev/null | head -n 1
}

validate_plan() {
    [ -f "$1" ] && no_links "$1" || return 1
    [ "$(head -n 1 "$1")" = "verso-plan${TAB}1" ] || return 1
    [ "$(plan_value identity "$1")" = verso-redesign ] || return 1
    # Reject duplicate/truncated headers and extra fields before the shell
    # loops (read with tab IFS would collapse empty fields).
    awk -F "$TAB" '
        NR==1 { if (NF!=2 || $1!="verso-plan" || $2!="1") exit 1; next }
        NR==2 { if (NF!=2 || $1!="identity" || $2!="verso-redesign") exit 1; next }
        NR==3 || (NR==4 && $1=="from") {
            if (NF!=2 || (NR==3 && $1!="version") || $2 !~ /^[0-9][0-9a-zA-Z.+-]*$/) exit 1
            next
        }
        metadata { exit 1 }
        $1=="remove" && NF==2 && $2!="" {
            if ($2=="verso-redesign/verso-redesign" || $2=="verso-redesign/installed.json" || dest[tolower($2)]++) exit 1
            next
        }
        ($1=="install" || $1=="replace") && NF==3 && $2!="" && $3!="" {
            if (src[tolower($2)]++ || dest[tolower($3)]++) exit 1
            if ($3=="verso-redesign/installed.json") {
                if ($1!="install" || $2!="verso-redesign/update/staged/installed.json") exit 1
                metadata=1
                next
            }
            if ($3=="verso-redesign/verso-redesign" &&
                ($1!="install" || $2!="verso-redesign/update/staged/app/verso-redesign")) exit 1
            if ($2 !~ /^verso-redesign\/update\/staged\/[a-z0-9][a-z0-9-]*\/.+/) exit 1
            next
        }
        { exit 1 }
        END { if (NR<4 || !metadata) exit 1 }
    ' "$1" || return 1
    [ -z "$(tail -c 1 "$1")" ] || return 1
    while IFS="$TAB" read -r op a b extra; do
        case "${op}" in
            install | replace)
                case "${a}" in verso-redesign/update/staged/*) ;; *) return 1 ;; esac
                owned_path "${a}" && component_destination "${b}" && [ -z "${extra}" ] || return 1
                no_links "${ROOT}/${a}" && no_links "${ROOT}/${b}" &&
                    no_links "${PREVIOUS}/files/${b}" && no_links "${PREVIOUS}/files/${b}.tmp" && no_links "${PREVIOUS}/added/${b}" || return 1 ;;
            remove)
                component_destination "${a}" && [ -z "${b}${extra}" ] && no_links "${ROOT}/${a}" &&
                    no_links "${PREVIOUS}/files/${a}" || return 1 ;;
            verso-plan | identity | version | from) ;;
            *) return 1 ;;
        esac
    done <"$1"
}

# The job a journal names, if any; the furthest along if a rename left two.
journal_job() {
    for job in cleanup rollback install; do
        if [ -e "${UPDATE_DIR}/journal-${job}" ]; then
            echo "${job}"
            return
        fi
    done
}

set_journal() {
    job="$(journal_job)"
    if [ -z "${job}" ]; then
        : >"${UPDATE_DIR}/journal-$1" || return 1
    elif [ "${job}" != "$1" ]; then
        mv -f "${UPDATE_DIR}/journal-${job}" "${UPDATE_DIR}/journal-$1" || return 1
    fi
    sync
}

end_journal() {
    rm -f "${UPDATE_DIR}/journal-install" "${UPDATE_DIR}/journal-rollback" "${UPDATE_DIR}/journal-cleanup" || return 1
    sync
}

# Where the log ends now; a rollback note quotes what comes after.
mark_log() {
    LOG_SIZE="$(stat -c %s "${LOG}" 2>/dev/null || echo 0)"
}
LOG_SIZE=0

# Forward. Removed files go aside; new files are noted, so going back can
# remove them; then each staged file goes in and its old file aside: moved,
# or for a file Verso is started from ("replace"), copied first and the new
# one renamed over it, so its path is never empty.
install_moves() {
    plan="${PREVIOUS}/plan.txt"
    validate_plan "${plan}" || { log "refusing a foreign or redirected recovery plan"; return 1; }
    while IFS="${TAB}" read -r op a b; do
        if [ "${op}" = remove ] && [ -f "${ROOT}/${a}" ]; then
            put "${ROOT}/${a}" "${PREVIOUS}/files/${a}" || return 1
        fi
    done <"${plan}"
    while IFS="${TAB}" read -r op a b; do
        case "${op}" in install | replace) ;; *) continue ;; esac
        added="${PREVIOUS}/added/${b}"
        if [ -f "${ROOT}/${a}" ] && [ ! -f "${ROOT}/${b}" ] && [ ! -f "${PREVIOUS}/files/${b}" ]; then
            { mkdir -p "${added%/*}" && : >"${added}"; } 2>>"${LOG}" || return 1
        fi
    done <"${plan}"
    sync
    while IFS="${TAB}" read -r op a b; do
        case "${op}" in install | replace) ;; *) continue ;; esac
        [ -f "${ROOT}/${a}" ] || continue
        old="${PREVIOUS}/files/${b}"
        if [ "$b" = verso-redesign/verso-redesign ]; then
            [ -f "$old" ] && [ "$(image_hash "$STAGE_IMAGE")" = "$digest" ] &&
                publish_image "$APP_IMAGE" || return 1
            continue
        fi
        if [ -f "${ROOT}/${b}" ] && [ ! -f "${old}" ] && [ ! -f "${PREVIOUS}/added/${b}" ]; then
            if [ "${op}" = replace ]; then
                { mkdir -p "${old%/*}" && cp -p "${ROOT}/${b}" "${old}.tmp" && sync &&
                    mv -f "${old}.tmp" "${old}"; } 2>>"${LOG}" || return 1
            else
                put "${ROOT}/${b}" "${old}" || return 1
            fi
        fi
        put "${ROOT}/${a}" "${ROOT}/${b}" || return 1
    done <"${plan}"
}

# Back. Each old file is put back over the new one (skipping a still-staged
# file whose target already matches it, e.g. a read-only folder), new files
# are removed (leaving a directory that was never turned into a file), then
# the removed files come back.
rollback_moves() {
    plan="${PREVIOUS}/plan.txt"
    validate_plan "${plan}" || { log "refusing a foreign or redirected recovery plan"; return 1; }
    while IFS="${TAB}" read -r op a b; do
        case "${op}" in install | replace) ;; *) continue ;; esac
        old="${PREVIOUS}/files/${b}"
        added="${PREVIOUS}/added/${b}"
        if [ "$b" = verso-redesign/verso-redesign ]; then
            publish_image "$APP_IMAGE" || return 1
            continue
        fi
        if [ -f "${old}" ]; then
            if [ -f "${ROOT}/${a}" ] && [ -f "${ROOT}/${b}" ] && cmp -s "${old}" "${ROOT}/${b}" 2>/dev/null; then
                rm -f "${old}" 2>>"${LOG}" || return 1
            else
                put "${old}" "${ROOT}/${b}" || return 1
            fi
        elif [ -f "${added}" ]; then
            {
                { [ ! -f "${ROOT}/${b}" ] && [ ! -L "${ROOT}/${b}" ]; } || rm -f "${ROOT}/${b}"
            } 2>>"${LOG}" && rm -f "${added}" 2>>"${LOG}" || return 1
        fi
    done <"${plan}"
    while IFS="${TAB}" read -r op a b; do
        if [ "${op}" = remove ] && [ -f "${PREVIOUS}/files/${a}" ]; then
            if [ -f "$ROOT/$a" ] && cmp -s "$PREVIOUS/files/$a" "$ROOT/$a"; then
                continue
            fi
            put "${PREVIOUS}/files/${a}" "${ROOT}/${a}" || return 1
        fi
    done <"${plan}"
}

# Installs the staged update. Returns 0 when it did something (installed
# it, or failed and went back), 1 when there was nothing to install or it
# couldn't begin.
# The device plan describes destinations for the installed layout only.
# A custom data root may itself live under a replaced component or slot.
activation_layout() {
    [ "${VERSO_DATA+x}" != x ] || [ "$VERSO_DATA" = "$APP_DIR/data" ] || {
        log "cannot change installed components with a custom data directory"
        return 1
    }
}

install_update() {
    activation_layout || return 1
    [ -f "${STAGED}/staged.json" ] || return 1
    validate_plan "${STAGED}/plan.txt" || { log "refusing a foreign or redirected staged plan"; return 1; }
    admit_image "$APP_IMAGE" && select_image "$STAGED/plan.txt" install || return 1
    # Every staged file must be there before anything moves: the moves take
    # a missing one for moved already. A power loss soon after staging can
    # lose files whose folders weren't written out yet.
    while IFS="${TAB}" read -r op a b; do
        case "${op}" in install | replace) ;; *) continue ;; esac
        if [ ! -f "${ROOT}/${a}" ]; then
            log "the staged update is missing ${a}; retaining it for recovery"
            return 1
        fi
    done <"${STAGED}/plan.txt"
    log "installing Verso $(plan_value version "${STAGED}/plan.txt")"
    mark_log
    # The files kept from the update before go now (left over, they would
    # pass for this update's old files). Until the journal exists nothing
    # has moved, so a power loss here just starts over.
    rm -rf "${PREVIOUS}" "${ROLLBACK}" "${ROLLBACK}.new" "${TRIAL}"
    if ! { [ ! -e "${PREVIOUS}" ] && mkdir -p "${PREVIOUS}" && cp "${STAGED}/plan.txt" "${PREVIOUS}/plan.txt" && sync &&
        set_journal install; }; then
        log "couldn't begin installing the update"
        rm -rf "${PREVIOUS}"
        return 1
    fi
    finish_install fresh
}

finish_install() {
    select_image "$PREVIOUS/plan.txt" install || return 1
    # Back up the app before *any* resource moves. Even an error moving
    # the first removed resource must have a provable fallback image.
    if grep -q "^install${TAB}verso-redesign/update/staged/app/verso-redesign${TAB}verso-redesign/verso-redesign$" "$PREVIOUS/plan.txt"; then
        if [ -e "$BACKUP_IMAGE" ]; then
            # A journal may have survived while its fallback bytes did not.
            admit_image "$BACKUP_IMAGE" || return 1
        else
            # Only a fresh install knows for certain that the installed
            # image predates the journal. On recovery identical bytes can
            # also mean publication already happened and the backup was lost.
            # Compare admitted copies. A read error never proves inequality.
            staged_digest="$digest"
            admit_image "$APP_IMAGE" || return 1
            if [ "${1:-}" != fresh ] && [ "$digest" = "$staged_digest" ]; then
                refuse_writer "lost pre-install image"
                return 1
            fi
            publish_image "$BACKUP_IMAGE" || return 1
        fi
        admit_image "$STAGE_IMAGE" || return 1
    fi
    if ! install_moves; then
        [ -z "$REFUSED" ] || return 1
        log "switching the update in failed; going back"
        go_back install ""
        return
    fi
    sync
    [ "$(image_hash "$APP_IMAGE")" = "$digest" ] || { refuse_writer "installed image differs from target"; return 1; }
    admit_image "$APP_IMAGE" || return 1
    # On trial until it has started (see run_verso); a version that can't be
    # on trial isn't run.
    if ! write_file "${TRIAL}" 0; then
        log "couldn't put the update on trial; going back"
        go_back install ""
        return
    fi
    # Retire the activation marker first. Keep the exact selected target
    # available for comparison until the journal is durably retired.
    rm -f "$STAGED/staged.json" && sync && end_journal || return 1
    rm -rf "${STAGED}" 2>>"${LOG}" || log "couldn't remove the staged update's folder"
    log "installed Verso $(plan_value version "${PREVIOUS}/plan.txt")"
}

# go_back REASON STATUS: moves the previous files back, notes why in
# rollback.json and forgets the previous files. REASON: exit (STATUS is the
# exit status), hang, interrupted, install or requested. Returns 1 if there
# was nothing to go back to, or if going back failed (the journal stays,
# and the next launch tries again).
go_back() {
    activation_layout || { refuse_writer "unsafe activation layout"; return 1; }
    plan="${PREVIOUS}/plan.txt"
    if [ ! -f "${plan}" ]; then
        refuse_writer "missing rollback plan"
        return 1
    fi
    validate_plan "$plan" || { refuse_writer "invalid rollback plan"; return 1; }
    grep -q "^install$TAB" "$plan" || { refuse_writer "rollback has no installation record"; return 1; }
    select_image "$plan" rollback || return 1
    from="$(plan_value version "$plan")"
    to="$(plan_value from "${plan}")"
    check_note_paths || return 1
    rollback_note "$1" "$2" "${from}" "${to}" >"${ROLLBACK}.new" || return 1
    log "going back from Verso ${from} to ${to:-the previous version} ($1${2:+ $2})"
    # A later update staged on top of this version doesn't fit the old one.
    # (For a failed install, finish_cleanup removes staged/ once rollback finishes.)
    [ "$1" = install ] || rm -rf "${STAGED}"
    sync
    set_journal rollback || return 1
    finish_rollback
}

finish_rollback() {
    select_image "$PREVIOUS/plan.txt" rollback || return 1
    check_note_paths || return 1
    if ! rollback_moves; then
        log "going back failed; the next launch tries again"
        return 1
    fi
    sync
    set_journal cleanup && finish_cleanup
}

check_note_paths() {
    for note in "$ROLLBACK" "$ROLLBACK.new"; do
        no_links "$note" && { [ ! -e "$note" ] || [ -f "$note" ]; } || {
            refuse_writer "unsafe rollback note"
            return 1
        }
    done
}

finish_cleanup() {
    check_note_paths || return 1
    select_image "$PREVIOUS/plan.txt" rollback || return 1
    [ "$(image_hash "$APP_IMAGE")" = "$digest" ] || { refuse_writer "rollback image differs from target"; return 1; }
    if [ -f "${ROLLBACK}.new" ]; then
        mv -f "${ROLLBACK}.new" "${ROLLBACK}" && sync || return 1
    fi
    # Keep the plan and exact rollback target through cleanup recovery.
    rm -rf "$TRIAL" "$TRIAL.tmp" "$STAGED" && sync && end_journal || return 1
    rm -rf "$PREVIOUS" 2>>"$LOG" || log "couldn't remove the previous slot"
    log "went back"
}

# rollback_note REASON STATUS FROM TO: rollback.json, with the end of the
# log since mark_log, as JSON strings.
rollback_note() {
    printf '{"format":1,"from":"%s","to":"%s","reason":"%s","status":%s,"time":%s,"log":[' \
        "$3" "$4" "$1" "${2:-null}" "$(date +%s)"
    tail -c +"$((LOG_SIZE + 1))" "${LOG}" 2>/dev/null | tail -n 20 | cut -c 1-300 |
        tr -d '\000-\011\013-\037' | sed -e 's/\\/\\\\/g' -e 's/"/\\"/g' | {
        sep=""
        while IFS= read -r line; do
            printf '%s"%s"' "${sep}" "${line}"
            sep=","
        done
    }
    printf ']}\n'
}

# Finishes a job a power loss cut short. Returns 1 if the files are in a
# state Verso can't start from.
recover() {
    job="$(journal_job)"
    [ -n "${job}" ] || return 0
    log "finishing an interrupted ${job}"
    mark_log
    case "${job}" in
        install) finish_install ;;
        rollback) finish_rollback ;;
        cleanup) finish_cleanup ;;
    esac
    [ -z "$(journal_job)" ]
}

# Only an idle installation can defer writer admission to run_verso. Ordinary
# update bookkeeping (e.g. seen-version) is harmless. Check again under fd 9:
# a competing writer could have staged work while we were collecting diagnostics.
idle_installation() {
    no_links "$UPDATE_DIR" || return 1
    [ -e "$UPDATE_DIR" ] || return 0
    [ -d "$UPDATE_DIR" ] && [ -r "$UPDATE_DIR" ] && [ -x "$UPDATE_DIR" ] || return 1
    for pending in "$HAND_INSTALL" "$TRIAL" "$TRIAL.tmp" "$STAGED" "$PREVIOUS" \
        "$ROLLBACK" "$ROLLBACK.new" "$UPDATE_DIR"/journal-*; do
        [ ! -e "$pending" ] && [ ! -L "$pending" ] || return 1
    done
}

# Before the first start: clear stale update state after a zip install, finish
# an interrupted job, go back from a version that didn't start twice in a row,
# install a staged update.
prepare() {
    no_links "${APP_DIR}" && no_links "${UPDATE_DIR}" && no_links "${STAGED}" && no_links "${PREVIOUS}" || return 1
    for state in "${UPDATE_DIR}"/journal-* "${TRIAL}" "${TRIAL}.tmp" "${ROLLBACK}" "${ROLLBACK}.new" "${HAND_INSTALL}"; do
        no_links "${state}" || return 1
    done
    for state in "$HAND_INSTALL" "$TRIAL" "$STAGED" "$PREVIOUS" "$UPDATE_DIR"/journal-*; do
        if [ -e "$state" ]; then activation_layout || return 1; fi
    done
    # Validate before even clearing hand-install state or moving journals.
    for candidate in "${STAGED}/plan.txt" "${PREVIOUS}/plan.txt"; do
        if [ -e "${candidate}" ] || [ -L "${candidate}" ]; then
            validate_plan "${candidate}" || { refuse_writer "unsafe update state"; return 1; }
        fi
    done
    # No mutations, recovery or slot selection on this path. Only the Kindle
    # entry proceeding directly to run_loop opts in. Standalone prepare still
    # returns with the writer lock held, including on an empty installation.
    if [ "${1:-}" = for-launch ] && [ "$DEVICE" = Kindle ] && idle_installation; then
        activation_layout || { refuse_writer "unsupported launcher data root"; return 1; }
        DEFERRED_ADMISSION=yes
        startup_mark admission-deferred
        return 0
    fi
    # A new journal or trial during the Library copy must never reuse the
    # private image for update work. A fresh launch owns that recovery.
    if [ -n "$PREPARED_STAMP" ]; then
        refuse_writer "update state changed during Home handoff"
        return 1
    fi
    # An explicit recovery decision owns the target. An installed legacy
    # reader may already be unable to open the namespace at this point.
    if [ -f "$HAND_INSTALL" ] || { [ -z "$(journal_job)" ] && [ "$(cat "$TRIAL" 2>/dev/null)" != 2 ]; }; then
        admit_image "$APP_IMAGE" || return 1
    fi
    if [ -f "${HAND_INSTALL}" ]; then
        log "installed from zip; clearing old update state"
        rm -rf "${STAGED}" "${UPDATE_DIR}/download" "${PREVIOUS}" "${TRIAL}" "${ROLLBACK}" "${ROLLBACK}.new" "${UPDATE_DIR}"/journal-*
        rm -f "${HAND_INSTALL}"
        sync
    fi
    if [ -e "$TRIAL" ] && [ -z "$(journal_job)" ]; then
        [ -f "$TRIAL" ] && [ -f "$PREVIOUS/plan.txt" ] || {
            refuse_writer "missing trial recovery metadata"
            return 1
        }
        case "$(cat "$TRIAL" 2>/dev/null)" in
            0 | 1 | 2) ;;
            *) refuse_writer "invalid trial metadata"; return 1 ;;
        esac
    fi
    recover || return 1
    if [ -f "${TRIAL}" ] && [ "$(cat "${TRIAL}" 2>/dev/null)" -ge 2 ] 2>/dev/null; then
        mark_log
        LOG_SIZE=0 # Quote the end of the log from the launches cut short.
        go_back interrupted "" || return 1
    fi
    if [ ! -f "${TRIAL}" ] && [ -f "$STAGED/staged.json" ]; then
        install_update || return 1
        [ -z "$(journal_job)" ] || return 1
    fi
    return 0
}

# On trial: removes the trial once Verso creates the started marker, or
# stops Verso if it hasn't after START_TIMEOUT seconds.
watch_start() {
    trap - EXIT INT TERM HUP USR1 USR2
    i=0
    while kill -0 "${VERSO_PID}" 2>/dev/null; do
        if [ -f "${STARTED}" ]; then
            rm -f "${TRIAL}"
            sync
            log "the new version has started"
            exit 0
        fi
        if [ "${i}" -ge "${START_TIMEOUT}" ]; then
            log "the new version hasn't started after ${START_TIMEOUT} s; stopping it"
            : >"${HUNG}"
            kill -TERM "${VERSO_PID}" 2>/dev/null
            sleep 5
            kill -KILL "${VERSO_PID}" 2>/dev/null
            exit 0
        fi
        sleep 1
        i=$((i + 1))
    done
}

# Signal number to name for standard Linux signals.
signal_name() {
    case "$1" in
        1) echo SIGHUP ;;
        2) echo SIGINT ;;
        3) echo SIGQUIT ;;
        4) echo SIGILL ;;
        5) echo SIGTRAP ;;
        6) echo SIGABRT ;;
        7) echo SIGBUS ;;
        8) echo SIGFPE ;;
        9) echo SIGKILL ;;
        10) echo SIGUSR1 ;;
        11) echo SIGSEGV ;;
        12) echo SIGUSR2 ;;
        13) echo SIGPIPE ;;
        14) echo SIGALRM ;;
        15) echo SIGTERM ;;
        31) echo SIGSYS ;;
        *) echo "SIG$1" ;;
    esac
}

# Runs Verso until it exits; RC is its exit status. A version on trial
# counts an attempt first (a power loss during it counts too).
run_verso() {
    startup_mark run-admission-enter
    admit_image "$APP_IMAGE" || { RC=1; return 1; }
    if [ -n "$DEFERRED_ADMISSION" ]; then
        DEFERRED_ADMISSION=
        idle_installation || { RC=1; refuse_writer "update state changed during startup"; return 1; }
    fi
    startup_mark run-admission-ready
    ON_TRIAL=no
    rm -f "${STARTED}" "${HUNG}"
    if [ -f "${TRIAL}" ]; then
        ON_TRIAL=yes
        ATTEMPTS="$(cat "${TRIAL}" 2>/dev/null)"
        case "${ATTEMPTS}" in '' | *[!0-9]*) ATTEMPTS=1 ;; esac
        ATTEMPTS=$((ATTEMPTS + 1))
        write_file "$TRIAL" "$ATTEMPTS" || {
            log "could not record trial attempt; keeping installed files for recovery"
            RC=1
            return 1
        }
        log "trying the new version (attempt ${ATTEMPTS})"
    fi
    mark_log
    VER="$(installed_version)"
    START_EPOCH="$(date +%s 2>/dev/null || echo 0)"
    log "starting Verso${VER:+ (${VER})}"
    VERSO_LOG_START="$(stat -c %s "${LOG}" 2>/dev/null || echo 0)"
    startup_mark app-spawn
    "$VERIFIED" --run-writer >>"${LOG}" 2>&1 &
    VERSO_PID=$!
    if [ "${ON_TRIAL}" = yes ]; then
        watch_start 9>&- &
        WATCHER=$!
    fi
    # If we're asked to stop, pass it on to Verso and wait for it to finish, so
    # the device's UI never comes back while Verso is still drawing.
    trap 'kill -TERM "${VERSO_PID}" 2>/dev/null' INT TERM HUP
    while :; do
        wait "${VERSO_PID}"
        RC=$?
        kill -0 "${VERSO_PID}" 2>/dev/null || break
    done
    trap 'exit 1' INT TERM HUP
    if [ -n "${WATCHER}" ]; then
        kill "${WATCHER}" 2>/dev/null
        wait "${WATCHER}" 2>/dev/null
        WATCHER=""
    fi
    VERSO_PID=""
    END_EPOCH="$(date +%s 2>/dev/null || echo 0)"
    ELAPSED=$((END_EPOCH - START_EPOCH))
    [ "${ELAPSED}" -lt 0 ] && ELAPSED=0
    VERSO_LOG_END="$(stat -c %s "${LOG}" 2>/dev/null || echo 0)"
    VERSO_OUT_BYTES=$((VERSO_LOG_END - VERSO_LOG_START))
    [ "${VERSO_OUT_BYTES}" -lt 0 ] && VERSO_OUT_BYTES=0
    EXIT_KIND=crash
    EXIT_SIG=""
    if [ "${RC}" -gt 128 ] && [ "${RC}" -le 192 ]; then
        EXIT_SIG="$(signal_name $((RC - 128)))"
    fi
    case "${RC}" in
        0 | "${EXIT_INSTALL}" | "${EXIT_GO_BACK}" | "${EXIT_RESTART}" | "${EXIT_PASSCODE}")
            EXIT_KIND=bye
            ;;
        "${EXIT_UNSUPPORTED}")
            EXIT_KIND=unsupported
            ;;
        *)
            if tail -c +"$((LOG_SIZE + 1))" "${LOG}" 2>/dev/null | grep -E -q 'panicked at|panic:'; then
                EXIT_KIND=panic
            fi
            ;;
    esac
    if [ -n "${EXIT_SIG}" ]; then
        EXIT_DESC="${EXIT_KIND} (${EXIT_SIG}, code ${RC})"
    else
        EXIT_DESC="${EXIT_KIND} (code ${RC})"
    fi
    log "Verso ended: ${EXIT_DESC} (after ${ELAPSED}s, ${VERSO_OUT_BYTES}B logged)"
    if [ "${EXIT_KIND}" = crash ] || [ "${EXIT_KIND}" = panic ]; then
        [ -n "${EXIT_SIG}" ] && probe_crash_context
        if [ -f "${APP_DIR}/tools/report.sh" ]; then
            CRASH_FILE="$(VERSO_STORAGE_ROOT="${ROOT}" sh "${APP_DIR}/tools/report.sh" crash "${EXIT_DESC}" 2>>"${LOG}")"
            [ -n "${CRASH_FILE}" ] && log "saved crash report: ${CRASH_FILE}"
        fi
    fi
    # Verso said on screen why it can't run here. Save the hardware facts and
    # leave the message up long enough to read before the device's UI returns.
    if [ "${EXIT_KIND}" = unsupported ]; then
        save_report
        sleep "${REFUSAL_WAIT}"
    fi
    return 0
}

# Says if the session before this one had no end, and whether the device has
# restarted since (a forced restart or an empty battery, not just a launcher
# that was killed). Leaves the same marker for the next launch.
note_last_session() {
    boot=""
    read -r boot 2>/dev/null <"${BOOT_ID}"
    if [ -f "${RUNNING}" ]; then
        last_boot="" last_start=""
        read -r last_boot last_start 2>/dev/null <"${RUNNING}"
        since="unknown whether the ${DEVICE} restarted since"
        if [ -n "${boot}" ] && [ -n "${last_boot}" ]; then
            since="the ${DEVICE} has restarted since"
            [ "${boot}" = "${last_boot}" ] && since="the ${DEVICE} hasn't restarted since"
        fi
        log "the last session, started ${last_start:-at an unknown time}, has no end; ${since}"
    fi
    echo "${boot:-unknown} $(now)" 2>/dev/null >"${RUNNING}"
}

# Runs Verso until it ends for good: again after an update, going back or
# Restart to apply, and goes back from a new version that didn't start. RC is
# the last exit status.
run_loop() {
    RUNS=0
    while :; do
        run_verso || break
        RUNS=$((RUNS + 1))
        if [ "${ON_TRIAL}" = yes ] && [ -f "${TRIAL}" ]; then
            if [ -f "${STARTED}" ]; then
                rm -f "${TRIAL}"
            else
                REASON=exit
                [ -f "${HUNG}" ] && REASON=hang
                log "the new version didn't start"
                go_back "${REASON}" "${RC}" || break
                continue
            fi
        fi
        # Each one waited for the reader to unlock the device, so not a loop.
        if [ "${RC}" = "${EXIT_PASSCODE}" ]; then
            RUNS=$((RUNS - 1))
            unlock_with_device_ui && continue
            break
        fi
        # Restarts are for updates, going back and Restart to apply; never loop
        # on their own.
        [ "${RUNS}" -lt 8 ] || break
        case "${RC}" in
            "${EXIT_INSTALL}")
                if install_update; then
                    [ -z "$(journal_job)" ] && continue
                else
                    log "no admissible update to install"
                fi
                ;;
            "${EXIT_GO_BACK}")
                mark_log
                go_back requested "" && continue
                ;;
            "${EXIT_RESTART}")
                # Verso saved nothing on the way out, so it reads data edited
                # by hand (over Wi-Fi transfer) when it starts again.
                log "restarting Verso"
                continue
                ;;
        esac
        break
    done
    if [ -n "$REFUSED" ]; then RC=1; fi
}
