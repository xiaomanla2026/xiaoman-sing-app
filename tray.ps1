# 小满的歌 · 系统托盘图标
# 点击图标 = 打开/唤回界面；右键 = 打开 / 退出
# 用 PowerShell 起，不需要额外依赖（.NET Framework 自带 WinForms）

$ErrorActionPreference = 'SilentlyContinue'
# 单实例：已经有一个托盘在跑就直接退出
$mutex = New-Object System.Threading.Mutex($false, "Global\XiaomanSingTray")
if (-not $mutex.WaitOne(0)) { exit }
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$iconPath = Join-Path $here "ui\app\favicon.ico"
$vbs = Join-Path $here "启动.vbs"

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

$icon = New-Object System.Windows.Forms.NotifyIcon
if (Test-Path $iconPath) {
    $icon.Icon = New-Object System.Drawing.Icon($iconPath, 32, 32)
} else {
    $icon.Icon = [System.Drawing.SystemIcons]::Application
}
$icon.Text = "小满的歌"
$icon.Visible = $true

$open = {
    Start-Process -FilePath "wscript.exe" -ArgumentList "`"$vbs`"" -WindowStyle Hidden
}

$menu = New-Object System.Windows.Forms.ContextMenuStrip
$itemOpen = $menu.Items.Add("打开小满的歌")
$itemOpen.add_Click($open)
$itemSep = $menu.Items.Add("-")
$itemExit = $menu.Items.Add("退出（关掉服务）")
$itemExit.add_Click({
    # 关掉本机 17890 上的软件服务
    try {
        $line = netstat -ano | Select-String ":17890 .*LISTENING"
        if ($line) {
            $pid = ($line -split '\s+')[-1]
            Stop-Process -Id $pid -Force -ErrorAction SilentlyContinue
        }
    } catch {}
    $icon.Visible = $false
    $icon.Dispose()
    [System.Windows.Forms.Application]::Exit()
    exit
})

$icon.ContextMenuStrip = $menu
$icon.BalloonTipTitle = "小满的歌"
$icon.BalloonTipText = "在右下角托盘里，点我打开界面"
$icon.ShowBalloonTip(4000)
$icon.add_MouseClick({ if ($_.Button -eq [System.Windows.Forms.MouseButtons]::Left) { & $open } })
$icon.add_DoubleClick({ & $open })

[System.Windows.Forms.Application]::Run()
