# Run from the project folder:  powershell -ExecutionPolicy Bypass -File scripts\check-env.ps1
$ok = $true
function Check($name, $pass, $fix) {
  if ($pass) { Write-Host "[ OK ] $name" -ForegroundColor Green }
  else { Write-Host "[FAIL] $name`n       -> $fix" -ForegroundColor Red; $script:ok = $false }
}
$node = Get-Command node -ErrorAction SilentlyContinue
Check "Node.js 20+" ($node -and ([int]((node -v) -replace 'v(\d+).*','$1') -ge 20)) "Install Node.js LTS from https://nodejs.org"
$cargo = Get-Command cargo -ErrorAction SilentlyContinue
Check "Rust (cargo)" ($null -ne $cargo) "Install from https://rustup.rs, then reopen this terminal"
if ($cargo) {
  $v = [version](((rustc --version) -split ' ')[1])
  Check "Rust 1.80 or newer (found $v)" ($v -ge [version]'1.80.0') "Run: rustup update"
  Check "MSVC toolchain" ((rustc -vV) -match 'x86_64-pc-windows-msvc') "Run: rustup default stable-x86_64-pc-windows-msvc"
}
$vs = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$hasCpp = (Test-Path $vs) -and ((& $vs -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath) -ne $null)
Check "Visual Studio Build Tools with 'Desktop development with C++'" $hasCpp "Install 'Build Tools for Visual Studio' and tick 'Desktop development with C++'"
$wv = Test-Path "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
Check "WebView2 runtime" ($wv -or (Test-Path "HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}")) "Install from https://developer.microsoft.com/microsoft-edge/webview2"
Check "Port 1420 free" (-not (Get-NetTCPConnection -LocalPort 1420 -State Listen -ErrorAction SilentlyContinue)) "Another program uses port 1420; close it"
if ($ok) { Write-Host "`nAll good. Now run: npm install ; npm run tauri dev" -ForegroundColor Cyan }
else { Write-Host "`nFix the FAIL items above, reopen the terminal, and run this again." -ForegroundColor Yellow }
