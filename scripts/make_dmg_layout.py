#!/usr/bin/env python3
"""Write how Finder shows the disk image: a small window, the app on the left,
Applications on the right. Needs the package ds_store; run it only to change
the layout, the result is in the repository.

usage: scripts/make_dmg_layout.py packaging/macos/DS_Store
"""
import sys

from ds_store import DSStore

ICON_VIEW = {
    "viewOptionsVersion": 1,
    "arrangeBy": "none",
    "backgroundType": 0,  # Finder's own, light or dark
    "backgroundColorRed": 1.0,
    "backgroundColorGreen": 1.0,
    "backgroundColorBlue": 1.0,
    "gridOffsetX": 0.0,
    "gridOffsetY": 0.0,
    "gridSpacing": 100.0,
    "iconSize": 128.0,
    "labelOnBottom": True,
    "scrollPositionX": 0.0,
    "scrollPositionY": 0.0,
    "showIconPreview": False,
    "showItemInfo": False,
    "textSize": 13.0,
}
WINDOW = {
    "WindowBounds": "{{300, 300}, {540, 330}}",
    "ContainerShowSidebar": False,
    "ShowPathbar": False,
    "ShowSidebar": False,
    "ShowStatusBar": False,
    "ShowTabView": False,
    "ShowToolbar": False,
}

with DSStore.open(sys.argv[1], "w+") as layout:
    layout["."]["vSrn"] = ("long", 1)
    layout["."]["icvl"] = ("type", b"icnv")
    layout["."]["bwsp"] = WINDOW
    layout["."]["icvp"] = ICON_VIEW
    layout["Slyy Haven.app"]["Iloc"] = (140, 140)
    layout["Applications"]["Iloc"] = (400, 140)
