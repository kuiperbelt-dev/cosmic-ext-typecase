# The app in a virtual desktop (vdesk) with a home folder of its own. Source it, then call gui_start WxH [SCALE] [THEME].
# Nothing here touches the live desktop or the user's fonts.

GUI_REPO=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
BIN=${BIN:-$GUI_REPO/target/release/cosmic-ext-typecase}
export VDESK_NAME=${VDESK_NAME:-typecase}

gdie() { echo "$(date +%H:%M:%S) FAIL: $*" >&2; exit 1; }

gui_start() { # WxH [SCALE] [dark|light]
    unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS
    [ -x "$BIN" ] || gdie "build first: cargo build --release"
    WORK=$(mktemp -d "${TMPDIR:-/tmp}/typecase-gui.XXXXXX")
    trap gui_stop EXIT
    export HOME_OF_APP=$WORK/home
    local own=$HOME_OF_APP/.local/share/fonts/typecase f
    mkdir -p "$own" "$HOME_OF_APP/.config/cosmic/com.system76.CosmicTheme.Mode/v1"
    [ "${3:-dark}" = dark ] && printf true > "$HOME_OF_APP/.config/cosmic/com.system76.CosmicTheme.Mode/v1/is_dark" \
        || printf false > "$HOME_OF_APP/.config/cosmic/com.system76.CosmicTheme.Mode/v1/is_dark"
    if [ "${SQUARE:-}" = 1 ]; then
        local c d
        for c in Dark Light; do
            d=$HOME_OF_APP/.config/cosmic/com.system76.CosmicTheme.$c/v1
            mkdir -p "$d"
            printf '(radius_0: (0.0,0.0,0.0,0.0), radius_xs: (2.0,2.0,2.0,2.0), radius_s: (2.0,2.0,2.0,2.0), radius_m: (2.0,2.0,2.0,2.0), radius_l: (2.0,2.0,2.0,2.0), radius_xl: (2.0,2.0,2.0,2.0))' > "$d/corner_radii"
        done
    fi
    # The fonts "added by the user": FONTS is a folder of them.
    if [ -n "${FONTS:-}" ]; then cp "$FONTS"/*.[to]tf "$own/"; fi
    vdesk start "$1" > /dev/null || gdie "vdesk did not start"
    VD=1
    pointer_start "${1%x*}" "${1#*x}"
    [ "${2:-1}" = 1 ] || vdesk sh swaymsg output HEADLESS-1 scale "$2" > /dev/null
}

gui_app() { # ARGS...
    vdesk run env HOME="$HOME_OF_APP" XDG_CONFIG_HOME="$HOME_OF_APP/.config" XDG_DATA_HOME="$HOME_OF_APP/.local/share" \
        XDG_CACHE_HOME="$HOME_OF_APP/.cache" XDG_STATE_HOME="$HOME_OF_APP/.local/state" KUIPERBELT_LOG=stderr "$BIN" "$@" > /dev/null
}

gui_stop() {
    [ -n "${POINTER:-}" ] && { exec 7>&-; kill "$POINTER" 2> /dev/null; }
    [ "${VD:-}" = 1 ] && vdesk stop > /dev/null 2>&1
    [ -n "${WORK:-}" ] && rm -rf "$WORK"
}

shot() { vdesk shot "$1" > /dev/null; }
keys() { vdesk key "$@" > /dev/null; sleep 0.3; }
chord() { vdesk sh wtype -M "$1" -k "$2" -m "$1" > /dev/null; sleep 0.3; }
typed() { vdesk type "$1" > /dev/null; sleep 0.5; }
# The pointer, through tools/vinput.py. Places are in device pixels of the virtual screen.
pointer_start() { # W H
    local env=$XDG_RUNTIME_DIR/vdesk-$VDESK_NAME/env sock
    sock=$XDG_RUNTIME_DIR/$(sed -n 's/^WAYLAND_DISPLAY=//p' "$env")
    mkfifo "$WORK/in"
    python3 -I "$GUI_REPO/tools/vinput.py" "$sock" "$1" "$2" < "$WORK/in" > "$WORK/out" 2>&1 &
    POINTER=$!
    exec 7> "$WORK/in"
}
point() { echo "move $1 $2" >&7; sleep 0.25; }
click() { point "$1" "$2"; echo down >&7; echo up >&7; sleep 0.4; }
scroll() { echo "scroll $1" >&7; sleep 0.4; }
