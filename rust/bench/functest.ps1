# Rust sürümünün etkileşim testi: popup'a sahte fare iletileri gönderir, ayar dosyasını kontrol eder
$ErrorActionPreference = 'Stop'
$sp = 'C:\Users\ikista\AppData\Local\Temp\claude\d3d878b0cb7d77e1\a7effa06-2ea7-4a9b-afb2-cdfca2d06f3a\scratchpad'
$exe = 'C:\Users\ikista\Desktop\projects\brits\rust\target\release\brits.exe'
$cfg = Join-Path $sp 'cfg_func'
Remove-Item $cfg -Recurse -Force -ErrorAction SilentlyContinue

Add-Type -TypeDefinition @'
using System; using System.Text; using System.Runtime.InteropServices;
public class W2 {
  public delegate bool EP(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EP cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
}
'@ -ErrorAction SilentlyContinue

function Find-Popup([int]$procId) {
  $script:hit = [IntPtr]::Zero
  [W2]::EnumWindows({ param($h, $l)
    $p = 0; [void][W2]::GetWindowThreadProcessId($h, [ref]$p)
    if ($p -eq $procId) { $sb = New-Object Text.StringBuilder 64; [void][W2]::GetClassName($h, $sb, 64); if ($sb.ToString() -eq 'BritsRsPopup') { $script:hit = $h } }
    $true }, [IntPtr]::Zero) | Out-Null
  return $script:hit
}
function Mk([int]$x, [int]$y) { [IntPtr](($y -shl 16) -bor ($x -band 0xFFFF)) }
function Click($h, $x, $y) { [void][W2]::PostMessage($h, 0x0201, [IntPtr]1, (Mk $x $y)); Start-Sleep -Milliseconds 80; [void][W2]::PostMessage($h, 0x0202, [IntPtr]0, (Mk $x $y)); Start-Sleep -Milliseconds 120 }
function Settings { Start-Sleep -Milliseconds 900; Get-Content (Join-Path $cfg 'settings.json') -Raw -Encoding UTF8 | ConvertFrom-Json }
function Check($ok, $msg) { if ($ok) { "OK   $msg" } else { "HATA $msg"; $script:failed = $true } }
$script:failed = $false

$p = Start-Process -FilePath $exe -ArgumentList @('--no-hw-write', '--config-dir', $cfg) -PassThru
Start-Sleep -Seconds 2
& $exe --config-dir $cfg --show
Start-Sleep -Seconds 1
$h = Find-Popup $p.Id
Check ($h -ne [IntPtr]::Zero) 'popup penceresi bulundu'
Check ([W2]::IsWindowVisible($h)) 'popup gorunur'

# Gece düğmesi (96 dpi: x~182, y~43) -> mod gece
Click $h 182 43
$s = Settings
Check ($s.mode -eq 'gece') "Gece dugmesi: mod = $($s.mode)"

# Gündüz düğmesi (x~281)
Click $h 281 43
$s = Settings
Check ($s.mode -eq 'gunduz') "Gunduz dugmesi: mod = $($s.mode)"

# Güneş düğmesi (x~82)
Click $h 82 43
$s = Settings
Check ($s.mode -eq 'auto') "Gunes dugmesi: mod = $($s.mode)"

# 1. kaydırıcı: yaklaşık %50 (x=182, y=180) -> özel mod
Click $h 182 180
$s = Settings
$vals = @($s.custom_values.PSObject.Properties | ForEach-Object { $_.Value })
Check ($s.mode -eq 'custom') "Kaydirici: mod = $($s.mode)"
Check (($vals | Where-Object { [math]::Abs($_ - 50) -le 2 }).Count -ge 1) "Kaydirici degeri ~50: $($vals -join ', ')"
$before = ($vals | Where-Object { [math]::Abs($_ - 50) -le 2 } | Select-Object -First 1)

# tekerlek: +3 (WM_MOUSEWHEEL, delta=+120); fare konumu ekran koordinatı olarak gönderilir
$rc = New-Object W2+RECT; [void][W2]::GetWindowRect($h, [ref]$rc)
$sx = $rc.L + 182; $sy = $rc.T + 180
[void][W2]::PostMessage($h, 0x020A, [IntPtr](120 -shl 16), [IntPtr](($sy -shl 16) -bor ($sx -band 0xFFFF)))
$s = Settings
$vals2 = @($s.custom_values.PSObject.Properties | ForEach-Object { $_.Value })
Check (($vals2 | Where-Object { $_ -eq ($before + 3) }).Count -ge 1) "Tekerlek +3: $before -> $($vals2 -join ', ')"

# Esc ile kapat
[void][W2]::PostMessage($h, 0x0100, [IntPtr]0x1B, [IntPtr]0)
Start-Sleep -Milliseconds 300
Check (-not [W2]::IsWindowVisible($h)) 'Esc popupu kapatti'

& $exe --config-dir $cfg --quit
Start-Sleep -Seconds 1
Check (-not (Get-Process -Id $p.Id -ErrorAction SilentlyContinue)) 'temiz kapandi'
$log = Get-Content (Join-Path $cfg 'app.log') -Encoding UTF8
Check (($log | Select-String 'kapand').Count -ge 1) 'gunluge kapanis yazildi'
Check (-not ($log | Select-String 'ERROR|WARNING')) 'gunlukte hata/uyari yok'
if ($script:failed) { "`nBAZI KONTROLLER BASARISIZ" } else { "`nTUM ETKILESIM TESTLERI GECTI" }
