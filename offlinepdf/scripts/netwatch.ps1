# Lists every network endpoint of the app and its child processes that is not on this computer, until the given number of seconds is over.
param([int]$Seconds = 60)
$end = (Get-Date).AddSeconds($Seconds); $seen = @{}; $looks = 0; $local = 0; $procs = @{}
while ((Get-Date) -lt $end) {
  $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
  $ids = @($all | Where-Object Name -eq 'offlinepdf.exe' | ForEach-Object ProcessId)
  do { $n = $ids.Count; $ids = @($ids + ($all | Where-Object { $ids -contains $_.ParentProcessId } | ForEach-Object ProcessId) | Select-Object -Unique) } while ($ids.Count -gt $n)
  if ($ids.Count) {
    $looks++; $ids | ForEach-Object { $procs[$_] = 1 }
    Get-NetTCPConnection -ErrorAction SilentlyContinue | Where-Object { $ids -contains $_.OwningProcess } | ForEach-Object {
      if ($_.RemoteAddress -in '127.0.0.1', '::1', '0.0.0.0', '::') { $local++ } else { $seen["TCP $($_.RemoteAddress):$($_.RemotePort) $($_.State)"] = 1 }
      if ($_.State -eq 'Listen' -and $_.LocalAddress -notin '127.0.0.1', '::1') { $seen["LISTEN $($_.LocalAddress):$($_.LocalPort)"] = 1 }
    }
    Get-NetUDPEndpoint -ErrorAction SilentlyContinue | Where-Object { $ids -contains $_.OwningProcess } | ForEach-Object { $seen["UDP $($_.LocalAddress):$($_.LocalPort)"] = 1 }
  }
}
"looked $looks times at $($procs.Count) processes; $local entries on this computer (test driver)"
if ($seen.Count) { $seen.Keys | Sort-Object } else { 'nothing beyond this computer' }
