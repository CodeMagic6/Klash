# 从本机 ChromeGo 绿色包复制运行时资源到 Klash
# 用法： powershell -ExecutionPolicy Bypass -File scripts/copy-from-chromego.ps1 -Source "C:\Users\KaiHsens\Desktop\ChromeGo"
param(
    [string]$Source = ""
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$core = Join-Path $root "runtime\core"
New-Item -ItemType Directory -Path $core -Force | Out-Null

if (-not $Source) {
    $candidates = @(
        "C:\Users\$env:USERNAME\Desktop\ChromeGo",
        "D:\ChromeGo",
        "C:\ChromeGo"
    )
    $Source = $candidates | Where-Object { Test-Path (Join-Path $_ "clash.meta") } | Select-Object -First 1
}

if (-not $Source -or -not (Test-Path (Join-Path $Source "clash.meta"))) {
    throw "未找到 ChromeGo 目录，请用 -Source 指定路径"
}

Write-Host "==> 源目录：$Source"

Copy-Item (Join-Path $Source "clash.meta\clash.meta-windows-386.exe") (Join-Path $core "mihomo.exe") -Force
Copy-Item (Join-Path $Source "clash.meta\Country.mmdb") (Join-Path $core "Country.mmdb") -Force
Copy-Item (Join-Path $Source "clash.meta\GeoSite.dat") (Join-Path $core "GeoSite.dat") -Force

$wintun = Join-Path $Source "Xray\wintun.dll"
if (Test-Path $wintun) {
    Copy-Item $wintun (Join-Path $core "wintun.dll") -Force
    Write-Host "==> wintun.dll 已复制（TUN 模块可用）"
} else {
    Write-Host "!! 未找到 Xray\wintun.dll，TUN 模式将不可用" -ForegroundColor Yellow
}

$profile = Join-Path $root "profiles\default.yaml"
if (-not (Test-Path $profile)) {
    Copy-Item (Join-Path $Source "clash.meta\config.yaml") $profile -Force
    Write-Host "==> 已复制默认节点配置 profiles\default.yaml"
}

Write-Host ""
Write-Host "完成，运行时资源已就绪：" -ForegroundColor Green
Get-ChildItem $core | Select-Object Name, Length | Format-Table -AutoSize
