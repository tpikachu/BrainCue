# M2 installer test: drive the INSTALLED app through first run and one
# session with real input, on screen 2 only. UI Automation finds the controls
# (WebView2's accessibility tree); clicks and keys are real. Counts the clicks.
#   first run: type the name (focused), click the key field, type the key,
#              click Continue           -> Home
#   Home:      click Continue           -> setup sheet
#   sheet:     click Start interview    -> the live bar shows (no focus change)
#   bar:       click End session        -> back to Home
# Puts the cursor and the foreground back afterwards.
param(
  [string]$Name = 'Alex Morgan',
  [string]$Key = 'sk-test-m2-fake-key-0000000000000000',
  [int]$Screen2X = 1920,
  [int]$TimeoutS = 30
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class W3 {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowDisplayAffinity(IntPtr h, out uint a);
  public static void Click(int x, int y) { SetCursorPos(x, y); mouse_event(2,0,0,0,IntPtr.Zero); mouse_event(4,0,0,0,IntPtr.Zero); }
}
'@
$userFg = [W3]::GetForegroundWindow(); $userCursor = [System.Windows.Forms.Cursor]::Position
$A = [System.Windows.Automation.AutomationElement]; $P = [System.Windows.Automation.PropertyCondition]
$log = [ordered]@{}
$clicks = 0

function Find-Top($name) {
  $deadline = (Get-Date).AddSeconds($TimeoutS)
  while ((Get-Date) -lt $deadline) {
    foreach ($id in @(Get-Process braincue -ErrorAction SilentlyContinue | ForEach-Object Id)) {
      $c1 = New-Object $P($A::ProcessIdProperty, [int]$id); $c2 = New-Object $P($A::NameProperty, [string]$name)
      $cond = New-Object System.Windows.Automation.AndCondition -ArgumentList (,[System.Windows.Automation.Condition[]]@($c1, $c2))
      $e = $A::RootElement.FindFirst('Children', $cond); if ($e) { return $e }
    }
    Start-Sleep -Milliseconds 300
  }
  throw "window not found: $name"
}
function Find-In($root, $name, [string]$type = '') {
  $deadline = (Get-Date).AddSeconds($TimeoutS)
  while ((Get-Date) -lt $deadline) {
    $all = $root.FindAll('Descendants', (New-Object $P($A::NameProperty, [string]$name)))
    foreach ($e in $all) { if (-not $type -or $e.Current.ControlType.ProgrammaticName -eq "ControlType.$type") { return $e } }
    Start-Sleep -Milliseconds 300
  }
  throw "element not found: $name $type"
}
function Click-El($el) {
  $r = $el.Current.BoundingRectangle
  $x = [int]($r.X + $r.Width / 2); $y = [int]($r.Y + $r.Height / 2)
  if ($x -lt $Screen2X) { throw "refusing input at x=$x (screen 1)" }
  [W3]::Click($x, $y); $script:clicks++; Start-Sleep -Milliseconds 400
}

try {
  $main = Find-Top 'BrainCue'
  $mainH = [IntPtr]$main.Current.NativeWindowHandle
  $nameField = Find-In $main 'Your name' 'Edit'
  # The name field has the focus at launch; give the window the foreground
  # with a click on the page heading (not counted: a user launching the app
  # already has it in front).
  $h = Find-In $main 'Set up BrainCue'
  $r = $h.Current.BoundingRectangle; [W3]::Click([int]($r.X + 10), [int]($r.Y + $r.Height / 2)); Start-Sleep -Milliseconds 300
  $nameField.SetFocus()
  [System.Windows.Forms.SendKeys]::SendWait($Name)
  Click-El (Find-In $main 'OpenAI API key' 'Edit')
  [System.Windows.Forms.SendKeys]::SendWait($Key)
  Click-El (Find-In $main 'Continue' 'Button')
  $null = Find-In $main 'Start a session'
  $log.first_run_to_home = $true
  $log.profile_shown = [bool]($main.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -like "*$Name*" } | Select-Object -First 1)

  Click-El (Find-In $main 'Continue' 'Button')
  $start = Find-In $main 'Start interview' 'Button'
  $fgBefore = [W3]::GetForegroundWindow()
  Click-El $start
  $bar = Find-Top 'BrainCue bar'
  $barH = [IntPtr]$bar.Current.NativeWindowHandle
  Start-Sleep -Milliseconds 800
  $aff = 0; [void][W3]::GetWindowDisplayAffinity($barH, [ref]$aff)
  $log.bar_visible = [W3]::IsWindowVisible($barH)
  $log.bar_affinity = ('0x{0:X}' -f $aff)
  $log.focus_stayed_on_main = ([W3]::GetForegroundWindow() -eq $mainH)
  $log.banner = [bool](Find-In $main 'End session' 'Button')
  $log.clicks_new_user_to_bar = $clicks

  Click-El (Find-In $bar 'End session' 'Button')
  Start-Sleep -Milliseconds 800
  $log.bar_hidden_after_end = -not [W3]::IsWindowVisible($barH)
  $null = Find-In $main 'Recent sessions'
  # "Interview · Live · today · N min" (dots matched loosely: Windows
  # PowerShell reads this file as ANSI).
  Start-Sleep -Milliseconds 800
  $names = $main.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }
  $log.recent_line = ($names | Where-Object { $_ -match '^Interview .+ today' } | Select-Object -First 1)
  $log.recent_has_length = [bool]($names | Where-Object { $_ -match '^Interview .+ today .+ \d+ min$' } | Select-Object -First 1)
} finally {
  [System.Windows.Forms.Cursor]::Position = $userCursor
  [void][W3]::SetForegroundWindow($userFg)
}
[pscustomobject]$log | ConvertTo-Json
