# Rust ve Python güneş hesabını rastgele girdilerle karşılaştırır
import sys, os, random, subprocess, types, importlib.util, importlib.machinery, tempfile
from datetime import datetime

exe = sys.argv[1]
N = int(sys.argv[2]) if len(sys.argv) > 2 else 5000

os.environ['APPDATA'] = tempfile.mkdtemp()
os.environ['QT_QPA_PLATFORM'] = 'offscreen'
fake = types.ModuleType('screen_brightness_control')
fake.list_monitors = lambda: []
fake.get_brightness = lambda display=None: [50]
fake.set_brightness = lambda v, display=None: None
sys.modules['screen_brightness_control'] = fake
loader = importlib.machinery.SourceFileLoader('brightness', r'C:\Users\ikista\Desktop\projects\brits\brightness.pyw')
spec = importlib.util.spec_from_loader('brightness', loader)
mod = importlib.util.module_from_spec(spec); loader.exec_module(mod)

random.seed(20261126)
rows, expected = [], []
places = [(39.6484, 27.8826, 3.0), (41.0, 29.0, 3.0), (51.5, -0.12, 0.0), (-33.9, 151.2, 11.0),
          (64.1, -21.9, 0.0), (0.0, 0.0, 0.0), (35.7, 139.7, 9.0), (-54.8, -68.3, -3.0)]
for _ in range(N):
    y = random.choice([2024, 2025, 2026, 2027, 2028])
    m = random.randint(1, 12)
    d = random.randint(1, [31, 29 if y % 4 == 0 else 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1])
    h, mi, s = random.randint(0, 23), random.randint(0, 59), random.randint(0, 59)
    lat, lon, tz = random.choice(places)
    floor = random.choice([0, 5, 10, 20, 30])
    rows.append(f"{y} {m} {d} {h} {mi} {s} {lat} {lon} {tz} {floor}")
    now = datetime(y, m, d, h, mi, s)
    alt = mod.solar_altitude(now, lat, lon, tz)
    expected.append((alt, mod.altitude_to_brightness(alt, floor)))

res = subprocess.run([exe, '--solar-batch'], input='\n'.join(rows) + '\n', capture_output=True, text=True)
lines = res.stdout.strip().splitlines()
assert len(lines) == N, f'Rust {len(lines)} satir dondurdu, {N} beklendi. stderr={res.stderr[:200]}'

max_alt_diff, bright_diff = 0.0, 0
for (alt_py, b_py), line in zip(expected, lines):
    alt_rs, b_rs = line.split()
    max_alt_diff = max(max_alt_diff, abs(alt_py - float(alt_rs)))
    if b_py != int(b_rs):
        bright_diff += 1
print(f'ornek sayisi         : {N}')
print(f'en buyuk yukseklik farki: {max_alt_diff:.3e} derece')
print(f'parlaklik farkli olan : {bright_diff}')
assert max_alt_diff < 1e-9 and bright_diff == 0
print('SAYISAL OLARAK AYNI')
