# Builds the release EXE, the portable ZIP and (if Inno Setup is installed) ShredForge-Setup.exe.
# Usage: powershell -ExecutionPolicy Bypass -File scripts\package.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

# Cargo may build somewhere else (CARGO_TARGET_DIR); everything below follows it.
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root "target" }
$release = Join-Path $target "release"

cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$dist = Join-Path $root "dist"
New-Item -ItemType Directory -Force $dist | Out-Null

# The build script renders the icon into OUT_DIR; copy the newest one for the installer.
$ico = Get-ChildItem (Join-Path $release "build") -Recurse -Filter shredforge.ico | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$icoCopy = Join-Path $target "shredforge.ico"
Copy-Item $ico.FullName $icoCopy -Force

$stage = Join-Path $dist "portable"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item (Join-Path $release "ShredForge.exe") $stage
Copy-Item LICENSE (Join-Path $stage "LICENSE.txt")
Copy-Item docs/HOW-IT-WORKS.md (Join-Path $stage "HOW-IT-WORKS.txt")
Copy-Item CHANGELOG.md (Join-Path $stage "CHANGELOG.txt")
$zip = Join-Path $dist "ShredForge-$version-portable-x64.zip"
Remove-Item $zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip
Copy-Item (Join-Path $release "ShredForge.exe") (Join-Path $dist "ShredForge.exe") -Force
# Older portable ZIPs would otherwise pile up next to the new one.
Get-ChildItem $dist -Filter "ShredForge-*-portable-x64.zip" | Where-Object { $_.FullName -ne $zip } | Remove-Item -Force

$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if ($iscc) {
    & $iscc "/DAppVersion=$version" "/DExeDir=$release" "/DIcoFile=$icoCopy" installer\ShredForge.iss
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed" }
} else {
    Write-Warning "Inno Setup 6 not found: skipping ShredForge-Setup.exe (winget install JRSoftware.InnoSetup)"
}
$size = (Get-Item (Join-Path $release "ShredForge.exe")).Length / 1MB
Write-Host ("ShredForge.exe {0:N2} MB" -f $size)
Get-ChildItem $dist -File | Format-Table Name, @{n="MB";e={"{0:N2}" -f ($_.Length/1MB)}}
