"""Check the D3D 10.1 (SM4.1) pipeline bytes are in the portable PE, not a source path."""
import re
import struct
import sys
from pathlib import Path

exe = Path(sys.argv[1]).read_bytes()
assert exe[:2] == b'MZ', 'Windows application header missing'
assert b'io.ymusic.windows.phone-follow' in exe and b'YMusicRust' in exe, 'Portable identity or data dir missing'
shaders = {}
for match in re.finditer(b'DXBC', exe):
    start = match.start()
    if start + 32 > len(exe):
        continue
    version, total, count = struct.unpack_from('<III', exe, start + 20)
    if version != 1 or not 1 <= count <= 24 or not 32 + 4 * count <= total <= len(exe) - start:
        continue
    for offset in struct.unpack_from(f'<{count}I', exe, start + 32):
        if not 32 <= offset <= total - 12:
            continue
        pos = start + offset
        if exe[pos:pos + 4] not in (b'SHDR', b'SHEX'):
            continue
        size, token = struct.unpack_from('<II', exe, pos + 4)
        if size < 4 or offset + 8 + size > total or token & 0xff != 0x41:
            continue
        stage = token >> 16
        if stage in (0, 1):
            shaders[exe[start + 4:start + 20]] = stage
assert len(shaders) >= 8 and set(shaders.values()) == {0, 1}, f'Precompiled SM4.1 shader set not found ({len(shaders)})'
print(f'Verified {len(shaders)} embedded Shader Model 4.1 programs, including pixel and vertex shaders.')
