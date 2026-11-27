# Başlangıç süresi, bellek, boşta CPU ve popup açılış süresini ölçer (donanıma yazmaz).
# Kullanım: .\bench\bench.ps1 [-StartupRuns 5] [-IdleSeconds 30]
param([int]$StartupRuns = 5, [int]$IdleSeconds = 30)
$Which = 'rs'
$ErrorActionPreference = 'Stop'
$sp = Join-Path $env:TEMP 'brits_bench'; New-Item -ItemType Directory -Force $sp | Out-Null
$rsExe = (Join-Path $PSScriptRoot '..\target\release\brits.exe')
$pyw = 'C:\Program Files\Python314\pythonw.exe'
$harness = Join-Path $sp 'bench_py.py'

Add-Type -TypeDefinition @'
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public class BW {
  public delegate bool EP(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(EP cb, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("kernel32.dll")] public static extern bool QueryProcessCycleTime(IntPtr h, out ulong cycles);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  // Popup'ı tetikledikten sonra görünür bir popup penceresi çıkana kadar bekler; bulunduğu anın Stopwatch zaman damgasını döndürür
  public static long WaitPopup(uint pid, int timeoutMs) {
    long start = Stopwatch.GetTimestamp();
    while (Stopwatch.GetTimestamp() - start < Stopwatch.Frequency * timeoutMs / 1000) {
      bool found = false;
      EnumWindows((h, l) => {
        uint p; GetWindowThreadProcessId(h, out p);
        if (p == pid && IsWindowVisible(h)) { RECT r; GetWindowRect(h, out r); int w = r.R - r.L, hh = r.B - r.T;
          if (w >= 300 && w <= 800 && hh >= 200 && hh <= 1300) found = true; }
        return true; }, IntPtr.Zero);
      if (found) return Stopwatch.GetTimestamp();
      Thread.SpinWait(500);
    }
    return -1;
  }
}
'@ -ErrorAction SilentlyContinue

function Start-App([string]$tag, [int]$ttl = 4500) {
  $script:marker = Join-Path $sp "ready_$tag.txt"
  Remove-Item $script:marker -ErrorAction SilentlyContinue
  if ($Which -eq 'rs') {
    $cfg = Join-Path $sp "cfg_bench_rs_$tag"; Remove-Item $cfg -Recurse -Force -ErrorAction SilentlyContinue
    $script:logPath = Join-Path $cfg 'app.log'
    return Start-Process $rsExe -ArgumentList @('--no-hw-write', '--config-dir', $cfg) -PassThru
  } else {
    Remove-Item (Join-Path $env:TEMP 'brits_bench_py_cfg') -Recurse -Force -ErrorAction SilentlyContinue
    return Start-Process $pyw -ArgumentList @('"' + $harness + '"', '"' + $script:marker + '"', "$ttl") -PassThru
  }
}
function Get-ReadyEpoch() {
  if ($Which -eq 'rs') {
    if (Test-Path $script:logPath) { $m = Select-String -Path $script:logPath -Pattern 'epoch_ms=(\d+)' -Encoding UTF8 | Select-Object -First 1; if ($m) { return [int64]$m.Matches[0].Groups[1].Value } }
    return $null
  }
  if (Test-Path $script:marker) { return [int64](Get-Content $script:marker -Raw) }
  return $null
}
function Wait-Ready($p, [int]$timeoutMs = 25000) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $timeoutMs) { $e = Get-ReadyEpoch; if ($e) { return $e }; Start-Sleep -Milliseconds 20; if ($p.HasExited) { throw "surec erken kapandi" } }
  throw "hazir isareti gelmedi"
}
function Stop-App($p) {
  if ($Which -eq 'rs') { [void][BW]::PostMessage([BW]::FindWindow('BritsRsMain', [NullString]::Value), 0x0010, [IntPtr]::Zero, [IntPtr]::Zero) }
  else { # Python: kendi zamanlayıcısı (ttl) çıkışı yapar; beklemek yerine temiz kapanış için sinyal bekle
    $null = $p.WaitForExit(65000) }
  if (-not $p.WaitForExit(5000)) { Stop-Process -Id $p.Id -Force }
}
function Median($a) { $s = $a | Sort-Object; $n = $s.Count; if ($n % 2) { $s[[int](($n - 1) / 2)] } else { ($s[$n / 2 - 1] + $s[$n / 2]) / 2 } }
function Mem($p) {
  $p.Refresh()
  $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$($p.Id)"
  [pscustomobject]@{ WS = [math]::Round($p.WorkingSet64 / 1MB, 1); Private = [math]::Round($p.PrivateMemorySize64 / 1MB, 1); PrivateWS = [math]::Round($perf.WorkingSetPrivate / 1MB, 1); Threads = $p.Threads.Count; Handles = $p.HandleCount }
}

# ---------- 1) Başlangıç süresi ----------
$startups = @()
for ($i = 1; $i -le $StartupRuns; $i++) {
  $p = Start-App "s$i"
  $startEpoch = ([DateTimeOffset]$p.StartTime).ToUnixTimeMilliseconds()
  $ready = Wait-Ready $p
  $startups += ($ready - $startEpoch)
  if ($Which -eq 'py') { $p.Refresh() }
  Stop-App $p
  Start-Sleep -Milliseconds 700
}

# ---------- 2) Ayrıntılı tek koşu: bellek, boşta CPU, popup ----------
$p = Start-App 'detay' ($IdleSeconds * 1000 + 25000)
$startEpoch = ([DateTimeOffset]$p.StartTime).ToUnixTimeMilliseconds()
$null = Wait-Ready $p
Start-Sleep -Seconds 5
$memIdle = Mem $p

$c0 = [uint64]0; [void][BW]::QueryProcessCycleTime($p.Handle, [ref]$c0)
$t0 = $p.TotalProcessorTime.TotalMilliseconds
Start-Sleep -Seconds $IdleSeconds
$c1 = [uint64]0; [void][BW]::QueryProcessCycleTime($p.Handle, [ref]$c1)
$p.Refresh(); $t1 = $p.TotalProcessorTime.TotalMilliseconds
$cyclesPerSec = ($c1 - $c0) / $IdleSeconds

# popup tetikle (doğrudan IPC) ve görünene kadar süreyi ölç
$popupMs = @()
for ($k = 0; $k -lt 3; $k++) {
  if ($k -gt 0) { # önceki popup'ı kapat: Rust Esc, Python için tıklama dışı etkinleştirme yok -> yalnızca ilk açılışı ölç
    break }
  if ($Which -eq 'rs') {
    $h = [BW]::FindWindow('BritsRsMain', [NullString]::Value)
    $ts = [Diagnostics.Stopwatch]::GetTimestamp()
    [void][BW]::PostMessage($h, 0x8002, [IntPtr]::Zero, [IntPtr]::Zero)
  } else {
    $pipe = New-Object IO.Pipes.NamedPipeClientStream('.', 'ParlaklikKontrolBench', [IO.Pipes.PipeDirection]::Out)
    $pipe.Connect(3000)
    $ts = [Diagnostics.Stopwatch]::GetTimestamp()
    $b = [Text.Encoding]::ASCII.GetBytes('SHOW'); $pipe.Write($b, 0, $b.Length); $pipe.Flush()
  }
  $te = [BW]::WaitPopup([uint32]$p.Id, 4000)
  if ($te -gt 0) { $popupMs += (($te - $ts) * 1000.0 / [Diagnostics.Stopwatch]::Frequency) }
  if ($pipe) { $pipe.Dispose(); $pipe = $null }
}
Start-Sleep -Seconds 3
$memPopup = Mem $p

Stop-App $p

$result = [ordered]@{
  uygulama           = $(if ($Which -eq 'rs') { 'Rust (native Win32)' } else { 'Python (PyQt6)' })
  baslangic_ms       = @{ medyan = [math]::Round((Median $startups), 0); en_iyi = ($startups | Measure-Object -Minimum).Minimum; en_kotu = ($startups | Measure-Object -Maximum).Maximum; hepsi = $startups }
  bellek_bosta       = $memIdle
  bellek_popup_acik  = $memPopup
  bosta_cpu          = @{ saniye = $IdleSeconds; cpu_ms = [math]::Round($t1 - $t0, 1); dongu_per_sn = [math]::Round($cyclesPerSec, 0); tek_cekirdek_yuzde = [math]::Round((($t1 - $t0) / ($IdleSeconds * 1000.0)) * 100, 4) }
  popup_acilis_ms    = $(if ($popupMs.Count) { [math]::Round($popupMs[0], 1) } else { $null })
}
$json = $result | ConvertTo-Json -Depth 5
$out = Join-Path $sp "bench_$Which.json"
Set-Content -Path $out -Value $json -Encoding UTF8
$json

