# M1 check of typing mode, clicks and the context menu on the release build,
# with real input on screen 2 only. The "call" is a separate-process window
# (Edge, throwaway profile, M0's call page) found by title; BrainCue's main
# window is used only to press "Show bar".
#  1. click the call -> Show bar (main) -> click the call again
#  2. click Ask: the bar takes the focus on purpose
#  3. type, Enter: the focus goes back to the call
#  4. click Ask, then click the call: typing ends on deactivation
#  5. after typing: left-click the bar's text, open the dropdown, right-click:
#     the call keeps the focus, and no new window appears in the app's tree
param([string]$Exe, [string]$DataDir, [string]$CallTitle = 'BC-SPIKE call window', [int]$Screen2X = 1920)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class W2 {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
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
$userFg = [W2]::GetForegroundWindow(); $userCursor = [System.Windows.Forms.Cursor]::Position
$A = [System.Windows.Automation.AutomationElement]; $C = [System.Windows.Automation.PropertyCondition]
$NOACTIVATE = 0x08000000
$log = [ordered]@{}

$callH = [W2]::FindByTitle($CallTitle)
if ($callH -eq [IntPtr]::Zero) { throw "call window not found: $CallTitle" }
$callEl = $A::FromHandle($callH)

$env:BRAINCUE_DATA_DIR = $DataDir; $env:BRAINCUE_TEST_SCREEN2 = '1'
$app = Start-Process $Exe -PassThru
try {
  function Find-Top($name) {
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
      $c1 = New-Object $C($A::ProcessIdProperty, [int]$app.Id); $c2 = New-Object $C($A::NameProperty, [string]$name)
      $cond = New-Object System.Windows.Automation.AndCondition -ArgumentList (,[System.Windows.Automation.Condition[]]@($c1, $c2))
      $e = $A::RootElement.FindFirst('Children', $cond); if ($e) { return $e }
      Start-Sleep -Milliseconds 300
    }
    throw "window not found: $name"
  }
  function Find-In($root, $name) {
    $deadline = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $deadline) { $e = $root.FindFirst('Descendants', (New-Object $C($A::NameProperty, $name))); if ($e) { return $e }; Start-Sleep -Milliseconds 300 }
    throw "element not found: $name"
  }
  function Click-El($el, [switch]$Right, [int]$dx = -1, [int]$dy = -1) {
    $r = $el.Current.BoundingRectangle
    $x = if ($dx -ge 0) { [int]($r.X + $dx) } else { [int]($r.X + $r.Width / 2) }
    $y = if ($dy -ge 0) { [int]($r.Y + $dy) } else { [int]($r.Y + $r.Height / 2) }
    if ($x -lt $Screen2X) { throw "refusing input at x=$x (screen 1)" }
    [W2]::Click($x, $y, [bool]$Right); Start-Sleep -Milliseconds 400
  }
  function Fg { $h = [W2]::GetForegroundWindow(); if ($h -eq $callH) { 'call' } elseif ($h -eq $barH) { 'bar' } elseif ($h -eq $mainH) { 'main' } else { 'other: ' + [W2]::Title($h) } }

  $main = Find-Top 'BrainCue'
  $mainH = [IntPtr]$main.Current.NativeWindowHandle
  Click-El (Find-In $main 'Skeleton build (M1).')
  Start-Sleep -Milliseconds 800
  Click-El (Find-In $main 'Show bar')
  Start-Sleep -Milliseconds 600
  $bar = Find-Top 'BrainCue bar'
  $barH = [IntPtr]$bar.Current.NativeWindowHandle
  $na = { ([W2]::GetWindowLongPtrW($barH, -20).ToInt64() -band $NOACTIVATE) -ne 0 }
  Click-El $callEl -dy 200
  $log.start_fg = Fg

  # Before any typing: clicks on the bar.
  Click-El $bar -dx 80
  $log.pre_click_text_fg = Fg
  $menu = $bar.FindFirst('Descendants', (New-Object $C($A::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)))
  Click-El $menu
  $log.pre_dropdown_fg = Fg
  Click-El $menu

  $ask = Find-In $bar 'Ask'
  Click-El $ask -dx 30
  Start-Sleep -Milliseconds 300
  $log.typing_fg = Fg
  $log.typing_noactivate_cleared = -not (& $na)
  [System.Windows.Forms.SendKeys]::SendWait('hello')
  Start-Sleep -Milliseconds 300
  $log.typed_value = try { $ask.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value } catch { '?' }
  [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
  Start-Sleep -Milliseconds 500
  $log.enter_fg = Fg
  $log.enter_noactivate_restored = & $na

  Click-El $ask -dx 30
  Start-Sleep -Milliseconds 300
  $log.again_fg = Fg
  Click-El $callEl -dy 200
  Start-Sleep -Milliseconds 500
  $log.clickaway_fg = Fg
  $log.clickaway_noactivate_restored = & $na
  $log.clickaway_ask_focused = $ask.Current.HasKeyboardFocus

  # After typing: clicks, dropdown, right-click.
  Click-El $bar -dx 80
  $log.post_click_text_fg = Fg
  Click-El $menu
  $log.post_dropdown_fg = Fg
  Click-El $menu
  $pids = New-Object 'System.Collections.Generic.HashSet[uint32]'
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $q = New-Object System.Collections.Queue; $q.Enqueue([uint32]$app.Id)
  while ($q.Count) { $p = $q.Dequeue(); [void]$pids.Add($p); $all | Where-Object ParentProcessId -eq $p | ForEach-Object { $q.Enqueue([uint32]$_.ProcessId) } }
  $before = [W2]::Visible($pids)
  Click-El $bar -Right -dx 80
  Start-Sleep -Milliseconds 800
  $after = [W2]::Visible($pids)
  $log.processes_in_tree = $pids.Count
  $log.rightclick_new_windows = @($after | Where-Object { $before -notcontains $_ }).Count
  $log.rightclick_fg = Fg
} finally {
  Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
  [System.Windows.Forms.Cursor]::Position = $userCursor
  [void][W2]::SetForegroundWindow($userFg)
}
[pscustomobject]$log | ConvertTo-Json
