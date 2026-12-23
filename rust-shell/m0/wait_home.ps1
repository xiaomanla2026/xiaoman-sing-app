# 小满的歌 M0 测量辅助：轮询主窗口的 UI Automation 树，直到首页特征按钮「学首新歌」出现。
# 由 measure_m0.py 启动；输出：READY（已加载 UIA）→ HOME <unix_ms> 或 TIMEOUT。
param([int]$TimeoutSec = 40, [string]$ProcName = 'xiaoman-sing')
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'SilentlyContinue'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
[Console]::Out.WriteLine('READY')
[Console]::Out.Flush()
$deadline = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() + $TimeoutSec * 1000
$cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, '学首新歌')
while ([DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() -lt $deadline) {
  $p = Get-Process -Name $ProcName -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | Select-Object -First 1
  if ($p) {
    try {
      $el = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
      $hit = $el.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
      if ($hit) {
        $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        [Console]::Out.WriteLine("HOME $now")
        [Console]::Out.Flush()
        exit 0
      }
    } catch { }
  }
  Start-Sleep -Milliseconds 40
}
[Console]::Out.WriteLine('TIMEOUT')
[Console]::Out.Flush()
exit 1
