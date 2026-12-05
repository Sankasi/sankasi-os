#!/usr/bin/env bash
# pc3-px.sh (BL4275): shell side of pc3_px.py. Source it after setting SCRIPT_DIR (the tools/pc3 directory); it never hard-codes the scale.
#   px_scale                      the output scale, read from the inspect socket (or INSPECT_JSON for tests)
#   px_logical_size               "W H" of the logical desktop
#   px_device X Y                 "dx dy": the device units sk-click.py wants for a LOGICAL point (what inspect and desk-state report)
#   px_shot X Y [W H]             the screenshot (grim) px of a logical point or rect
#   px_click X Y / px_move X Y    click / move to a LOGICAL point
#   px_device_from_shot X Y       device units for a screenshot / X11 (xdotool) coordinate
#   px_drag X1 Y1 X2 Y2 [MS]      drag between two LOGICAL points
# PX_SK_CLICK (default $SCRIPT_DIR/sk-click.py) is the injector; PX_PY the converter.
PX_PY="${PX_PY:-${SCRIPT_DIR:?pc3-px.sh: set SCRIPT_DIR first}/pc3_px.py}"
# the injector is its own variable: a script may point $CLICK at pc3-click.py (logical positions); px_* convert themselves and must reach sk-click.py
PX_INJECT="${PX_SK_CLICK:-${SCRIPT_DIR}/sk-click.py}"
px_scale()        { python3 -I "$PX_PY" scale; }
px_logical_size() { python3 -I "$PX_PY" logical-size; }
px_device()       { python3 -I "$PX_PY" device "$1" "$2"; }
px_shot()         { python3 -I "$PX_PY" shot "$@"; }
px_device_from_shot() { python3 -I "$PX_PY" device-from-shot "$1" "$2"; }
px_from_shot()    { python3 -I "$PX_PY" from-shot "$1" "$2"; }
px_click() {
    local d; d=$(px_device "$1" "$2") || return 1
    python3 -I "$PX_INJECT" click $d
}
px_move() {
    local d; d=$(px_device "$1" "$2") || return 1
    python3 -I "$PX_INJECT" move $d
}
px_drag() {
    local a b; a=$(px_device "$1" "$2") || return 1; b=$(px_device "$3" "$4") || return 1
    python3 -I "$PX_INJECT" drag $a $b ${5:+"$5"}
}
