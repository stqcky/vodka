#!/usr/bin/env bash
set -euo pipefail
# shellcheck source=linux/common.sh
source "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"

mode=play
print_env=0
game=
while (($#)); do
    case $1 in
        --dry-run|--config)
            [[ $mode == play ]] || die 'Choose either --dry-run or --config.'
            mode=${1#--} ;;
        --print-env) print_env=1 ;;
        -h|--help)
            echo 'Usage: bash linux/run.sh [--print-env] [--dry-run] GAME_EXE_OR_DIR [-- vodka run options...]'
            echo '       bash linux/run.sh [--print-env] --config'
            echo 'Only --print-env skips Wine/Proton. --dry-run loads the title and stops after import binding.'
            exit 0 ;;
        --) shift; break ;;
        -*) die "Unknown option $1. Put vodka run options after --." ;;
        *) [[ -z $game ]] || die 'Pass one game path.'; game=$1 ;;
    esac
    shift
done

if [[ $mode == config ]]; then
    [[ -z $game && $# == 0 ]] || die '--config takes no game path or additional arguments.'
    args=(config)
else
    # Only the wrapper controls execution. The second separator belongs to
    # clap and everything beyond it is a literal argument for the title.
    for arg in "$@"; do
        [[ $arg != -- ]] || break
        [[ $arg != --execute && $arg != --execute=* ]] || die 'Do not forward --execute. Omit --dry-run to play.'
    done
    game=${game:-${LARP_GAME_EXE:-}}
    [[ -n $game ]] || die 'Pass the game executable or folder, or set LARP_GAME_EXE.'
    if [[ -d $game ]]; then
        [[ -f $game/game_scarlett_master.exe ]] || game=$game/game
        game=$game/game_scarlett_master.exe
    fi
    [[ -f $game && -r $game ]] || die "Game executable missing or unreadable: $game"
    game=$(linux_path "$game")
    args=(run "$(wine_path "$game")")
    if [[ $mode == play ]]; then args+=(--execute); fi
    args+=("$@")
fi

preflight
export LARP_DATA_DIR LARP_CACHE_DIR LARP_SHADER_REPLACE
LARP_DATA_DIR=$(wine_path "$data")
LARP_CACHE_DIR=$(wine_path "$cache")
LARP_SHADER_REPLACE=$(wine_path "$shaders")
# Explicit optional runtime folders and key bindings use Windows paths
# inside the CLI. Keep already translated Windows overrides intact.
extra_paths=()
for key in LARP_FSR_PATH LARP_DLSS_PATH LARP_STREAMLINE_DIR LARP_XESS_PATH LARP_SDL_PATH LARP_MODS_DIR LARP_MNK_BINDINGS; do
    value=${!key:-}
    [[ $value == /* ]] || continue
    path=$(linux_path "$value")
    if [[ $key == LARP_MNK_BINDINGS ]]; then
        extra_paths+=("$(dirname -- "$path")")
    else
        extra_paths+=("$path")
    fi
    mapped=$(wine_path "$path")
    export "$key=$mapped"
done
# The log: vodka writes it (LARP_LOG_FILE) and this wrapper streams it
# here, since Proton shows the process's own output in a console window.
# LARP_LOG_FILE= (empty) turns the file off; a Windows path is kept as is.
log=
if [[ -z ${LARP_LOG_FILE+set} ]]; then
    log=$data/vodka.log
elif [[ $LARP_LOG_FILE == /* ]]; then
    log=$(linux_path "$LARP_LOG_FILE")
    extra_paths+=("$(dirname -- "$log")")
fi
if [[ -n $log ]]; then
    LARP_LOG_FILE=$(wine_path "$log")
    export LARP_LOG_FILE
fi
export VKD3D_CONFIG=${VKD3D_CONFIG-pipeline_library_app_cache}
# Radeon: prefer Mesa's RADV when several AMD Vulkan drivers are installed.
# Other GPUs ignore this variable.
export AMD_VULKAN_ICD=${AMD_VULKAN_ICD:-RADV}
# Opt-in: give vkd3d-proton's copy queue a real RADV transfer queue
# (LarpCity #498 reported about half the frame time on an RX 7900 XTX).
if [[ ${LARP_RADV_TRANSFER_QUEUE:-0} == 1 ]]; then
    case ",${RADV_EXPERIMENTAL:-}," in
        *,transfer_queue,*) ;;
        ,,) export RADV_EXPERIMENTAL=transfer_queue ;;
        *) export RADV_EXPERIMENTAL="$RADV_EXPERIMENTAL,transfer_queue" ;;
    esac
fi
# Radeon with Resizable BAR (Smart Access Memory): RADV then puts command
# buffers in the card's memory, and vkd3d-proton's command allocators keep
# them at the largest size they reached. The layer's large frames grew that
# to 6-7 GB in under an hour, past a 16 GB card's budget, and the frame rate
# fell to about 11 fps. `nosam` keeps them in the PC's memory (same frame rate
# measured). LARP_RADV_SAM=1 leaves RADV's choice.
if [[ ${LARP_RADV_SAM:-0} != 1 ]]; then
    case ",${RADV_PERFTEST:-}," in
        *,nosam,*) ;;
        ,,) export RADV_PERFTEST=nosam ;;
        *) export RADV_PERFTEST="$RADV_PERFTEST,nosam" ;;
    esac
fi
if [[ $runner == proton ]]; then
    export STEAM_COMPAT_INSTALL_PATH=${STEAM_COMPAT_INSTALL_PATH:-$bin}
    expose_paths "$bin" "$shaders" "$data" "$cache" "$WINEPREFIX" "${extra_paths[@]}"
    if [[ -n $game ]]; then expose_paths "$(dirname -- "$game")"; fi
else
    export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:+$WINEDLLOVERRIDES;}d3d12,d3d12core,dxgi=n"
fi
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:+$WINEDLLOVERRIDES;}d3dcompiler_47=n"
# Pass a Windows path to avoid GE-Proton routing the CLI via a GUI shim
# which loses stdout and the process exit status.
cmd=("$command_path" "$(wine_path "$bin/vodka.exe")" "${args[@]}")
if ((print_env)); then
    printf 'Runner=%s\nWINEPREFIX=%s\nLARP_DATA_DIR=%s\nLARP_CACHE_DIR=%s\nLARP_SHADER_REPLACE=%s\n' \
        "$runner" "$WINEPREFIX" "$LARP_DATA_DIR" "$LARP_CACHE_DIR" "$LARP_SHADER_REPLACE"
    if [[ $runner == proton ]]; then printf 'PROTONPATH=%s\n' "$PROTONPATH"; fi
    if [[ -n ${LARP_FSR_PATH:-} ]]; then printf 'LARP_FSR_PATH=%s\n' "$LARP_FSR_PATH"; fi
    if [[ -n ${RADV_EXPERIMENTAL:-} ]]; then printf 'RADV_EXPERIMENTAL=%s\n' "$RADV_EXPERIMENTAL"; fi
    if [[ -n ${RADV_PERFTEST:-} ]]; then printf 'RADV_PERFTEST=%s\n' "$RADV_PERFTEST"; fi
    if [[ -n ${LARP_LOG_FILE:-} ]]; then printf 'LARP_LOG_FILE=%s\n' "$LARP_LOG_FILE"; fi
    printf '%q ' "${cmd[@]}"
    printf '\n'
    exit 0
fi
mkdir -p -- "$data" "$cache" "$WINEPREFIX"
cd -- "$data"
if [[ -z $log || ${LARP_LOG_TAIL:-1} == 0 ]]; then
    exec "${cmd[@]}"
fi
mkdir -p -- "$(dirname -- "$log")"
: > "$log"
tail -n +1 -F -- "$log" 2>/dev/null &
tail_pid=$!
rc=0
"${cmd[@]}" || rc=$?
# Let tail print the last lines before it stops.
sleep 1
kill "$tail_pid" 2>/dev/null || true
wait "$tail_pid" 2>/dev/null || true
printf 'vodka log: %s\n' "$log" >&2
exit "$rc"
