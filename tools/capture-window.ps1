# Launch the desktop exe, wait for the main window, replay an action script against the real window and capture
# the window region after every `shot`, then close the app. ASCII-only file (PS 5.1 reads BOM-less files as ANSI).
# Usage: powershell -STA -NoProfile -ExecutionPolicy Bypass -File capture-window.ps1 -ExePath <exe> -OutDir <dir> [-StepsFile <utf8 txt>] [-SettleMs 2600] [-NoClose]
#   Steps file, one action per line, `#` starts a comment:
#     shot <name>            capture the window region to <OutDir>/<NN>-<name>.png
#     keys <SendKeys>        key presses, e.g. `keys 2`, `keys ^k`, `keys {ESC}`, `keys {ENTER}`
#     type <text>            put <text> on the clipboard and paste it (CJK-safe input)
#     click <x>,<y>          left click at window-relative pixel coordinates (as seen in captures)
#     dblclick <x>,<y>       double click at window-relative coordinates
#     drag <x1>,<y1>,<x2>,<y2>  press at (x1,y1), move to (x2,y2), release (window drag-region test)
#     wait <ms>              explicit settle time for the previous action (otherwise -SettleMs is used)
param(
  [Parameter(Mandatory = $true)][string]$ExePath,
  [Parameter(Mandatory = $true)][string]$OutDir,
  [string]$StepsFile = '',
  [int]$SettleMs = 2600,
  [int]$WaitSec = 60,
  [switch]$NoClose
)

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win32 {
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
"@
[void][Win32]::SetProcessDPIAware()

function Get-Rect($proc) {
  $r = New-Object Win32+RECT
  [void][Win32]::GetWindowRect($proc.MainWindowHandle, [ref]$r)
  return $r
}

function Save-Window($proc, $file) {
  $r = Get-Rect $proc
  $w = $r.Right - $r.Left
  $hgt = $r.Bottom - $r.Top
  if ($w -le 0 -or $hgt -le 0) { Write-Output ("SKIP {0} (empty rect)" -f $file); return }
  $bmp = New-Object System.Drawing.Bitmap $w, $hgt
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
  $bmp.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose()
  $bmp.Dispose()
  Write-Output ("SAVED {0} ({1}x{2} at {3},{4})" -f (Split-Path $file -Leaf), $w, $hgt, $r.Left, $r.Top)
}

function Click-Window($proc, [int]$x, [int]$y) {
  $r = Get-Rect $proc
  $old = New-Object Win32+POINT
  [void][Win32]::GetCursorPos([ref]$old)
  [void][Win32]::SetForegroundWindow($proc.MainWindowHandle)
  [void][Win32]::SetCursorPos($r.Left + $x, $r.Top + $y)
  Start-Sleep -Milliseconds 120
  [Win32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 60
  [Win32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 120
  [void][Win32]::SetCursorPos($old.X, $old.Y)
  Write-Output ("CLICK {0},{1}" -f $x, $y)
}

function DblClick-Window($proc, [int]$x, [int]$y) {
  $r = Get-Rect $proc
  [void][Win32]::SetForegroundWindow($proc.MainWindowHandle)
  [void][Win32]::SetCursorPos($r.Left + $x, $r.Top + $y)
  Start-Sleep -Milliseconds 120
  foreach ($i in 1..2) {
    [Win32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 40
    [Win32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 70
  }
  Write-Output ("DBLCLICK {0},{1}" -f $x, $y)
}

function Drag-Window($proc, [int]$x1, [int]$y1, [int]$x2, [int]$y2) {
  $r = Get-Rect $proc
  [void][Win32]::SetForegroundWindow($proc.MainWindowHandle)
  [void][Win32]::SetCursorPos($r.Left + $x1, $r.Top + $y1)
  Start-Sleep -Milliseconds 150
  [Win32]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 120
  $steps = 12
  for ($k = 1; $k -le $steps; $k++) {
    $mx = [int]($r.Left + $x1 + ($x2 - $x1) * $k / $steps)
    $my = [int]($r.Top + $y1 + ($y2 - $y1) * $k / $steps)
    [void][Win32]::SetCursorPos($mx, $my)
    Start-Sleep -Milliseconds 30
  }
  Start-Sleep -Milliseconds 120
  [Win32]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 200
  Write-Output ("DRAG {0},{1} -> {2},{3}" -f $x1, $y1, $x2, $y2)
}

$p = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
$deadline = (Get-Date).AddSeconds($WaitSec)
while ((Get-Date) -lt $deadline) {
  $p.Refresh()
  if ($p.HasExited) { Write-Output ("EXITED_EARLY code=" + $p.ExitCode); exit 2 }
  if ($p.MainWindowHandle -ne 0 -and $p.MainWindowTitle -ne '') { break }
  Start-Sleep -Milliseconds 300
}
$p.Refresh()
if ($p.MainWindowHandle -eq 0 -or $p.MainWindowTitle -eq '') {
  Write-Output ("NO_WINDOW alive={0} handles={1}" -f (-not $p.HasExited), $p.MainWindowHandle)
  try { $p.Kill() } catch {}
  exit 1
}
Write-Output ("WINDOW title=" + $p.MainWindowTitle + " pid=" + $p.Id)
[void][Win32]::ShowWindow($p.MainWindowHandle, 9)
[void][Win32]::SetForegroundWindow($p.MainWindowHandle)
Start-Sleep -Milliseconds $SettleMs

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$steps = @()
if ($StepsFile) { $steps = Get-Content -Path $StepsFile -Encoding UTF8 | ForEach-Object { $_.Trim() } | Where-Object { $_ -and -not $_.StartsWith('#') } }
$i = 1
for ($s = 0; $s -lt $steps.Count; $s++) {
  $line = $steps[$s]
  $sp = $line.IndexOf(' ')
  $act = $(if ($sp -lt 0) { $line } else { $line.Substring(0, $sp) })
  $arg = $(if ($sp -lt 0) { '' } else { $line.Substring($sp + 1).Trim() })
  $next = $(if ($s + 1 -lt $steps.Count) { $steps[$s + 1] } else { '' })
  $delay = $(if ($next -like 'wait *') { 0 } else { $SettleMs })
  switch ($act) {
    'shot' { Save-Window $p (Join-Path $OutDir ('{0:D2}-{1}.png' -f $i, $arg)); $i++ }
    'keys' {
      [void][Win32]::SetForegroundWindow($p.MainWindowHandle)
      Start-Sleep -Milliseconds 80
      [System.Windows.Forms.SendKeys]::SendWait($arg)
      Write-Output ("KEYS {0}" -f $arg)
      if ($delay) { Start-Sleep -Milliseconds $delay }
    }
    'type' {
      [void][Win32]::SetForegroundWindow($p.MainWindowHandle)
      Start-Sleep -Milliseconds 80
      [System.Windows.Forms.Clipboard]::SetText($arg)
      Start-Sleep -Milliseconds 80
      [System.Windows.Forms.SendKeys]::SendWait('^v')
      Write-Output ("TYPE {0}" -f $arg)
      if ($delay) { Start-Sleep -Milliseconds $delay }
    }
    'click' {
      $xy = $arg -split ','
      Click-Window $p ([int]$xy[0]) ([int]$xy[1])
      if ($delay) { Start-Sleep -Milliseconds $delay }
    }
    'dblclick' {
      $xy = $arg -split ','
      DblClick-Window $p ([int]$xy[0]) ([int]$xy[1])
      if ($delay) { Start-Sleep -Milliseconds $delay }
    }
    'drag' {
      $xy = $arg -split ','
      Drag-Window $p ([int]$xy[0]) ([int]$xy[1]) ([int]$xy[2]) ([int]$xy[3])
      if ($delay) { Start-Sleep -Milliseconds $delay }
    }
    'wait' { Start-Sleep -Milliseconds ([int]$arg) }
    default { Write-Output ("UNKNOWN {0}" -f $line) }
  }
  $p.Refresh()
  if ($p.HasExited) { Write-Output ("EXITED code=" + $p.ExitCode); exit 3 }
}

$p.Refresh()
Write-Output ("ALIVE=" + (-not $p.HasExited))
if (-not $NoClose -and -not $p.HasExited) {
  [void]$p.CloseMainWindow()
  if (-not $p.WaitForExit(6000)) { Write-Output 'FORCE_KILL'; $p.Kill() | Out-Null }
  $p.Refresh()
  Write-Output ("CLOSED exit=" + $p.ExitCode)
}
