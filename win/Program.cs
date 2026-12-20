using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

// 小满的歌 · 原生窗口（WebView2）
// Win32 原生窗口，没有浏览器的地址栏/右键菜单/标签页。
class MainForm : Form
{
    private const string LOADING_HTML = @"<!DOCTYPE html>
<html><head><meta charset='utf-8'><style>
html,body{height:100%;margin:0;background:#0c0e15;color:#e9edf7;font:14px/1.6 'Segoe UI','Microsoft YaHei',sans-serif}
.wrap{height:100%;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:18px}
.logo{width:64px;height:64px;border-radius:18px;display:grid;place-items:center;font-size:30px;
  background:linear-gradient(135deg,#6aa8ff,#b98bff);box-shadow:0 10px 40px #6aa8ff44}
h1{font-size:20px;margin:0;letter-spacing:1px}
p{color:#8b93a3;font-size:13px;margin:0}
.dots span{display:inline-block;width:6px;height:6px;border-radius:50%;background:#6aa8ff;margin:0 3px;
  animation:b 1.2s infinite ease-in-out}
.dots span:nth-child(2){animation-delay:.2s}.dots span:nth-child(3){animation-delay:.4s}
@keyframes b{0%,80%,100%{opacity:.25;transform:translateY(0)}40%{opacity:1;transform:translateY(-5px)}}
</style></head><body><div class='wrap'>
  <div class='logo'>🎤</div>
  <h1>小满的歌</h1>
  <div class='dots'><span></span><span></span><span></span></div>
  <p>正在启动服务，请稍候…</p>
</div></body></html>";
    private readonly WebView2 _web;
    private readonly string _url;
    private readonly bool _mini;
    private bool _playing;
    private MainForm _miniForm;

    public MainForm(string url, bool mini = false)
    {
        _url = url;
        _mini = mini;
        if (mini)
        {
            // 2026-12-20 迷你播放器：主窗口放歌时关到托盘，弹到桌面上的小工具窗（同一进程，同一 WebView2 数据目录）
            Text = "小满的歌 · 迷你播放器";
            StartPosition = FormStartPosition.Manual;
            // 2026-12-20：无边框悬浮迷你条——整个窗口就是那根圆角 Dock 条本身（不要系统蓝色标题栏/红×/边框），
            // 用 GDI+ Region 把窗口裁成 28px 圆角；空白处可按住拖动（页面发 xm-drag → WM_NCLBUTTONDOWN/HTCAPTION）。
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            MinimizeBox = false;
            MaximizeBox = false;
            AutoScaleMode = AutoScaleMode.None;
            BackColor = Color.FromArgb(244, 247, 252);
            ClientSize = new Size(660, 72);
        }
        else
        {
            Text = "小满的歌";
            StartPosition = FormStartPosition.CenterScreen;
            AutoScaleMode = AutoScaleMode.Dpi;
            AutoScaleDimensions = new SizeF(96F, 96F);
            MinimumSize = new Size(900, 640);
            ClientSize = new Size(1120, 740);
        }
        if (!mini) BackColor = Color.FromArgb(12, 14, 21);
        Icon = LoadIcon();

        _web = new WebView2();
        _web.Dock = DockStyle.Fill;
        if (!mini) _web.DefaultBackgroundColor = Color.FromArgb(12, 14, 21);
        Controls.Add(_web);

        if (!mini)
        {
            // 2026-12-20：事件驱动的唤回——主窗口建命名事件 Global\XiaomanSingShowEvent，用线程池阻塞等待（不占 CPU、不轮询）；
            // 托盘点开/第二实例 Set() 一下，这里立刻在 UI 线程 Show/还原/置前。Windows 上 Electron（如 DSH）、Chrome 等也是「单实例锁 + 第二实例通知第一实例」这套。
            try
            {
                bool madeNew;
                _showEvent = new EventWaitHandle(false, EventResetMode.AutoReset, "Global\\XiaomanSingShowEvent", out madeNew);
                LogLine("main: event created new=" + madeNew);
                _showWait = ThreadPool.RegisterWaitForSingleObject(_showEvent, (st, timedOut) =>
                {
                    try
                    {
                        LogLine("main: event signaled");
                        if (!IsDisposed) BeginInvoke(new Action(() => { LogLine("main: event show visible=" + Visible); ShowMainFromTray(); LogLine("main: after event show visible=" + Visible + " state=" + WindowState); }));
                    }
                    catch { }
                }, null, Timeout.Infinite, false);
            }
            catch (Exception ex) { LogLine("main: event init failed " + ex.Message); }
        }
        var initTask = InitAsync();
    }

    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        if (_mini)
        {
            // 用屏幕 DC 的 DPI（DeviceDpi 在 OnLoad 时可能还是 96，导致在 175% 缩放下只按 96 物理像素建窗，内容被放大挤爆）
            try { using (var sg = Graphics.FromHwnd(IntPtr.Zero)) _dpiScale = sg.DpiX / 96.0; } catch { _dpiScale = 1.0; }
            if (_dpiScale <= 0) _dpiScale = 1.0;
            _miniChromeH = 0;
            var wa0 = Screen.PrimaryScreen.WorkingArea;
            int wPhys = Math.Min((int)Math.Round(660 * _dpiScale), Math.Max(320, wa0.Width - 24));
            ClientSize = new Size(wPhys, (int)Math.Round(72 * _dpiScale));
            _miniClientH = 72;
            ApplyMiniRegion();
            Location = new Point(Math.Max(wa0.X, wa0.Right - Width - 18), Math.Max(wa0.Y, wa0.Bottom - Height - 12));
            return;
        }
        // DPI 感知下屏幕工作区是物理像素：窗口取工作区的 72%×80%，再钳到合理范围
        var wa = Screen.PrimaryScreen.WorkingArea;
        int w = (int)(wa.Width * 0.72);
        int h = (int)(wa.Height * 0.80);
        ClientSize = new Size(w, h);
        // 2026-12-13: 按新尺寸重新居中——CenterScreen 是构造时按旧尺寸算的，改完尺寸窗口会偏到右下
        Location = new Point(wa.X + (wa.Width - Width) / 2, wa.Y + (wa.Height - Height) / 2);
    }

    private int _miniClientH = 72;
    private int _miniChromeH = 0;
    private double _dpiScale = 1.0;
    [DllImport("user32.dll")]
    static extern bool ReleaseCapture();
    [DllImport("user32.dll")]
    static extern IntPtr SendMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    // 无边框迷你窗：圆角裁剪（半径 28 逻辑像素 × DPI）
    private void ApplyMiniRegion()
    {
        if (!_mini) return;
        try
        {
            // AddArc 的宽高是外接矩形（直径）：半径 28 逻辑像素 → d = 2r；x2 = w-d、y2 = h-d 才不裁掉最右/最下一列像素
            int r = (int)Math.Round(28 * _dpiScale), d = r * 2, w = Width, h = Height;
            if (w <= d || h <= d) return;
            using (var p = new System.Drawing.Drawing2D.GraphicsPath())
            {
                p.AddArc(0, 0, d, d, 180, 90);
                p.AddArc(w - d, 0, d, d, 270, 90);
                p.AddArc(w - d, h - d, d, d, 0, 90);
                p.AddArc(0, h - d, d, d, 90, 90);
                p.CloseFigure();
                var old = Region;
                Region = new Region(p);
                try { if (old != null) old.Dispose(); } catch { }
            }
        }
        catch { }
    }
    protected override void OnResize(EventArgs e)
    {
        base.OnResize(e);
        if (_mini) ApplyMiniRegion();
    }
    private LyricsForm _lyricsForm;
    // 2026-12-20：↑ 按钮弹/收的独立歌词卡片窗口（无边框圆角小窗，显示在迷你条上方居中；不挤占播放条窗口）
    private void ToggleLyricsWindow()
    {
        // 注意：xm-lyrics-toggle 是迷你窗自己的 WebView2 收到并处理的，所以这里的 this 就是迷你条窗体；
        // 不能像主窗口那样判断 _miniForm（迷你窗实例上它永远是 null，会直接 return，点了没反应）。
        if (!_mini && (_miniForm == null || _miniForm.IsDisposed)) return;
        var host = _mini ? (Form)this : _miniForm;
        if (_lyricsForm != null && !_lyricsForm.IsDisposed)
        {
            try { _lyricsForm.Close(); } catch { }
            _lyricsForm = null;
            return;
        }
        try
        {
            var lf = new LyricsForm(_url);
            lf.FormClosed += (s, e) => { if (ReferenceEquals(_lyricsForm, lf)) _lyricsForm = null; };
            _lyricsForm = lf;
            lf.Show();
            var wa = Screen.FromControl(host).WorkingArea;
            int x = Math.Max(wa.Left + 8, Math.Min(wa.Right - lf.Width - 8, host.Left + (host.Width - lf.Width) / 2));
            int y = host.Top - lf.Height - 10;
            if (y < wa.Top + 8) y = Math.Min(wa.Bottom - lf.Height - 8, host.Bottom + 10);
            lf.Location = new Point(x, Math.Max(wa.Top + 8, y));
            lf.Activate();
        }
        catch { _lyricsForm = null; }
    }

    private void ApplyMiniHeight(int logicalH)
    {
        if (!_mini) return;
        logicalH = Math.Max(60, Math.Min(640, logicalH));
        _miniClientH = logicalH;
        try
        {
            int physH = (int)Math.Round(logicalH * _dpiScale);
            var wa = Screen.FromControl(this).WorkingArea;
            int bottom = Bounds.Bottom;
            if (ClientSize.Height != physH) ClientSize = new Size(ClientSize.Width, physH);
            ApplyMiniRegion();
            if (wa.Width > 0 && wa.Height > 0)
            {
                // 变高/变矮时保持底边位置，别跑出屏幕
                int y = Math.Min(bottom, wa.Bottom - 12) - Height;
                y = Math.Max(wa.Top + 8, Math.Min(y, wa.Bottom - Height - 8));
                Location = new Point(Math.Max(wa.Left + 8, Math.Min(Location.X, wa.Right - Width - 8)), y);
            }
        }
        catch { }
    }

    private static string PrefFile()
    {
        var dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "XiaomanSing");
        return Path.Combine(dir, "close-pref.txt");
    }
    private static string StateDir()
    {
        return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "XiaomanSing");
    }
    private static string ShowRequestFile() { return Path.Combine(StateDir(), "show.request"); }
    private static void LogLine(string msg)
    {
        try { Directory.CreateDirectory(StateDir()); File.AppendAllText(Path.Combine(StateDir(), "restore.log"), DateTime.Now.ToString("MM-dd HH:mm:ss.fff") + " " + msg + "\r\n"); } catch { }
    }
    private EventWaitHandle _showEvent;
    private RegisteredWaitHandle _showWait;
    private static string ReadClosePref()
    {
        try { var f = PrefFile(); if (File.Exists(f)) return File.ReadAllText(f).Trim(); } catch { }
        return "";
    }
    private static void SaveClosePref(string v)
    {
        try { var f = PrefFile(); Directory.CreateDirectory(Path.GetDirectoryName(f)); File.WriteAllText(f, v); } catch { }
    }
    private static void KillServer()
    {
        try
        {
            foreach (var p in Process.GetProcessesByName("tray")) { try { p.Kill(); } catch { } }
        }
        catch { }
        try
        {
            var psi = new ProcessStartInfo("cmd.exe", "/c for /f \"tokens=5\" %a in ('netstat -ano ^| findstr :17890 ^| findstr LISTENING') do taskkill /F /PID %a");
            psi.WindowStyle = ProcessWindowStyle.Hidden;
            psi.CreateNoWindow = true;
            psi.UseShellExecute = false;
            Process.Start(psi).WaitForExit(5000);
        }
        catch { }
    }
    private const int WM_XM_SHOW = 0x8001;
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == WM_XM_SHOW && !_mini)
        {
            LogLine("WndProc WM_XM_SHOW received");
            // 2026-12-20：第二实例/托盘点「打开小满的歌」发来的唤回消息——由主窗口自己 Show/还原/前置，
            // 不能只在外部调 ShowWindow（WinForms 的 Visible 状态不同步，隐藏到托盘后唤不回来）
            ShowMainFromTray();
            return;
        }
        base.WndProc(ref m);
    }

    private void ShowMainFromTray()
    {
        if (_mini) return;
        LogLine("ShowMainFromTray called");
        if (_miniForm != null && !_miniForm.IsDisposed) { try { _miniForm.Close(); } catch { } _miniForm = null; }
        ShowInTaskbar = true;
        if (WindowState == FormWindowState.Minimized) WindowState = FormWindowState.Normal;
        Show();
        WindowState = FormWindowState.Normal;
        Activate();
        BringToFront();
    }

    protected override void OnVisibleChanged(EventArgs e)
    {
        base.OnVisibleChanged(e);
        // 主窗口重新出现（托盘点开/再次双击图标）：收起迷你播放器，避免两个窗重复
        if (!_mini && Visible && _miniForm != null && !_miniForm.IsDisposed)
        {
            try { _miniForm.Close(); } catch { }
            _miniForm = null;
        }
    }

    private void HideToTray()
    {
        Hide();
        // 2026-12-20：正在放歌时关闭窗口 → 把迷你播放器弹到桌面；没在放歌就只缩到托盘
        if (!_playing) return;
        if (_miniForm != null && !_miniForm.IsDisposed) { _miniForm.Show(); _miniForm.Activate(); return; }
        try
        {
            var f = new MainForm(_url, true);
            _miniForm = f;
            f.FormClosed += (s, ev) => { if (ReferenceEquals(_miniForm, f)) _miniForm = null; };
            f.Show();
        }
        catch { _miniForm = null; }
    }

    private string TargetUrl()
    {
        if (!_mini) return _url;
        return _url + (_url.Contains("?") ? "&" : "?") + "mini=1";
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        base.OnFormClosing(e);
        if (_mini) return; // 迷你窗自己关闭不拦
        if (e.CloseReason != CloseReason.UserClosing) return;
        var pref = ReadClosePref();
        if (pref == "tray") { e.Cancel = true; HideToTray(); return; }
        if (pref == "exit") return;
        var r = MessageBox.Show(
            "要全部退出，还是最小化到右下角托盘？\n\n是 = 全部退出（关掉窗口和服务）\n否 = 最小化到托盘（之后点托盘图标打开）",
            "小满的歌", MessageBoxButtons.YesNoCancel, MessageBoxIcon.Question);
        if (r == DialogResult.Cancel) { e.Cancel = true; return; }
        if (r == DialogResult.No) { SaveClosePref("tray"); e.Cancel = true; HideToTray(); return; }
        SaveClosePref("exit");
    }
    protected override void OnFormClosed(FormClosedEventArgs e)
    {
        base.OnFormClosed(e);
        if (_mini)
        {
            // 迷你条关了（主窗口回来/收起播放条/退出），歌词卡片跟着关
            try { if (_lyricsForm != null && !_lyricsForm.IsDisposed) _lyricsForm.Close(); } catch { }
            _lyricsForm = null;
            return;
        }
        if (_miniForm != null && !_miniForm.IsDisposed) { try { _miniForm.Close(); } catch { } _miniForm = null; }
        KillServer();
    }

    private Icon LoadIcon()
    {
        try
        {
            var ico = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "ui", "app", "favicon.ico");
            if (File.Exists(ico)) return new Icon(ico, 32, 32);
        }
        catch { }
        return SystemIcons.Application;
    }

    private async Task InitAsync()
    {
        try
        {
            var dataDir = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "XiaomanSing", "webview2");
            Directory.CreateDirectory(dataDir);
            var env = await CoreWebView2Environment.CreateAsync(null, dataDir, null);
            await _web.EnsureCoreWebView2Async(env);
            // 2026-12-20：固定缩放 1.0，避免沿用主窗口/该源的缓存缩放导致迷你窗内容被放大截断
            try { _web.ZoomFactor = 1.0; } catch { }
            // 2026-12-20：迷你条页面是透明底，WebView2 默认黑底会在圆角处露出四个小黑角 —— 把控件背景设成和窗体底色一致的浅色（主题消息里跟着换）
            if (_mini) { try { _web.DefaultBackgroundColor = Color.FromArgb(244, 247, 252); } catch { } }

            // 2026-12-20: WebView2 的原生右键菜单不受页面 preventDefault 控制，会和插件自己的右键菜单一起冒出来。
            // 这里彻底关掉原生菜单；输入框的剪切/复制/粘贴改由页面里的自绘菜单（走 /api/xm-clipboard）提供。
            _web.CoreWebView2.Settings.AreDefaultContextMenusEnabled = false;
            _web.CoreWebView2.Settings.AreBrowserAcceleratorKeysEnabled = false; // 关掉 Ctrl+F/Ctrl+P 这些
            _web.CoreWebView2.Settings.AreDevToolsEnabled = false;
            _web.CoreWebView2.Settings.IsStatusBarEnabled = false;

            // 2026-12-20：页面（main.tsx / 迷你播放器）通过 chrome.webview.postMessage 上报播放状态——关到托盘时据此决定弹不弹迷你播放器
            _web.CoreWebView2.WebMessageReceived += (s, ev) =>
            {
                try
                {
                    var j = ev.WebMessageAsJson ?? string.Empty;
                    if (j.Contains("\"type\":\"xm-state\"")) _playing = j.Contains("\"playing\":true");
                    // 迷你窗里点「停止并收起这条」：页面发 xm-close-mini，关掉这个迷你窗（服务/主窗口不动）
                    if (_mini && j.Contains("\"type\":\"xm-close-mini\"")) BeginInvoke(new Action(() => { try { Close(); } catch { } }));
                    // 2026-12-20：迷你条上的 ↑ 按钮 → 弹/收独立的歌词卡片窗口
                    if (_mini && j.Contains("\"type\":\"xm-lyrics-toggle\"")) BeginInvoke(new Action(() => { try { ToggleLyricsWindow(); } catch { } }));
                    // 无边框迷你条：按住条上空白处拖动窗口（页面发 xm-drag → 交给系统拖动标题栏）
                    if (_mini && j.Contains("\"type\":\"xm-drag\"")) BeginInvoke(new Action(() => { try { ReleaseCapture(); SendMessage(Handle, 0xA1, (IntPtr)0x2, IntPtr.Zero); } catch { } }));
                    // 主题：页面告知 day/night，窗体底色跟着换（无边框圆角条的底）
                    if (_mini && j.Contains("\"type\":\"xm-theme\""))
                    {
                        bool night = j.Contains("\"theme\":\"night\"");
                        BeginInvoke(new Action(() => { try { var bgc = night ? Color.FromArgb(11, 18, 38) : Color.FromArgb(244, 247, 252); BackColor = bgc; if (_mini) _web.DefaultBackgroundColor = bgc; } catch { } }));
                    }
                    // 2026-12-20：页面要求迷你窗改高度（播放条 96 / 歌单页 420）
                    if (_mini && j.Contains("\"type\":\"xm-mini-h\""))
                    {
                        var hm = Regex.Match(j, "\"h\"\\s*:\\s*(\\d+)");
                        int hh;
                        if (hm.Success && int.TryParse(hm.Groups[1].Value, out hh)) BeginInvoke(new Action(() => { try { ApplyMiniHeight(hh); } catch { } }));
                    }
                    // 2026-12-20：迷你窗歌单页「添加本地歌曲」→ 原生文件选择框拿绝对路径，回传给页面去 POST /song-import
                    if (j.Contains("\"type\":\"xm-pick-audio\""))
                    {
                        BeginInvoke(new Action(() =>
                        {
                            try
                            {
                                using (var dlg = new OpenFileDialog())
                                {
                                    dlg.Title = "添加本地歌曲";
                                    dlg.Multiselect = true;
                                    dlg.Filter = "音频文件|*.mp3;*.flac;*.wav;*.m4a;*.aac;*.ogg|所有文件|*.*";
                                    string[] picked;
                                    if (j.Contains("\"mode\":\"folder\""))
                                    {
                                        using (var fd = new FolderBrowserDialog())
                                        {
                                            fd.Description = "选择放音频的文件夹（子文件夹里也找）";
                                            fd.ShowNewFolderButton = false;
                                            if (fd.ShowDialog(this) != DialogResult.OK) return;
                                            picked = new[] { fd.SelectedPath };
                                        }
                                    }
                                    else
                                    {
                                        if (dlg.ShowDialog(this) != DialogResult.OK) return;
                                        picked = dlg.FileNames;
                                    }
                                    var sb = new StringBuilder("{\"type\":\"xm-picked\",\"files\":[");
                                    for (var i = 0; i < picked.Length; i++)
                                    {
                                        if (i > 0) sb.Append(",");
                                        sb.Append("\"").Append(picked[i].Replace("\\", "\\\\").Replace("\"", "\\\"")).Append("\"");
                                    }
                                    sb.Append("]}");
                                    _web.CoreWebView2.PostWebMessageAsJson(sb.ToString());
                                }
                            }
                            catch { }
                        }));
                    }
                }
                catch { }
            };

            // 先显示本地「正在启动」页（不需要服务），再轮询 17890，就绪后才加载界面
            _web.CoreWebView2.NavigateToString(LOADING_HTML);
            var probe = new System.Net.Http.HttpClient { Timeout = TimeSpan.FromMilliseconds(1200) };
            // 2026-12-20 审查修复：用 Uri 的 Authority 拼探活地址（原来 _url 带 ?v=<ts> 时会拼出 /?v=.../api/health）；改打轻量的 /api/alive
            string healthUrl;
            try { healthUrl = new Uri(_url).GetLeftPart(UriPartial.Authority) + "/api/alive"; } catch { healthUrl = "http://127.0.0.1:17890/api/alive"; }
            var startedService = false;
            for (var i = 0; i < 90; i++)
            {
                try
                {
                    using (var res = await probe.GetAsync(healthUrl))
                    {
                        if (res.IsSuccessStatusCode)
                        {
                            _web.CoreWebView2.Navigate(TargetUrl());
                            return;
                        }
                    }
                }
                catch { }
                // 6 秒还没起：自己把服务拉起来（兜底，防止 vbs 起的 node 没活下来）
                if (!startedService && i > 1)
                {
                    startedService = true;
                    try
                    {
                        var dir = AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\');
                        var psi = new ProcessStartInfo(Path.Combine(dir, "node.exe"), "shell.mjs");
                        psi.WorkingDirectory = dir;
                        psi.UseShellExecute = false;
                        psi.CreateNoWindow = true;
                        psi.WindowStyle = ProcessWindowStyle.Hidden;
                        Process.Start(psi);
                    }
                    catch { }
                }
                await Task.Delay(400);
            }
            // 30 秒还没起来：留在加载页并提示（保留按钮可重试）
            _web.CoreWebView2.Navigate(TargetUrl());
        }
        catch (Exception ex)
        {
            MessageBox.Show("窗口初始化失败：" + ex.Message + "\n（需要 WebView2 运行时，Win10/11 自带）",
                "小满的歌", MessageBoxButtons.OK, MessageBoxIcon.Error);
        }
    }
}

class Program
{
    [DllImport("user32.dll")]
    static extern bool SetProcessDPIAware();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")]
    static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);
    private const int WM_XM_SHOW = 0x8001;
    [DllImport("user32.dll")]
    static extern bool SetForegroundWindow(IntPtr h);

    private static Mutex _instanceMutex;
    [STAThread]
    static void Main(string[] args)
    {
        // 高 DPI：不声明的话 150% 缩放下整个窗口会被拉糊
        SetProcessDPIAware();
        // 单实例：已有窗口就唤醒它
        bool created;
        _instanceMutex = new Mutex(true, "Global\\XiaomanSingWindow", out created); // 静态字段：防止 JIT 提前回收局部 Mutex 导致单实例失效
        var stateDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "XiaomanSing");
        if (!created)
        {
            // 2026-12-20：标准做法（不轮询）——打开主实例创建的命名事件并 Set()；Electron 的 requestSingleInstanceLock/second-instance 本质同此。
            bool signaled = false; string sigErr = "";
            try
            {
                using (var ev = EventWaitHandle.OpenExisting("Global\\XiaomanSingShowEvent"))
                {
                    signaled = ev.Set();
                }
            }
            catch (Exception ex) { sigErr = ex.Message; }
            var h = FindWindow(null, "小满的歌");
            bool posted = false;
            if (h != IntPtr.Zero)
            {
                // 辅助通道：自定义消息 + ShowWindow 兜底（命名事件已覆盖主要路径）
                posted = PostMessage(h, WM_XM_SHOW, IntPtr.Zero, IntPtr.Zero);
                ShowWindow(h, 9);
                SetForegroundWindow(h);
            }
            try { Directory.CreateDirectory(stateDir); File.AppendAllText(Path.Combine(stateDir, "restore.log"), DateTime.Now.ToString("MM-dd HH:mm:ss.fff") + " second: signaled=" + signaled + " err=" + sigErr + " h=" + h + " posted=" + posted + "\r\n"); } catch { }
            return;
        }

        // 2026-12-20 去 VBS：入口统一为 xiaoman-sing.exe——没有托盘进程就自己把 tray.exe 拉起来（node 服务由下面 MainForm 兜底/已有时复用）
        try
        {
            bool hasTray = false;
            foreach (var tp in Process.GetProcessesByName("tray")) { hasTray = true; break; }
            if (!hasTray)
            {
                var dir = AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\');
                var trayExe = Path.Combine(dir, "tray.exe");
                if (File.Exists(trayExe))
                {
                    var spi = new ProcessStartInfo(trayExe);
                    spi.WorkingDirectory = dir;
                    spi.UseShellExecute = false;
                    spi.CreateNoWindow = true;
                    spi.WindowStyle = ProcessWindowStyle.Hidden;
                    Process.Start(spi);
                }
            }
        }
        catch { }

        string url = args.Length > 0 ? args[0] : "http://127.0.0.1:17890/ui/app/";
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new MainForm(url));
    }
}

class LyricsForm : Form
{
    private WebView2 _web;
    private readonly string _url;
    private double _dpiScale = 1.0;

    public LyricsForm(string baseUrl)
    {
        _url = baseUrl + (baseUrl.Contains("?") ? "&" : "?") + "lyrics=1";
        Text = "小满的歌 · 歌词";
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        TopMost = true;
        StartPosition = FormStartPosition.Manual;
        AutoScaleMode = AutoScaleMode.None;
        ClientSize = new Size(460, 372);
        BackColor = Color.FromArgb(236, 242, 250);
        _web = new WebView2 { Dock = DockStyle.Fill };
        try { _web.DefaultBackgroundColor = Color.Transparent; } catch { }
        Controls.Add(_web);
        Load += async (s, e) => { await InitAsync(); };
    }

    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        // 固定逻辑尺寸 460×372（CSS 像素），按系统 DPI 换算成物理像素；WebView2 自己按 DPI 缩放页面内容
        try { using (var sg = Graphics.FromHwnd(IntPtr.Zero)) _dpiScale = sg.DpiX / 96.0; } catch { _dpiScale = 1.0; }
        if (_dpiScale <= 0) _dpiScale = 1.0;
        ClientSize = new Size((int)Math.Round(460 * _dpiScale), (int)Math.Round(372 * _dpiScale));
        ApplyRoundRegion();
    }

    protected override void OnResize(EventArgs e)
    {
        base.OnResize(e);
        ApplyRoundRegion();
    }

    private void ApplyRoundRegion()
    {
        try
        {
            // AddArc 的宽高是外接矩形（直径）：半径 28 逻辑像素 → d = 2r；x2 = w-d、y2 = h-d 才不裁掉最右/最下一列像素
            int r = (int)Math.Round(28 * _dpiScale), d = r * 2, w = Width, h = Height;
            if (w <= d || h <= d) return;
            using (var p = new System.Drawing.Drawing2D.GraphicsPath())
            {
                p.AddArc(0, 0, d, d, 180, 90);
                p.AddArc(w - d, 0, d, d, 270, 90);
                p.AddArc(w - d, h - d, d, d, 0, 90);
                p.AddArc(0, h - d, d, d, 90, 90);
                p.CloseFigure();
                var old = Region;
                Region = new Region(p);
                try { if (old != null) old.Dispose(); } catch { }
            }
        }
        catch { }
    }

    private async Task InitAsync()
    {
        try
        {
            var dataDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "XiaomanSing", "webview2");
            Directory.CreateDirectory(dataDir);
            var env = await CoreWebView2Environment.CreateAsync(null, dataDir, null);
            await _web.EnsureCoreWebView2Async(env);
            try { _web.ZoomFactor = 1.0; } catch { }
            _web.CoreWebView2.Settings.AreDefaultContextMenusEnabled = false;
            _web.CoreWebView2.Settings.AreBrowserAcceleratorKeysEnabled = false;
            _web.CoreWebView2.Settings.AreDevToolsEnabled = false;
            _web.CoreWebView2.Settings.IsStatusBarEnabled = false;
            _web.CoreWebView2.WebMessageReceived += (s, ev) =>
            {
                try
                {
                    var j = ev.WebMessageAsJson ?? string.Empty;
                    if (j.Contains("\"type\":\"xm-close-lyrics\"")) BeginInvoke(new Action(() => { try { Close(); } catch { } }));
                }
                catch { }
            };
            _web.CoreWebView2.Navigate(_url);
        }
        catch { }
    }
}
