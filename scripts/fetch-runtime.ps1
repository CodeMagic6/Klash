# 从官方 Release 拉取 Klash 运行时资源（mihomo 内核 + wintun 驱动 + geo 数据）
# 用法： powershell -ExecutionPolicy Bypass -File scripts/fetch-runtime.ps1
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$root = Split-Path -Parent $PSScriptRoot
$core = Join-Path $root "runtime\core"
New-Item -ItemType Directory -Path $core -Force | Out-Null

$arch = if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "arm64" } else { "386" }
$mihomoVersion = "v1.19.30"
$wintunVersion = "0.14.1"

function Get-Json($url) {
    return Invoke-RestMethod -Uri $url -Headers @{ "User-Agent" = "Klash-Fetch" } -TimeoutSec 60
}

Write-Host "==> 查询 mihomo 最新版本"
try {
    $latest = Get-Json "https://api.github.com/repos/MetaCubeX/mihomo/releases/latest"
    $mihomoVersion = $latest.tag_name
} catch {
    Write-Host "    查询失败，使用内置版本 $mihomoVersion"
}

Write-Host "==> 下载 mihomo $mihomoVersion ($arch)"
$mihomoAssets = (Get-Json "https://api.github.com/repos/MetaCubeX/mihomo/releases/tags/$mihomoVersion").assets
$asset = $mihomoAssets | Where-Object { $_.name -like "*windows-$arch*" -and $_.name -like "*.zip" } | Select-Object -First 1
if (-not $asset) { throw "未找到 windows-$arch 的 mihomo 发布包" }

$tmp = Join-Path $env:TEMP ("mihomo-" + [guid]::NewGuid() + ".zip")
Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $tmp -TimeoutSec 300
Expand-Archive -Path $tmp -DestinationPath (Join-Path $env:TEMP "mihomo-extract") -Force
$exe = Get-ChildItem (Join-Path $env:TEMP "mihomo-extract") -Filter "*.exe" -Recurse | Select-Object -First 1
Copy-Item $exe.FullName (Join-Path $core "mihomo.exe") -Force
Remove-Item $tmp -Force

Write-Host "==> 下载 geo 数据"
try {
    Invoke-WebRequest -Uri "https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/country.mmdb" -OutFile (Join-Path $core "Country.mmdb") -TimeoutSec 300
    Invoke-WebRequest -Uri "https://github.com/MetaCubeX/meta-rules-dat/releases/download/latest/geosite.dat" -OutFile (Join-Path $core "GeoSite.dat") -TimeoutSec 300
} catch {
    Write-Host "    geo 数据下载失败，可从 ChromeGo/clash.meta 目录复制 Country.mmdb 与 GeoSite.dat"
}

Write-Host "==> 下载 wintun $wintunVersion (TUN 模块依赖)"
$wintunZip = Join-Path $env:TEMP ("wintun-" + [guid]::NewGuid() + ".zip")
Invoke-WebRequest -Uri "https://www.wintun.net/builds/wintun-$wintunVersion.zip" -OutFile $wintunZip -TimeoutSec 300
Expand-Archive -Path $wintunZip -DestinationPath (Join-Path $env:TEMP "wintun-extract") -Force
$wintunDll = Join-Path $env:TEMP "wintun-extract\wintun\bin\x86\wintun.dll"
if (-not (Test-Path $wintunDll)) { $wintunDll = Join-Path $env:TEMP "wintun-extract\wintun\bin\amd64\wintun.dll" }
Copy-Item $wintunDll (Join-Path $core "wintun.dll") -Force
Remove-Item $wintunZip -Force

Write-Host ""
Write-Host "完成，运行时资源已就绪：" -ForegroundColor Green
Get-ChildItem $core | Select-Object Name, Length | Format-Table -AutoSize
