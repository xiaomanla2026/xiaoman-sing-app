# M1 最小壳的可交互验证：找 Rust 壳的主窗口 → 读 UIA 树 → 依次验证
#   首页 → 歌库（全部歌曲）→ 学歌页 → 学歌进度（列表；只有进行中任务才展开只读工作流节点图）→ 返回首页
# 用法：powershell -NoProfile -ExecutionPolicy Bypass -File tests/verify_m1.ps1
# 注意：本文件必须保存为 UTF-8 with BOM；变量别叫 $home（PowerShell 只读自动变量）。
param([string]$ProcName = "xiaoman-rust-shell")
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

function Get-Main([string]$name) {
  Get-Process -Name $name -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero } | Select-Object -First 1
}
function Get-Root($p) { [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle) }
function Get-Names($root, [int]$max = 80) {
  $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
  $r = @()
  foreach ($a in $all) {
    $n = $a.Current.Name
    if ($n) { $r += (($a.Current.ControlType.ProgrammaticName -replace 'ControlType\.', '') + ':' + $n) }
    if ($r.Count -ge $max) { break }
  }
  return $r
}
function Invoke-BtnRegex($root, [string]$pattern) {
  $ct = [System.Windows.Automation.ControlType]::Button
  $typeCond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, $ct)
  $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $typeCond)
  foreach ($b in $all) {
    if ($b.Current.Name -match $pattern) {
      $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
      return $b.Current.Name
    }
  }
  return $null
}
function Refresh {
  param([string]$name)
  Start-Sleep -Milliseconds 1500
  $p = Get-Main $name
  return @{ p = $p; root = (Get-Root $p) }
}

$pass = 0; $total = 0
$p = Get-Main $ProcName
if (-not $p) { Write-Output "FAIL no window for $ProcName"; exit 1 }
$root = Get-Root $p

# 若当前不在首页（例如上次停在学歌进度），先点主导航「歌库」/「首页」回到首页
$names0 = Get-Names $root
if (-not (($names0 -join ' ') -match '今天想听什么')) {
  [void](Invoke-BtnRegex $root '^(首页|歌库)$')
  $s = Refresh $ProcName; $root = $s.root
}

# [1] 首页
$total++; $names = Get-Names $root
if (($names -join ' ') -match '今天想听什么|学首新歌') { $pass++; Write-Output "[1] 首页可交互: PASS" } else { Write-Output "[1] 首页可交互: FAIL" }

# [2] 歌库（点首页「全部 N 首 →」进入全部歌曲页）
$clicked = Invoke-BtnRegex $root '^全部.*首'
$s = Refresh $ProcName; $root = $s.root; $names = Get-Names $root
$total++
if ($clicked -and (($names -join ' ') -match '全部歌曲')) { $pass++; Write-Output "[2] 歌库（全部歌曲）可交互: PASS (clicked: $clicked)" } else { Write-Output "[2] 歌库: FAIL (clicked: $clicked)"; Write-Output ($names -join ' | ') }

# [3] 学歌页（主导航「学歌」）
$clicked = Invoke-BtnRegex $root '^学歌$'
$s = Refresh $ProcName; $root = $s.root; $names = Get-Names $root
$total++
if ($clicked -and (($names -join ' ') -match '学一首')) { $pass++; Write-Output "[3] 学歌页可交互: PASS (clicked: $clicked)" } else { Write-Output "[3] 学歌页: FAIL (clicked: $clicked)"; Write-Output ($names -join ' | ') }

# [4] 学歌进度（「看学歌进度」→ 进度列表；2026-12-22 UI 调整后只有进行中的任务才显示工作流图，历史完成/失败只留一条）
$clicked = Invoke-BtnRegex $root '^看学歌进度'
$s = Refresh $ProcName; $root = $s.root; $names = Get-Names $root
$total++
if ($clicked -and (($names -join ' ') -match '(学会了|听听|展开其余|学歌进度)')) { $pass++; Write-Output "[4] 学歌进度可交互: PASS (clicked: $clicked)" } else { Write-Output "[4] 学歌进度: FAIL (clicked: $clicked)"; Write-Output ($names -join ' | ') }

# [5] 回首页（「← 返回」是退回上一页=歌库；回首页点「首页」或主导航「歌库」）
$back = Invoke-BtnRegex $root '^(首页|歌库)$'
$s = Refresh $ProcName; $root = $s.root; $names = Get-Names $root
$total++
if (($names -join ' ') -match '今天想听什么') { $pass++; Write-Output "[5] 返回首页: PASS (clicked: $back)" } else { Write-Output "[5] 返回首页: FAIL (clicked: $back)"; Write-Output ($names -join ' | ') }

Write-Output "RESULT: $pass/$total PASS"
if ($pass -ne $total) { exit 1 }
