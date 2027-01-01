# Builds the Windows zip that goes on GitHub Releases and itch.io, then checks it.
#   powershell -ExecutionPolicy Bypass -File tools\package.ps1
# Uses its own target folder, so the trtx.exe behind your Windows Terminal tab is left alone.
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root
$triple = 'x86_64-pc-windows-msvc'
$build = Join-Path $root 'target\dist'

$meta = cargo metadata --format-version 1 --locked --filter-platform $triple | Out-String | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata failed' }
$version = ($meta.packages | Where-Object { $_.name -eq 'ttyrannosaurus-rtx' }).version
if ($env:GITHUB_REF_TYPE -eq 'tag' -and $env:GITHUB_REF_NAME -ne "v$version") {
    throw "tag $env:GITHUB_REF_NAME does not match version $version in Cargo.toml"
}

# RUSTFLAGS replaces the flags in .cargo/config.toml, so crt-static is repeated here.
# The remaps keep the builder's home folder out of the exe.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static'
    "--remap-path-prefix=$cargoHome=cargo"
    "--remap-path-prefix=$root=trtx"
) -join [char]0x1f
try { cargo build --release --locked --target $triple --target-dir $build }
finally { Remove-Item Env:CARGO_ENCODED_RUSTFLAGS }
if ($LASTEXITCODE) { throw 'build failed' }
$exe = Join-Path $build "$triple\release\trtx.exe"

$bytes = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
if ($bytes -match '(?i)vcruntime\d+\.dll') { throw 'the exe still needs the Visual C++ runtime' }
if ($bytes.IndexOf($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw 'the exe contains your home folder path' }

# Licence texts of everything linked in, each distinct text once.
$ids = @{}
$meta.resolve.nodes | ForEach-Object { $ids[$_.id] = $true }
$texts = [ordered]@{}
$list = @('Rust standard library (MIT OR Apache-2.0)')
foreach ($p in $meta.packages | Where-Object { $ids[$_.id] -and $_.name -ne 'ttyrannosaurus-rtx' } | Sort-Object name, version) {
    $list += "$($p.name) $($p.version) ($($p.license)) $($p.repository)"
    Get-ChildItem (Split-Path $p.manifest_path) -File | Where-Object { $_.Name -match '^(LICEN[SC]E|COPYING|NOTICE|UNLICENSE)' } | ForEach-Object {
        $t = [IO.File]::ReadAllText($_.FullName).Replace("`r`n", "`n").Trim()
        if (-not $texts.Contains($t)) { $texts[$t] = @() }
        $texts[$t] += "$($p.name) $($p.version)"
    }
}
$list += 'Windows Console: conpty.dll and OpenConsole.exe (MIT) https://github.com/microsoft/terminal'
$texts[[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'console-LICENSE.txt')).Replace("`r`n", "`n").Trim()] = @('Windows Console')
$all = $texts.Keys -join "`n"
foreach ($need in 'Microsoft Corporation', 'Apache License', 'Boost Software License', 'Permission is hereby granted, free of charge') {
    if (-not $all.Contains($need)) { throw "licence text missing: $need" }
}
$rule = '=' * 78
$notice = @('TTYrannosaurus RTX is built from these projects. Where a project offers a choice of'
    'licences and ships no licence file, it is used under Apache-2.0. All texts follow.', '') + $list
foreach ($t in $texts.Keys) { $notice += '', $rule, ($texts[$t] -join ', '), $rule, $t }

$name = "ttyrannosaurus-rtx-$version-windows-x64"
$stage = Join-Path $build $name
$zip = Join-Path $build "$name.zip"
foreach ($old in $stage, $zip, "$stage-check") { if (Test-Path $old) { Remove-Item -Recurse -Force $old } }
New-Item -ItemType Directory $stage | Out-Null
Copy-Item $exe $stage
& (Join-Path $PSScriptRoot 'console.ps1') $stage
Copy-Item LICENSE (Join-Path $stage 'LICENSE.txt')
Copy-Item release\README.txt $stage
[IO.File]::WriteAllText((Join-Path $stage 'THIRD-PARTY-LICENSES.txt'), ($notice -join "`n").Replace("`n", "`r`n"))
Compress-Archive $stage $zip

# Compress-Archive can skip a locked file without failing, so unpack it and run what is really inside.
Expand-Archive $zip "$stage-check"
$inside = Join-Path "$stage-check" $name
foreach ($f in 'trtx.exe', 'conpty.dll', 'OpenConsole.exe', 'README.txt', 'LICENSE.txt', 'THIRD-PARTY-LICENSES.txt') {
    $a = (Get-FileHash (Join-Path $stage $f)).Hash
    if ((Get-FileHash (Join-Path $inside $f)).Hash -ne $a) { throw "$f is wrong in the zip" }
}
$help = & (Join-Path $inside 'trtx.exe') --help | Out-String
if ($LASTEXITCODE -or $help -notmatch 'every character is a 3D object') { throw 'the zipped exe does not run' }

"{0}  ({1:n1} MB)" -f $zip, ((Get-Item $zip).Length / 1MB)
"sha256 " + (Get-FileHash $zip).Hash.ToLower()
