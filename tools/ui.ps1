# Petites aides de test UI (à dot-sourcer) : déplacement souris, clics, touches, captures.
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class UI {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string title);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  public struct POINT { public int X, Y; }
  public struct RECT { public int L, T, R, B; }
  public static void Move(int x, int y) { SetCursorPos(x, y); }
  public static void LDown() { mouse_event(0x0002, 0, 0, 0, UIntPtr.Zero); }
  public static void LUp() { mouse_event(0x0004, 0, 0, 0, UIntPtr.Zero); }
  public static void RDown() { mouse_event(0x0008, 0, 0, 0, UIntPtr.Zero); }
  public static void RUp() { mouse_event(0x0010, 0, 0, 0, UIntPtr.Zero); }
  public static void Esc() { keybd_event(0x1B, 0, 0, UIntPtr.Zero); keybd_event(0x1B, 0, 2, UIntPtr.Zero); }
  public static void Enter() { keybd_event(0x0D, 0, 0, UIntPtr.Zero); keybd_event(0x0D, 0, 2, UIntPtr.Zero); }
  public static void Wheel(int delta) { mouse_event(0x0800, 0, 0, (uint)delta, UIntPtr.Zero); }
}
'@

function Shot([int]$x, [int]$y, [int]$w, [int]$h, [string]$name) {
    $bmp = New-Object System.Drawing.Bitmap $w, $h
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($x, $y, 0, 0, (New-Object System.Drawing.Size $w, $h))
    $bmp.Save((Join-Path (Get-Location) "target\$name"), [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

function ShotFull([string]$name) {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    Shot $b.X $b.Y $b.Width $b.Height $name
}

function MoveTo([int]$x, [int]$y, [int]$steps = 1, [int]$delayMs = 40) {
    $p = New-Object UI+POINT
    [UI]::GetCursorPos([ref]$p) | Out-Null
    for ($i = 1; $i -le $steps; $i++) {
        $nx = [int]($p.X + ($x - $p.X) * $i / $steps)
        $ny = [int]($p.Y + ($y - $p.Y) * $i / $steps)
        [UI]::SetCursorPos($nx, $ny) | Out-Null
        Start-Sleep -Milliseconds $delayMs
    }
}

function ClickAt([int]$x, [int]$y) {
    [UI]::SetCursorPos($x, $y) | Out-Null
    Start-Sleep -Milliseconds 80
    [UI]::LDown(); Start-Sleep -Milliseconds 40; [UI]::LUp()
}

function RClickAt([int]$x, [int]$y) {
    [UI]::SetCursorPos($x, $y) | Out-Null
    Start-Sleep -Milliseconds 80
    [UI]::RDown(); Start-Sleep -Milliseconds 40; [UI]::RUp()
}
