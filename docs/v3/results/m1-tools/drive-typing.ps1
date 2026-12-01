# M1 check of typing mode and the bar's context menu on the release build,
# with real input on screen 2 only. The main window stands in for the call app.
#  1. click main (the "call" has the focus) -> Show bar
#  2. click Ask: the bar takes the focus on purpose (NOACTIVATE cleared)
#  3. type, press Enter: focus goes back to main, NOACTIVATE restored
#  4. click Ask again, then click main: typing ends on deactivation
#     (NOACTIVATE restored, Ask no longer focused)
#  5. right-click the bar: no new top-level window in the app's process tree
# Puts the cursor and the foreground back afterwards.
param([string]$Exe, [string]$DataDir, [int]$Screen2X = 1920)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, System.Text.StringBuilder b, int n);
  public static string Title(IntPtr h) { var b = new System.Text.StringBuilder(256); GetWindowTextW(h, b, 256); uint p; GetWindowThreadProcessId(h, out p); return b.ToString() + " (pid " + p + ")"; }
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, IntPtr l);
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
$userFg = [W]::GetForegroundWindow(); $userCursor = [System.Windows.Forms.Cursor]::Position
$A = [System.Windows.Automation.AutomationElement]; $C = [System.Windows.Automation.PropertyCondition]
$NOACTIVATE = 0x08000000
$log = [ordered]@{}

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
  function Click-El($el, [switch]$Right, [int]$dx = -1) {
    $r = $el.Current.BoundingRectangle
    $x = if ($dx -ge 0) { [int]($r.X + $dx) } else { [int]($r.X + $r.Width / 2) }
    $y = [int]($r.Y + $r.Height / 2)
    if ($x -lt $Screen2X) { throw "refusing input at x=$x (screen 1)" }
    [W]::Click($x, $y, [bool]$Right); Start-Sleep -Milliseconds 400
  }
  $main = Find-Top 'BrainCue'
  $mainH = [IntPtr]$main.Current.NativeWindowHandle
  $heading = Find-In $main 'Skeleton build (M1).'
  Click-El $heading
  $log.fg_is_main_after_click = ([W]::GetForegroundWindow() -eq $mainH)
  Click-El (Find-In $main 'Show bar')
  Start-Sleep -Milliseconds 600
  $bar = Find-Top 'BrainCue bar'
  $barH = [IntPtr]$bar.Current.NativeWindowHandle
  $na = { ([W]::GetWindowLongPtrW($barH, -20).ToInt64() -band $NOACTIVATE) -ne 0 }
  $log.bar_noactivate_shown = & $na
  $log.fg_still_main_after_show = ([W]::GetForegroundWindow() -eq $mainH)

  $ask = Find-In $bar 'Ask'
  Click-El $ask -dx 30
  Start-Sleep -Milliseconds 300
  $log.typing_fg_is_bar = ([W]::GetForegroundWindow() -eq $barH)
  $log.typing_noactivate_cleared = -not (& $na)
  [System.Windows.Forms.SendKeys]::SendWait('hello')
  Start-Sleep -Milliseconds 300
  $log.typed_value = try { $ask.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value } catch { '?' }
  [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
  Start-Sleep -Milliseconds 500
  $log.enter_fg_back_to_main = ([W]::GetForegroundWindow() -eq $mainH)
  $log.enter_fg_title = [W]::Title([W]::GetForegroundWindow())
  Start-Sleep -Milliseconds 1500
  $log.enter_fg_title_2s = [W]::Title([W]::GetForegroundWindow())
  $log.enter_noactivate_restored = & $na

  Click-El $ask -dx 30
  Start-Sleep -Milliseconds 300
  $log.again_fg_is_bar = ([W]::GetForegroundWindow() -eq $barH)
  Click-El $heading
  Start-Sleep -Milliseconds 500
  $log.clickaway_fg_is_main = ([W]::GetForegroundWindow() -eq $mainH)
  $log.clickaway_noactivate_restored = & $na
  $log.clickaway_ask_focused = $ask.Current.HasKeyboardFocus

  # Right-click: the app and all its WebView2 children.
  $pids = New-Object 'System.Collections.Generic.HashSet[uint32]'
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $q = New-Object System.Collections.Queue; $q.Enqueue([uint32]$app.Id)
  while ($q.Count) { $p = $q.Dequeue(); [void]$pids.Add($p); $all | Where-Object ParentProcessId -eq $p | ForEach-Object { $q.Enqueue([uint32]$_.ProcessId) } }
  $before = [W]::Visible($pids)
  Click-El $bar -Right -dx 300
  Start-Sleep -Milliseconds 800
  $after = [W]::Visible($pids)
  $log.processes_in_tree = $pids.Count
  $log.rightclick_new_windows = @($after | Where-Object { $before -notcontains $_ }).Count
  $log.rightclick_fg_still_main = ([W]::GetForegroundWindow() -eq $mainH)
  $log.rightclick_fg_title = [W]::Title([W]::GetForegroundWindow())
  $log.before_rightclick_note = 'see clickaway_fg_is_main'
  $log.app_pid = $app.Id
  [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
} finally {
  Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
  [System.Windows.Forms.Cursor]::Position = $userCursor
  [void][W]::SetForegroundWindow($userFg)
}
[pscustomobject]$log | ConvertTo-Json
