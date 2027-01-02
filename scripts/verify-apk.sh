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
for field in ("package: name='org.nativetavern.app'", "sdkVersion:'28'", f"versionName='{version}'",
              "launchable-activity: name='org.nativetavern.app.MainActivity'"):
    if field not in info:
        raise SystemExit(f"Missing package attribute {field}")

with zipfile.ZipFile(apk) as z:
    samples = ("card.json", "ec-card.json", "book.json", "preset.json", "persona.json",
               "v2.json", "macro.json", "regex.json", "quick.json", "tide.js")
    assets = [Path("samples") / name for name in samples] + [Path("android/app/src/main/assets/helper.js")]
    for asset in assets:
        data = z.read("assets/" + asset.name)
        if not data or data != asset.read_bytes():
            raise SystemExit(f"Empty or stale asset {asset}")
    print(f"Verified {len(assets)} bundled assets")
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
