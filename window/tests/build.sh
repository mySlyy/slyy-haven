#!/bin/sh
# The window for GNUstep on Debian: build.sh <output>. For the tests only.
set -e
d=$(dirname "$0"); inc=$(dirname "$(dirname "$(find /usr/lib/gcc -name objc.h | head -1)")")
python3 "$d/gnustep.py" "$d/../main.m" > /tmp/window.m
clang $(gnustep-config --objc-flags) -I"$inc" -fno-objc-arc -fobjc-exceptions -Wno-deprecated-declarations \
  '-DLAUNCHCTL=@"/tmp/launchctl"' -c /tmp/window.m -o /tmp/window.o
clang /tmp/window.o -o "$1" $(gnustep-config --gui-libs)
