# 构建 Klash 绿色版：前端产物 -> Rust release 可执行文件 -> 复制到根目录
# 用法： powershell -ExecutionPolicy Bypass -File scripts/build.ps1
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

Write-Host "==> 检查运行时资源"
$core = Join-Path $root "runtime\core\mihomo.exe"
if (-not (Test-Path $core)) {
    throw "缺少 runtime\core\mihomo.exe，请先执行 scripts/fetch-runtime.ps1 或 scripts/copy-from-chromego.ps1"
}

Write-Host "==> 安装依赖（如缺失）"
if (-not (Test-Path (Join-Path $root "node_modules"))) {
    npm install
}

Write-Host "==> 构建前端 + Rust 发布版（tauri CLI 会自动启用 custom-protocol）"
npx tauri build --no-bundle

$built = Join-Path $root "src-tauri\target\release\klash.exe"
if (-not (Test-Path $built)) { throw "未找到构建产物：$built" }

$target = Join-Path $root "Klash.exe"
Copy-Item $built $target -Force
Write-Host ""
Write-Host "完成：$target" -ForegroundColor Green
Write-Host "可直接双击 Klash.exe 运行（runtime/ 与 profiles/ 需同目录）"
