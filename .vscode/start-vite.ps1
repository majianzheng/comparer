# 启动 Vite dev server（供 .vscode/tasks.json 的 dev: vite 任务使用）
# 输出 [dev] starting Vite / [dev] Vite ready 两个标记，供 VSCode 后台任务匹配。
#
# 注意：这里不用 Start-Process —— 本机环境里同时存在 HTTPS_PROXY 与 https_proxy，
# Start-Process 构造环境字典时会因大小写重复直接抛 ArgumentException。
# 改用 Start-Job 起子进程，再轮询端口判断就绪。
$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

$Port = 5199   # 与 src-tauri/tauri.conf.json 的 devUrl 保持一致

Write-Output '[dev] starting Vite'

$job = Start-Job -ScriptBlock {
    param($Dir, $P)
    Set-Location $Dir
    & node 'node_modules/vite/bin/vite.js' '--port' "$P" '--strictPort' 2>&1
} -ArgumentList $Root, $Port

# 等端口就绪（最多 60s）；失败也要显式报错，否则任务会一直挂着
$ready = $false
for ($i = 0; $i -lt 120; $i++) {
    if ((Get-Job -Id $job.Id).State -ne 'Running') { break }
    try {
        $client = New-Object System.Net.Sockets.TcpClient
        $client.Connect('127.0.0.1', $Port)
        $client.Close()
        $ready = $true
        break
    }
    catch { Start-Sleep -Milliseconds 500 }
}

if (-not $ready) {
    Write-Output "[dev] error: Vite 启动失败或端口 $Port 被占用"
    Receive-Job $job | ForEach-Object { Write-Output "    $_" }
    Stop-Job $job -ErrorAction SilentlyContinue
    Remove-Job $job -Force -ErrorAction SilentlyContinue
    exit 1
}

Write-Output "[dev] Vite ready on http://127.0.0.1:$Port"

# 持续转发 Vite 输出并保持任务存活（VSCode 停止任务时由 stop-dev.ps1 兜底清理）
while ((Get-Job -Id $job.Id -ErrorAction SilentlyContinue).State -eq 'Running') {
    Receive-Job $job
    Start-Sleep -Milliseconds 400
}
Receive-Job $job | Out-String | Write-Output
