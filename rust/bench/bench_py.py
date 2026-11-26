# Python (PyQt6) sürümünü ölçüm için çalıştırır: donanıma YAZMAZ (okuma gerçek), ayrı ayar klasörü, ayrı tekil-çalışma anahtarı.
# Kullanım: pythonw bench_py.py <hazir_isaret_dosyasi> <ttl_ms>
import os, sys, time, importlib.util, importlib.machinery, tempfile

marker, ttl = sys.argv[1], int(sys.argv[2])
os.environ['APPDATA'] = os.path.join(tempfile.gettempdir(), 'brits_bench_py_cfg')
os.makedirs(os.environ['APPDATA'], exist_ok=True)

import screen_brightness_control as sbc
sbc.set_brightness = lambda *a, **k: None            # donanıma yazma yok

loader = importlib.machinery.SourceFileLoader('brightness', r'C:\Users\ikista\Desktop\projects\brits\brightness.pyw')
spec = importlib.util.spec_from_loader('brightness', loader)
mod = importlib.util.module_from_spec(spec); loader.exec_module(mod)
mod.SINGLE_INSTANCE_KEY = 'ParlaklikKontrolBench'
mod.setup_logging()

from PyQt6.QtCore import QTimer

_orig = mod.BrightnessWindow.on_scanned
def _patched(self, monitors, values):
    _orig(self, monitors, values)
    if not os.path.exists(marker):                    # "hazır": tepsi kurulu ve ilk tarama bitti
        with open(marker, 'w') as f:
            f.write(str(int(time.time() * 1000)))
mod.BrightnessWindow.on_scanned = _patched

app = mod.SystemTrayApp()
QTimer.singleShot(ttl, app.quit_app)
app.run()
