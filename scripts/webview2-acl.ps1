# WebView2 固定版运行时授权（packer 的 --script-install-end）
# 安装器把安装目录作为 argv[1] 传入，同时提供 PACKER_INSTALL_DIR 兜底。
# WebView2 120+ 在 Win10 上要求 ALL APPLICATION PACKAGES /
# ALL RESTRICTED APPLICATION PACKAGES 对运行时目录有读+执行权限，
# 否则 WebView2 会以 0x80070002 启动失败（白屏/无法访问此页面）。
param([string]$InstallDir)

if (-not $InstallDir) { $InstallDir = $env:PACKER_INSTALL_DIR }
if (-not $InstallDir) { exit 0 }

$dir = Join-Path $InstallDir 'webview2'
if (-not (Test-Path (Join-Path $dir 'msedgewebview2.exe'))) { exit 0 }

foreach ($sid in @('*S-1-15-2-1', '*S-1-15-2-2')) {
    $rule = '{0}:(OI)(CI)(RX)' -f $sid
    & icacls.exe $dir /grant $rule | Out-Null
}
exit 0
