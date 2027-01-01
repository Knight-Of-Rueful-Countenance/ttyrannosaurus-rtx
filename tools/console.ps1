# Fetches the console that Microsoft lets programs bring along, into the folder given: conpty.dll and OpenConsole.exe.
#   powershell -ExecutionPolicy Bypass -File tools\console.ps1 target\release
# The one in Windows throws pictures away before we see them. Without these two next to trtx.exe, we use that one.
param([Parameter(Mandatory)][string]$To)
$ErrorActionPreference = 'Stop'
$version = '1.25.261218001'
$sum = '86e2d70f26646b6d717471d31d3c66651de9c2d96fd3e893a798e1682c9054ed'
$files = [ordered]@{
    'conpty.dll'      = 'runtimes/win-x64/native/conpty.dll'
    'OpenConsole.exe' = 'build/native/runtimes/x64/OpenConsole.exe'
}
$cache = Join-Path (Split-Path $PSScriptRoot) 'target\console'
New-Item -ItemType Directory -Force $cache, $To | Out-Null
$package = Join-Path $cache "conpty-$version.zip"
$good = { (Test-Path $package) -and (Get-FileHash $package).Hash -eq $sum }
if (-not (& $good)) {
    $ProgressPreference = 'SilentlyContinue'
    $id = 'microsoft.windows.console.conpty'
    Invoke-WebRequest -UseBasicParsing "https://api.nuget.org/v3-flatcontainer/$id/$version/$id.$version.nupkg" -OutFile $package
    if (-not (& $good)) { Remove-Item $package; throw 'the console package is not the file we expected' }
}
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($package)
try {
    foreach ($name in $files.Keys) {
        $out = Join-Path (Resolve-Path $To) $name
        [IO.Compression.ZipFileExtensions]::ExtractToFile($zip.GetEntry($files[$name]), $out, $true)
        $s = Get-AuthenticodeSignature $out
        if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') { throw "$name is not signed by Microsoft" }
    }
} finally { $zip.Dispose() }
