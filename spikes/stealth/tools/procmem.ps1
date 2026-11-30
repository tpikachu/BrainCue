# Process list and memory of one bar's whole process tree (the host and its
# WebView2 children), as Task Manager would count it. M0 "also report".
#   powershell -File tools/procmem.ps1 -RootPid 1234
param([Parameter(Mandatory = $true)][int]$RootPid)
$all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CommandLine
$tree = @($RootPid)
do {
  $before = $tree.Count
  $tree = @($tree + ($all | Where-Object { $tree -contains $_.ParentProcessId -and $tree -notcontains $_.ProcessId } | ForEach-Object { $_.ProcessId })) | Select-Object -Unique
} while ($tree.Count -ne $before)
$rows = foreach ($id in $tree) {
  $p = Get-Process -Id $id -ErrorAction SilentlyContinue
  if (-not $p) { continue }
  $cmd = ($all | Where-Object { $_.ProcessId -eq $id }).CommandLine
  $type = if ($cmd -match '--type=([\w-]+)') { $Matches[1] } elseif ($p.Name -eq 'msedgewebview2') { 'browser' } else { 'host' }
  [pscustomobject]@{
    pid = $id; name = $p.Name; type = $type
    workingSetMB = [math]::Round($p.WorkingSet64 / 1MB, 1)
    privateMB = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
    threads = $p.Threads.Count
  }
}
$sum = [pscustomobject]@{
  processes = $rows.Count
  workingSetMB = [math]::Round(($rows | Measure-Object workingSetMB -Sum).Sum, 1)
  privateMB = [math]::Round(($rows | Measure-Object privateMB -Sum).Sum, 1)
}
[pscustomobject]@{ processes = $rows; total = $sum } | ConvertTo-Json -Depth 4
