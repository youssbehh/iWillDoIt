# Construit la version Release, la version portable (ZIP) et l'installateur.
#   powershell -ExecutionPolicy Bypass -File packaging\build.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:LOCALAPPDATA\Programs\winlibs\mingw64\bin;$env:Path"

$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
Write-Host "iWillDoIt $version — build Release"
cargo build --release -p taskflow-app -p taskflow-mcp
if ($LASTEXITCODE -ne 0) { throw "échec de la compilation" }

$dist = "$root\dist"
New-Item -ItemType Directory -Force $dist | Out-Null

# Version portable : données dans .\data à côté de l'exécutable.
$portable = "$dist\iWillDoIt-portable"
Remove-Item -Recurse -Force $portable -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$portable\docs" | Out-Null
Copy-Item "$root\target\release\iWillDoIt.exe", "$root\target\release\iwilldoit-mcp.exe" $portable
Set-Content -Path "$portable\portable.flag" -Value "Les données sont stockées dans le dossier data à côté de iWillDoIt.exe." -Encoding UTF8
Get-ChildItem "$root\docs\*.md" | Copy-Item -Destination "$portable\docs"
$zip = "$dist\iWillDoIt-$version-portable.zip"
Remove-Item -Force $zip -ErrorAction SilentlyContinue
Compress-Archive -Path "$portable\*" -DestinationPath $zip
Write-Host "Portable : $zip"

# Installateur (Inno Setup 6, installé par utilisateur ou système).
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if ($iscc) {
    & $iscc "/DAppVersion=$version" "$root\packaging\taskflow.iss"
    if ($LASTEXITCODE -ne 0) { throw "échec de l'installateur" }
    Write-Host "Installateur : $dist\iWillDoIt-Setup-$version.exe"
} else {
    Write-Warning "Inno Setup 6 introuvable : installateur non généré (winget install JRSoftware.InnoSetup)."
}
