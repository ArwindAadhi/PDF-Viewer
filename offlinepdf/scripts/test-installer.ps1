# Installs into a folder inside .dev, looks at the result and removes it again. Per-user, no administrator rights.
param([Parameter(Mandatory)][string]$Setup)
$dir = [IO.Path]::GetFullPath("$PSScriptRoot\..\..\.dev\install-test"); $bad = 0
function Assert-That($what, $ok) { if ($ok) { "PASS $what" } else { "FAIL $what"; $script:bad++ } }
if (Test-Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\OfflinePDF") { "OfflinePDF is installed already; not touching it."; exit 1 }
$choice = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice' -EA 0).ProgId
foreach ($n in 'first install', 'install over it') {
  $p = Start-Process $Setup -ArgumentList "/S /D=$dir" -PassThru -Wait
  Assert-That "$n ends without error" ($p.ExitCode -eq 0)
  Assert-That "$n`: program and engine are there" ((Test-Path "$dir\offlinepdf.exe") -and (Test-Path "$dir\pdfium.dll"))
}
"installed size: {0:N1} MB in {1} files" -f ((Get-ChildItem $dir -Recurse -File | Measure-Object Length -Sum).Sum / 1MB), (Get-ChildItem $dir -Recurse -File).Count
Get-ChildItem $dir -Recurse -File | ForEach-Object { "  {0} {1:N0}" -f $_.Name, $_.Length }
$cmd = (Get-ItemProperty 'HKCU:\Software\Classes\OfflinePDF.Document\shell\open\command' -EA 0).'(default)'
Assert-That "offered under Open with" ($cmd -eq "`"$dir\offlinepdf.exe`" `"%1`"" -and (Get-Item 'HKCU:\Software\Classes\.pdf\OpenWithProgids' -EA 0).Property -contains 'OfflinePDF.Document')
$un = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\OfflinePDF' -EA 0
Assert-That "listed under installed apps, version $($un.DisplayVersion)" ($null -ne $un)
$link = Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter 'OfflinePDF*.lnk' -EA 0
Assert-That "start menu entry" ($null -ne $link)
$env:OFFLINEPDF_EXE = "$dir\offlinepdf.exe"
Push-Location "$PSScriptRoot\.."; node tests/ui/installed.mjs; if ($LASTEXITCODE) { $bad++ }; Pop-Location
$p = Start-Process "$dir\uninstall.exe" -ArgumentList "/S _?=$dir" -PassThru -Wait
Assert-That "removing ends without error" ($p.ExitCode -eq 0)
Assert-That "program files are gone" (-not (Test-Path "$dir\offlinepdf.exe") -and -not (Test-Path "$dir\pdfium.dll"))
Assert-That "registry entries are gone" (-not (Test-Path 'HKCU:\Software\Classes\OfflinePDF.Document') -and -not (Test-Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\OfflinePDF') -and (Get-Item 'HKCU:\Software\Classes\.pdf\OpenWithProgids' -EA 0).Property -notcontains 'OfflinePDF.Document')
Assert-That "start menu entry is gone" ($null -eq (Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter 'OfflinePDF*.lnk' -EA 0))
Assert-That "default program for PDF is unchanged ($choice)" ($choice -eq (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice' -EA 0).ProgId)
"left in the folder: " + ((Get-ChildItem $dir -Recurse -EA 0).Name -join ', ')
"$bad failed"; exit $bad
