<#
.SYNOPSIS
  Comparer 一键编译 + 打包。

.DESCRIPTION
  1) vite build          -> dist/
  2) cargo build release -> target/release/comparer.exe（带 custom-protocol，前端内嵌）
  3) 校验 exe 真的内嵌了本次 dist 资源（防止再出现「无法访问此页面」）
  4) 组装 staging：comparer.exe + WebView2Loader.dll（约 7 MB）
  5) packer 打出自解压安装包 -> dist/Comparer_Setup_<version>.exe

  默认不随包 WebView2 运行时（Win10 1803+ / Win11 都自带，安装包只有几 MB）；
  离线机器或需要锁定浏览器版本时再加 -WithRuntime。

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\build.ps1
  powershell -ExecutionPolicy Bypass -File scripts\build.ps1 -NoPackage      # 只编译
  powershell -ExecutionPolicy Bypass -File scripts\build.ps1 -WithRuntime    # 内置 WebView2 运行时（约 180 MB）

.NOTES
  WEBVIEW2_DIR 环境变量可覆盖固定版运行时目录，默认 D:\soft\webview2。
#>
param(
    [switch]$NoPackage,
    [switch]$WithRuntime,
    [switch]$NoFrontend,
    [switch]$KeepStaging,
    [string]$WebView2Dir = ''
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
$TauriDir = Join-Path $Root 'src-tauri'
$DistDir = Join-Path $Root 'dist'
$StageDir = Join-Path $Root 'build\staging'
$ReleaseExe = Join-Path $TauriDir 'target\release\comparer.exe'

function Write-Step([string]$Text) {
    Write-Host ''
    Write-Host "==> $Text" -ForegroundColor Cyan
}

function Fail([string]$Text) {
    Write-Host ''
    Write-Host "ERROR: $Text" -ForegroundColor Red
    exit 1
}

function Invoke-Checked([string]$File, [string[]]$Arguments, [string]$WorkDir) {
    Push-Location $WorkDir
    try {
        & $File @Arguments
        if ($LASTEXITCODE -ne 0) { Fail "$File 退出码 $LASTEXITCODE" }
    }
    finally { Pop-Location }
}

$Started = Get-Date
Write-Host "Comparer 构建" -ForegroundColor Green
Write-Host "  项目: $Root"

# ---------- 0. 环境与版本 ----------
Write-Step '0/6 检查构建环境'
foreach ($tool in @('cargo', 'node')) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) { Fail "未找到 $tool，请确认已加入 PATH" }
}
$Conf = Get-Content (Join-Path $TauriDir 'tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$Version = $Conf.version
Write-Host "  cargo : $((cargo --version) -join ' ')"
Write-Host "  node  : $(node --version)"
Write-Host "  版本  : $Version"

# ---------- 1. 前端 ----------
if ($NoFrontend) {
    if (-not (Test-Path (Join-Path $DistDir 'index.html'))) { Fail 'dist 不存在，不能跳过前端构建' }
    Write-Step '1/6 跳过前端构建（-NoFrontend）'
}
else {
    Write-Step '1/6 构建前端（vite）'
    Invoke-Checked 'node' @('node_modules/vite/bin/vite.js', 'build') $Root
    if (-not (Test-Path (Join-Path $DistDir 'index.html'))) { Fail 'vite 构建后没有 dist/index.html' }
}

# ---------- 2. 编译 ----------
Write-Step '2/6 编译 Rust（release + custom-protocol）'
# custom-protocol 必须显式打开：否则 tauri 判定为 dev，不内嵌前端，
# 运行时去连 devUrl，用户看到的就是「无法访问此页面」。
Invoke-Checked 'cargo' @('build', '--release', '--features', 'custom-protocol') $TauriDir
if (-not (Test-Path $ReleaseExe)) { Fail "未生成 $ReleaseExe" }

# ---------- 3. 校验内嵌 ----------
Write-Step '3/6 校验 exe 已内嵌本次前端资源'
$Entry = Get-ChildItem (Join-Path $DistDir 'assets') -Filter 'index-*.js' | Select-Object -First 1
if (-not $Entry) { Fail 'dist/assets 下没有 index-*.js' }
$Bytes = [System.IO.File]::ReadAllBytes($ReleaseExe)
$Ascii = [System.Text.Encoding]::GetEncoding(28591).GetString($Bytes)   # Latin1，避免 UTF-8 解码丢字节
if ($Ascii.IndexOf($Entry.Name, [StringComparison]::Ordinal) -lt 0) {
    Fail "exe 内没有 $($Entry.Name)：说明前端没内嵌，运行时会出现「无法访问此页面」。`n      请确认编译带了 --features custom-protocol。"
}
$ExeSize = [Math]::Round((Get-Item $ReleaseExe).Length / 1MB, 2)
Write-Host "  已内嵌 $($Entry.Name)（exe ${ExeSize} MB）" -ForegroundColor DarkGray

if ($NoPackage) {
    Write-Step '完成（-NoPackage，未打包）'
    Write-Host "  产物: $ReleaseExe" -ForegroundColor Green
    exit 0
}

# ---------- 4. 打安装包 ----------
$Packer = (Get-Command 'packer.exe' -ErrorAction SilentlyContinue)
if (-not $Packer) { $Packer = (Get-Command 'packer' -ErrorAction SilentlyContinue) }
if (-not $Packer) { Fail '未找到 packer（可执行 packer --help 查看用法，确认已加入 PATH）' }
Write-Host "  packer: $($Packer.Source)"

if (Test-Path $StageDir) { Remove-Item $StageDir -Recurse -Force }
New-Item -ItemType Directory -Path $StageDir -Force | Out-Null

Write-Step '4/6 组装安装目录'
Copy-Item $ReleaseExe (Join-Path $StageDir 'comparer.exe') -Force

# WebView2Loader.dll 必须与 exe 同目录：exe 导入表里它是动态加载的，
# 少了它进程会在 main 之前就以 0xC0000135 退出（表现为双击没反应/闪退）。
$Loader = Join-Path $TauriDir 'target\release\WebView2Loader.dll'
if (-not (Test-Path $Loader)) { Fail "缺少 $Loader（cargo 构建产物，检查是否用了 GNU 工具链并完成了构建）" }
Copy-Item $Loader $StageDir -Force
Write-Host "  WebView2Loader.dll（$([Math]::Round((Get-Item $Loader).Length / 1KB)) KB）"

if ($WithRuntime) {
    if (-not $WebView2Dir) {
        $WebView2Dir = if ($env:WEBVIEW2_DIR) { $env:WEBVIEW2_DIR } else { 'D:\soft\webview2' }
    }
    if (-not (Test-Path (Join-Path $WebView2Dir 'msedgewebview2.exe'))) {
        Fail "未找到 WebView2 固定版运行时：$WebView2Dir\msedgewebview2.exe`n      不加 -WithRuntime 即可打出依赖系统运行时的精简包。"
    }
    # 目录名必须是 webview2：程序按 <exe>\webview2\msedgewebview2.exe 探测（见 src/webview2.rs）
    $WvTarget = Join-Path $StageDir 'webview2'
    Write-Host "  -WithRuntime：复制运行时 $WebView2Dir -> webview2\（约 547 MB）"
    # 直接调用而不是 Start-Process：后者在含 HTTPS_PROXY/https_proxy 的环境里会因大小写冲突抛异常
    & robocopy.exe $WebView2Dir $WvTarget /E /NFL /NDL /NJH /NJS /R:1 /W:1 | Out-Null
    # robocopy: 0-7 都算成功（1=有复制，3=有新增）
    if ($LASTEXITCODE -ge 8) { Fail "robocopy 复制运行时失败（退出码 $LASTEXITCODE）" }
    if (-not (Test-Path (Join-Path $WvTarget 'msedgewebview2.exe'))) { Fail '运行时复制不完整：缺少 msedgewebview2.exe' }
}
else {
    Write-Host '  不随包运行时（依赖系统 WebView2）' -ForegroundColor DarkGray
}

$ReadmeLines = @(
    "Comparer $Version",
    "=================",
    "",
    "comparer.exe          主程序（前端已内嵌，无需额外资源）",
    "WebView2Loader.dll    WebView2 加载器（必须与 exe 同目录，缺失会闪退）",
    "EBWebView\            WebView2 用户数据目录（首次运行自动创建，随程序目录走）",
    ""
)
if ($WithRuntime) {
    $ReadmeLines += "webview2\             WebView2 固定版运行时（随包分发，优先于系统运行时）"
    $ReadmeLines += ""
}
$ReadmeLines += "Windows 10 1803 及以上 / Windows 11 已内置 WebView2 运行时，无需额外安装。"
$ReadmeLines += "卸载请使用「设置 -> 应用」中的 Comparer 条目，或用安装目录下的 uninstall.exe。"
Set-Content -Path (Join-Path $StageDir 'README.txt') -Value $ReadmeLines -Encoding UTF8

foreach ($f in @('comparer.exe', 'WebView2Loader.dll')) {
    if (-not (Test-Path (Join-Path $StageDir $f))) { Fail "安装目录缺少 $f" }
}

# ---------- 5. packer ----------
Write-Step '5/6 生成安装包（packer）'
New-Item -ItemType Directory -Path $DistDir -Force | Out-Null
$Suffix = if ($WithRuntime) { '_bundled' } else { '' }
$Setup = Join-Path $DistDir ("Comparer_Setup_{0}{1}.exe" -f $Version, $Suffix)
if (Test-Path $Setup) { Remove-Item $Setup -Force }

$Logo = Join-Path $TauriDir 'icons\128x128.png'
if (-not (Test-Path $Logo)) { Fail "缺少安装包图标: $Logo" }

$PackerArgs = @(
    '--input', $StageDir,
    '--output', $Setup,
    '--name', 'Comparer',
    '--version', $Version,
    '--publisher', 'Comparer',
    '--exe', 'comparer.exe',
    '--logo', $Logo,
    '--exclude', '*.pdb',
    '--exclude', '*.bak'
)
# 只有随包运行时才需要补 AppContainer 权限（系统运行时不需要）
if ($WithRuntime) {
    $PackerArgs += @('--script-install-end', (Join-Path $Root 'scripts\webview2-acl.ps1'))
}
# packer 的进度是每 128KB 一行，直接输出会刷屏：重定向到日志，失败时再回显尾部
$PackLog = Join-Path $Root 'build\packer.log'
Write-Host '  压缩中（日志见 build\packer.log）'
& $Packer.Source @PackerArgs *> $PackLog
if ($LASTEXITCODE -ne 0) {
    # 实测偶发 0xC0000005（安全软件/加密驱动插手文件读取时），重试一次基本都能过
    Write-Host "  首次打包失败（退出码 $LASTEXITCODE），重试一次…" -ForegroundColor Yellow
    Start-Sleep -Milliseconds 800
    & $Packer.Source @PackerArgs *> $PackLog
}
if ($LASTEXITCODE -ne 0) {
    Write-Host ''
    Get-Content $PackLog -Tail 20 | ForEach-Object { Write-Host "    $_" }
    Fail "packer 打包失败（退出码 $LASTEXITCODE）"
}
if (-not (Test-Path $Setup)) { Fail 'packer 未生成安装包' }

# ---------- 6. 收尾 ----------
Write-Step '6/6 完成'
$SetupSize = [Math]::Round((Get-Item $Setup).Length / 1MB, 1)
$Elapsed = [Math]::Round(((Get-Date) - $Started).TotalSeconds, 1)
Write-Host "  安装包: $Setup (${SetupSize} MB)" -ForegroundColor Green
Write-Host "  安装目录: $StageDir"
Write-Host "  耗时: ${Elapsed}s"
if (-not $KeepStaging) {
    # staging 里那份 547MB 运行时不值得留，需要时重新复制
    Write-Host '  提示: build\staging 保留，方便再次打包；下次构建会自动重建' -ForegroundColor DarkGray
}
