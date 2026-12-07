# Builds the release exe and writes the two download files into dist\:
#   LightMouse-x.y.z-Setup.exe     installs itself (the file name contains "Setup")
#   LightMouse-x.y.z-Portable.exe  keeps its settings in LightMouse-data next to it
# Both are the same binary; LightMouse picks its mode from the file name.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\lightmouse.exe "dist\LightMouse-$version-Setup.exe" -Force
Copy-Item target\release\lightmouse.exe "dist\LightMouse-$version-Portable.exe" -Force
Get-ChildItem dist\*.exe | Select-Object Name, @{ n = 'KB'; e = { [math]::Round($_.Length / 1KB) } } | Format-Table -AutoSize
