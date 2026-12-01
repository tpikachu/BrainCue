# M2 check of typing mode and clicks on the bar, release build, real input on
# screen 2 only. Starts a session from Home (Continue, Start interview), then
# runs the checks with the "call" being either BrainCue's own main window
# (-Call main: the same-thread case fixed in M2) or a separate-process window
# found by title (-Call 'BC-SPIKE call window': M0's call page in Edge).
#   1. click the call; click Ask (bar takes the focus on purpose); type; Enter
#      -> focus back to the call
#   2. click Ask, then click the call -> typing ends on deactivation
#   3. after typing: left-click the bar's text, right-click the bar -> the call
#      keeps the focus, no new window in the app's process tree
#   4. End session in the bar
# Puts the cursor and the foreground back afterwards.
param([string]$Call = 'main', [int]$Screen2X = 1920, [int]$TimeoutS = 30)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class W4 {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder b, int n);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
  public static string Title(IntPtr h) { var b = new System.Text.StringBuilder(256); GetWindowTextW(h, b, 256); return b.ToString(); }
  public static IntPtr FindByTitle(string prefix) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => { if (IsWindowVisible(h) && Title(h).StartsWith(prefix)) { found = h; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  public static void Click(int x, int y, bool right) {
    SetCursorPos(x, y);
    if (right) { mouse_event(8,0,0,0,IntPtr.Zero); mouse_event(16,0,0,0,IntPtr.Zero); }
    else { mouse_event(2,0,0,0,IntPtr.Zero); mouse_event(4,0,0,0,IntPtr.Zero); }
  }
  public static List<long> Visible(HashSet<uint> pids) {
    var v = new List<long>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (pids.Contains(p) && IsWindowVisible(h)) v.Add(h.ToInt64()); return true; }, IntPtr.Zero);
    return v;
  }
}
'@
$userFg = [W4]::GetForegroundWindow(); $userCursor = [System.Windows.Forms.Cursor]::Position
$A = [System.Windows.Automation.AutomationElement]; $PropCond = [System.Windows.Automation.PropertyCondition]
$NOACTIVATE = 0x08000000
$log = [ordered]@{ call = $Call }
$appId = (Get-Process braincue | Sort-Object StartTime | Select-Object -First 1).Id

function Find-Top($name) {
  $deadline = (Get-Date).AddSeconds($TimeoutS)
  while ((Get-Date) -lt $deadline) {
    $c1 = New-Object $PropCond($A::ProcessIdProperty, [int]$appId); $c2 = New-Object $PropCond($A::NameProperty, [string]$name)
    $cond = New-Object System.Windows.Automation.AndCondition -ArgumentList (,[System.Windows.Automation.Condition[]]@($c1, $c2))
    $e = $A::RootElement.FindFirst('Children', $cond); if ($e) { return $e }
    Start-Sleep -Milliseconds 300
  }
  throw "window not found: $name"
}
function Find-In($root, $name, [string]$type = '') {
  $deadline = (Get-Date).AddSeconds($TimeoutS)
  while ((Get-Date) -lt $deadline) {
    foreach ($e in $root.FindAll('Descendants', (New-Object $PropCond($A::NameProperty, [string]$name)))) {
      if (-not $type -or $e.Current.ControlType.ProgrammaticName -eq "ControlType.$type") { return $e }
    }
    Start-Sleep -Milliseconds 300
  }
  throw "element not found: $name"
}
# A separate call window: click its right part, mid-height (Win32 rect).
function Click-Call {
  if (-not $callEl) {
    $r = New-Object W4+RECT; [void][W4]::GetWindowRect($callH, [ref]$r)
    $x = $r.R - 120; $y = [int](($r.T + $r.B) / 2)
    if ($x -lt $Screen2X) { throw "refusing input at x=$x (screen 1)" }
    [W4]::Click($x, $y, $false); Start-Sleep -Milliseconds 450
  } else { Click-El $callEl -dx $callDx }
}
function Click-El($el, [switch]$Right, [int]$dx = -1) {
  $r = $el.Current.BoundingRectangle
  $x = if ($dx -ge 0) { [int]($r.X + $dx) } else { [int]($r.X + $r.Width / 2) }
  $y = [int]($r.Y + [Math]::Min($r.Height / 2, 28))
  if ($x -lt $Screen2X) { throw "refusing input at x=$x (screen 1)" }
  [W4]::Click($x, $y, [bool]$Right); Start-Sleep -Milliseconds 450
}

try {
  $main = Find-Top 'BrainCue'
  $mainH = [IntPtr]$main.Current.NativeWindowHandle
  Click-El (Find-In $main 'Start a session')
  Click-El (Find-In $main 'Continue' 'Button')
  Click-El (Find-In $main 'Start interview' 'Button')
  $bar = Find-Top 'BrainCue bar'
  $barH = [IntPtr]$bar.Current.NativeWindowHandle
  Start-Sleep -Milliseconds 800
  # Where to click the call: the main window's heading, or the RIGHT part of a
  # separate window (its left edge may sit under the main window).
  if ($Call -eq 'main') { $callH = $mainH; $callEl = Find-In $main 'Start a session'; $callDx = 40 }
  else { $callH = [W4]::FindByTitle($Call); if ($callH -eq [IntPtr]::Zero) { throw "call window not found: $Call" }; $callEl = $null }
  function Fg { $h = [W4]::GetForegroundWindow(); if ($h -eq $callH) { 'call' } elseif ($h -eq $barH) { 'bar' } elseif ($h -eq $mainH) { 'main' } else { 'other: ' + [W4]::Title($h) } }
  $na = { ([W4]::GetWindowLongPtrW($barH, -20).ToInt64() -band $NOACTIVATE) -ne 0 }

  Click-Call
  $log.start_fg = Fg
  $ask = Find-In $bar 'Ask' 'Edit'
  Click-El $ask -dx 30
  $log.typing_fg = Fg
  [System.Windows.Forms.SendKeys]::SendWait('hello')
  Start-Sleep -Milliseconds 300
  $log.typed = try { $ask.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value } catch { '?' }
  [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
  Start-Sleep -Milliseconds 700
  $log.enter_fg = Fg
  $log.enter_noactivate = & $na

  Click-El $ask -dx 30
  $log.again_fg = Fg
  Click-Call
  Start-Sleep -Milliseconds 500
  $log.clickaway_fg = Fg
  $log.clickaway_noactivate = & $na
  $log.clickaway_ask_focused = $ask.Current.HasKeyboardFocus

  Click-El $bar -dx 250
  $log.after_click_text_fg = Fg
  $pids = New-Object 'System.Collections.Generic.HashSet[uint32]'
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $q = New-Object System.Collections.Queue; $q.Enqueue([uint32]$appId)
  while ($q.Count) { $procId = $q.Dequeue(); [void]$pids.Add($procId); $all | Where-Object ParentProcessId -eq $procId | ForEach-Object { $q.Enqueue([uint32]$_.ProcessId) } }
  $before = [W4]::Visible($pids)
  Click-El $bar -Right -dx 250
  Start-Sleep -Milliseconds 600
  $log.rightclick_new_windows = @([W4]::Visible($pids) | Where-Object { $before -notcontains $_ }).Count
  $log.rightclick_fg = Fg

  Click-El (Find-In $bar 'End session' 'Button')
  Start-Sleep -Milliseconds 800
  $log.bar_hidden_after_end = -not [W4]::IsWindowVisible($barH)
} finally {
  [System.Windows.Forms.Cursor]::Position = $userCursor
  [void][W4]::SetForegroundWindow($userFg)
}
[pscustomobject]$log | ConvertTo-Json
