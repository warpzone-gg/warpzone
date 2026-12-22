#!/usr/bin/env python3
"""Stub frameworks and libraries for linking the macOS launcher without the
macOS SDK (which is only licensed for Apple hardware).

Each stub is a text-based dylib (.tbd) that carries the real install name, so
the binary loads the real framework on the Mac; the symbols themselves are
bound by name at run time (`-undefined dynamic_lookup`, flat lookup). One
symbol each that the launcher really uses is exported, so the linker keeps
every load command.

    tools/macos-stubs.py <dir>   ->  <dir>/Frameworks/*.framework, <dir>/lib/*.tbd
"""
import os
import sys

TARGETS = "[ x86_64-macos, arm64-macos ]"
# name -> (install name, a symbol the launcher's dependencies use from it)
FRAMEWORKS = {
    "AppKit": ("/System/Library/Frameworks/AppKit.framework/Versions/C/AppKit", "_NSApp"),
    "Foundation": ("/System/Library/Frameworks/Foundation.framework/Versions/C/Foundation", "_NSLog"),
    "CoreFoundation": ("/System/Library/Frameworks/CoreFoundation.framework/Versions/A/CoreFoundation", "_CFRelease"),
    "IOKit": ("/System/Library/Frameworks/IOKit.framework/Versions/A/IOKit", "_IOHIDManagerCreate"),
    "OpenGL": ("/System/Library/Frameworks/OpenGL.framework/Versions/A/OpenGL", "_CGLGetCurrentContext"),
    "ApplicationServices": ("/System/Library/Frameworks/ApplicationServices.framework/Versions/A/ApplicationServices", None),
    "CoreGraphics": ("/System/Library/Frameworks/CoreGraphics.framework/Versions/A/CoreGraphics", "_CGMainDisplayID"),
    "CoreVideo": ("/System/Library/Frameworks/CoreVideo.framework/Versions/A/CoreVideo", "_CVDisplayLinkCreateWithCGDisplay"),
    "Carbon": ("/System/Library/Frameworks/Carbon.framework/Versions/A/Carbon", None),
    "Security": ("/System/Library/Frameworks/Security.framework/Versions/A/Security", "_SecRandomCopyBytes"),
    "SystemConfiguration": ("/System/Library/Frameworks/SystemConfiguration.framework/Versions/A/SystemConfiguration", None),
}
LIBS = {
    "objc": ("/usr/lib/libobjc.A.dylib", "_objc_msgSend"),
    "iconv": ("/usr/lib/libiconv.2.dylib", "_iconv"),
}


def tbd(install, sym):
    syms = f"[ {sym} ]" if sym else "[ ]"
    out = f"--- !tapi-tbd\ntbd-version: 4\ntargets: {TARGETS}\ninstall-name: '{install}'\ncurrent-version: 1\n"
    if sym:
        out += f"exports:\n  - targets: {TARGETS}\n    symbols: {syms}\n"
    return out + "...\n"


def main():
    root = sys.argv[1]
    for name, (install, sym) in FRAMEWORKS.items():
        d = os.path.join(root, "Frameworks", f"{name}.framework")
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, f"{name}.tbd"), "w") as f:
            f.write(tbd(install, sym))
    os.makedirs(os.path.join(root, "lib"), exist_ok=True)
    for name, (install, sym) in LIBS.items():
        with open(os.path.join(root, "lib", f"lib{name}.tbd"), "w") as f:
            f.write(tbd(install, sym))


main()
