"""Usage: python3 make_icon.py couch-runners.ico

Draw the Couch Runners icon (a checkered flag on a pole) and write a multi-size .ico."""
import math, struct, sys, zlib

DARK = (0x10, 0x18, 0x22)
GOLD = (0xff, 0xd2, 0x3f)
WHITE = (0xff, 0xfd, 0xf3)

def shade(px, py, n):
    x, y = px / n, py / n
    if 0.10 <= x <= 0.20 and 0.06 <= y <= 0.96:
        return GOLD
    wave = 0.05 * math.sin((x - 0.2) * 9)
    fy = y - wave
    if 0.20 < x <= 0.95 and 0.10 <= fy <= 0.66:
        if x > 0.91 or fy < 0.14 or fy > 0.62:
            return DARK
        return WHITE if (int((x - 0.20) / 0.178) + int((fy - 0.14) / 0.16)) % 2 else DARK
    return None

def render(n, ss=4):
    rows = []
    for y in range(n):
        row = []
        for x in range(n):
            acc = [0, 0, 0, 0]
            for sy in range(ss):
                for sx in range(ss):
                    c = shade(x + (sx + 0.5) / ss, y + (sy + 0.5) / ss, n)
                    if c:
                        acc[0] += c[0]; acc[1] += c[1]; acc[2] += c[2]; acc[3] += 255
            a = acc[3] // (ss * ss)
            row.append((acc[0] * 255 // acc[3], acc[1] * 255 // acc[3], acc[2] * 255 // acc[3], a) if a else (0, 0, 0, 0))
        rows.append(row)
    return rows

def png(rows):
    n = len(rows)
    raw = b''.join(b'\0' + bytes(v for p in r for v in p) for r in rows)
    chunk = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', n, n, 8, 6, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b'')

def dib(rows):
    n = len(rows)
    hdr = struct.pack('<IiiHHIIiiII', 40, n, n * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    px = b''.join(bytes(v for (r, g, b, a) in row for v in (b, g, r, a)) for row in reversed(rows))
    mask = b'\0' * (((n + 31) // 32) * 4 * n)
    return hdr + px + mask

sizes = [16, 20, 24, 32, 40, 48, 64, 256]
imgs = []
for n in sizes:
    rows = render(n, 4 if n <= 64 else 2)
    imgs.append((n, png(rows) if n >= 256 else dib(rows)))
out = struct.pack('<HHH', 0, 1, len(imgs))
offset = 6 + 16 * len(imgs)
for n, data in imgs:
    out += struct.pack('<BBBBHHII', n % 256, n % 256, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
out += b''.join(d for _, d in imgs)
open(sys.argv[1], 'wb').write(out)
