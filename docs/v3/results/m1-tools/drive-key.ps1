# M1 installer test: type the fake key into the INSTALLED app's main window
# and press Enter, with real input, on screen 2 only. Finds the field through
# UI Automation (the WebView2 accessibility tree), clicks it, types, waits for
# the check result, and reports what the window says. Puts the cursor and the
# foreground back afterwards.
param(
  [string]$Key = 'sk-test-m1-fake-key-0000000000000000',
  [int]$Screen2X = 1920,
  [int]$TimeoutS = 30
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  public static void Click(int x, int y) { SetCursorPos(x, y); mouse_event(2,0,0,0,IntPtr.Zero); mouse_event(4,0,0,0,IntPtr.Zero); }
}
'@

$userFg = [W]::GetForegroundWindow()
$userCursor = [System.Windows.Forms.Cursor]::Position
$A = [System.Windows.Automation.AutomationElement]
$C = [System.Windows.Automation.PropertyCondition]
$pids = @(Get-Process braincue -ErrorAction SilentlyContinue | ForEach-Object Id)
if (-not $pids) { throw 'braincue is not running' }

$main = $null
$deadline = (Get-Date).AddSeconds($TimeoutS)
while (-not $main -and (Get-Date) -lt $deadline) {
  foreach ($p in $pids) {
    $cond = New-Object System.Windows.Automation.AndCondition(
      (New-Object $C($A::ProcessIdProperty, $p)),
      (New-Object $C($A::NameProperty, 'BrainCue')))
    $main = $A::RootElement.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    if ($main) { break }
  }
  if (-not $main) { Start-Sleep -Milliseconds 300 }
}
if (-not $main) { throw 'main window not found' }

$field = $null
while (-not $field -and (Get-Date) -lt $deadline) {
  $field = $main.FindFirst([System.Windows.Automation.TreeScope]::Descendants, (New-Object $C($A::NameProperty, 'API key')))
  if (-not $field) { Start-Sleep -Milliseconds 300 }
}
if (-not $field) { throw 'API key field not found' }

function Get-Texts { $main.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ } }
$before = (Get-Texts) -match 'key|Key'

$r = $field.Current.BoundingRectangle
$x = [int]($r.X + 20); $y = [int]($r.Y + $r.Height / 2)
if ($x -lt $Screen2X) { throw "field is at x=$x, not on screen 2; refusing to send input" }
[W]::Click($x, $y)
Start-Sleep -Milliseconds 300
[System.Windows.Forms.SendKeys]::SendWait($Key)
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')

$result = $null
while (-not $result -and (Get-Date) -lt $deadline) {
  $result = (Get-Texts) | Where-Object { $_ -match '^Key works|^OpenAI rejected|^Couldn|^Unexpected' } | Select-Object -First 1
  if (-not $result) { Start-Sleep -Milliseconds 300 }
}
$after = (Get-Texts) -match 'key|Key'
$fieldValue = try { $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value } catch { '?' }

[System.Windows.Forms.Cursor]::Position = $userCursor
[void][W]::SetForegroundWindow($userFg)

[pscustomobject]@{
  clicked_at = "$x,$y"
  before = $before -join ' | '
  result = $result
  after = $after -join ' | '
  field_after = $fieldValue
} | ConvertTo-Json
