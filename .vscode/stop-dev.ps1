# 开发环境清理：结束残留 comparer.exe 与 5199 端口上的 Vite 进程树
# 用在 F5 之前（dev: cleanup）和停止调试之后（postDebugTask）。
$ErrorActionPreference = 'SilentlyContinue'
$Port = 5199

# 1. 结束本项目启动的 comparer.exe（调试/上次运行残留）
Get-Process -Name 'comparer' | ForEach-Object {
    Write-Output "[cleanup] 结束 comparer.exe (PID $($_.Id))"
    Stop-Process -Id $_.Id -Force
}

# 2. 结束占用 5199 的进程树（Vite）
$conns = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue
foreach ($pid in ($conns | Select-Object -ExpandProperty OwningProcess -Unique)) {
    Write-Output "[cleanup] 结束端口 $Port 上的进程树 (PID $pid)"
    & taskkill.exe /PID $pid /T /F | Out-Null
}

# 3. 兜底：按命令行匹配残留的 vite（node 进程被杀时父进程可能已退出）
Get-CimInstance Win32_Process -Filter "Name = 'node.exe'" | Where-Object {
    $_.CommandLine -and $_.CommandLine -like '*node_modules/vite/bin/vite.js*'
} | ForEach-Object {
    Write-Output "[cleanup] 结束残留 vite (PID $($_.ProcessId))"
    Stop-Process -Id $_.ProcessId -Force
}

Write-Output '[cleanup] done'
exit 0
