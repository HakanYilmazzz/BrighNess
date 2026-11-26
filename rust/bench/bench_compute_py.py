# Python tarafının hesaplama mikro-ölçümleri (Rust'taki --bench-compute ile aynı işler)
import os, sys, time, types, importlib.util, importlib.machinery, tempfile
from datetime import datetime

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

from PyQt6.QtWidgets import QApplication
app = QApplication(sys.argv)
tray = types.SimpleNamespace(window=types.SimpleNamespace(monitor_controls=[], current_mode='auto'))
create_icon = mod.SystemTrayApp.create_icon

lat, lon, tz = 39.6484, 27.8826, 3.0
t = datetime(2026, 10, 26, 13, 20, 5)
date = t.date()

def bench(name, iters, fn):
    for _ in range(max(1, iters // 10)):
        fn()
    t0 = time.perf_counter()
    for _ in range(iters):
        fn()
    ns = (time.perf_counter() - t0) / iters * 1e9
    print(f"{name} {ns:.0f}")

bench('auto_brightness', 20_000, lambda: mod.get_offline_solar_brightness(lat, lon, tz, 10, t))
bench('sun_times (1440 dakika taramasi)', 200, lambda: mod.sun_times(date, lat, lon, tz))
bench('gun_egrisi (145 nokta)', 200, lambda: mod.day_curve(date, lat, lon, tz, 10))
bench('tepsi_ikonu_cizimi (32x32)', 200, lambda: create_icon(tray, 78, 'auto'))
