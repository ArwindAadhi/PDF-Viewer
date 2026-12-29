# Fetches the optional LibreOffice engine for development and tests, checks its publisher and unpacks it
# into .dev\engines\libreoffice. No installer runs, no administrator rights are needed.
param([string]$Version = '26.8.4')
$ErrorActionPreference = 'Stop'
$root = Join-Path $PSScriptRoot '..\..\.dev\engines' | ForEach-Object { [IO.Path]::GetFullPath($_) }
$dl = Join-Path $root 'lo-download'; $out = Join-Path $root 'libreoffice'
New-Item -ItemType Directory -Force $dl, $out | Out-Null
$name = "LibreOffice_${Version}_Win_x86-64.msi"; $msi = Join-Path $dl $name
if (-not (Test-Path $msi)) {
  & curl.exe -sSL --fail --retry 4 -o $msi "https://download.documentfoundation.org/libreoffice/stable/$Version/win/x86_64/$name"
  if ($LASTEXITCODE) { throw 'Download failed' }
}
$s = Get-AuthenticodeSignature $msi
"$($s.Status): $($s.SignerCertificate.Subject)"
if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notmatch 'Document Foundation') { throw 'The file is not signed by The Document Foundation' }
$p = Start-Process msiexec -ArgumentList '/a', "`"$msi`"", '/qn', "TARGETDIR=`"$out`"" -Wait -PassThru
"msiexec: $($p.ExitCode)"
Get-ChildItem $out -Recurse -Filter soffice.* | ForEach-Object FullName
