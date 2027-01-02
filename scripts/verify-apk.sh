#!/usr/bin/env bash
# Verify the exact installable APK, including native dependencies brought in by AARs.
set -euo pipefail
cd "$(dirname "$0")/.."
apk=${1:-android/app/build/outputs/apk/debug/app-debug.apk}
tools="${ANDROID_HOME:?Set ANDROID_HOME}/build-tools/35.0.0"
"$tools/apksigner" verify --verbose --print-certs "$apk"
"$tools/zipalign" -c -P 16 4 "$apk"
"$tools/aapt" dump badging "$apk" | grep -E '^(package:|sdkVersion:|targetSdkVersion:|native-code:|launchable-activity:)'
python3 - "$apk" "$tools/aapt" <<'PY'
import struct
import subprocess
import sys
import tomllib
import zipfile
from pathlib import Path

apk, aapt = sys.argv[1:]
version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
info = subprocess.check_output([aapt, "dump", "badging", apk], text=True)
for field in ("package: name='org.nativetavern.app.debug'", "sdkVersion:'28'", f"versionName='{version}-debug'",
              "launchable-activity: name='org.nativetavern.app.MainActivity'"):
    if field not in info:
        raise SystemExit(f"Missing package attribute {field}")
if "application-debuggable" not in info:
    raise SystemExit("Expected an isolated debuggable application")

with zipfile.ZipFile(apk) as z:
    names = z.namelist()
    assets = {name for name in names if name.startswith("assets/")}
    expected_assets = {"assets/helper.js"}
    if assets != expected_assets:
        raise SystemExit(f"Unexpected packaged assets: {sorted(assets)}")
    bundled_data = [name for name in names if name.lower().endswith((".db", ".sqlite", ".sqlite3", ".log"))]
    if bundled_data:
        raise SystemExit(f"Database or log files must not be packaged: {bundled_data}")
    helper = Path("android/app/src/main/assets/helper.js")
    if z.read("assets/helper.js") != helper.read_bytes():
        raise SystemExit("Bundled helper.js is empty or stale")
    print("Verified clean package assets with no sample fixtures, databases or logs")
    for abi, machine in (("arm64-v8a", 183), ("x86_64", 62), ("armeabi-v7a", 40)):
        prefix = f"lib/{abi}/"
        libraries = {name for name in z.namelist() if name.startswith(prefix) and name.endswith(".so")}
        for required in ("libnative_tavern.so", "libjnidispatch.so"):
            if prefix + required not in libraries:
                raise SystemExit(f"Missing {prefix}{required}")
        for path in sorted(libraries):
            elf = z.read(path)
            if elf[:4] != b"\x7fELF" or struct.unpack_from("<H", elf, 18)[0] != machine:
                raise SystemExit(f"Invalid ABI {path}")
            if machine != 40:
                offset = struct.unpack_from("<Q", elf, 32)[0]
                step, count = struct.unpack_from("<HH", elf, 54)
                segments = [struct.unpack_from("<IIQQQQQQ", elf, offset + i * step) for i in range(count)]
                loads = [s for s in segments if s[0] == 1]
                if not loads or any(s[-1] < 16384 or (s[2] - s[3]) % 16384 for s in loads):
                    raise SystemExit(f"Missing 16 KiB alignment {path}")
            print(f"Verified {path} ({len(elf)} bytes)")
PY
sha256sum "$apk"
