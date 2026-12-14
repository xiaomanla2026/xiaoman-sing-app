using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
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

    public MainForm(string url)
    {
        _url = url;
        Text = "小满的歌";
        StartPosition = FormStartPosition.CenterScreen;
        AutoScaleMode = AutoScaleMode.Dpi;
        AutoScaleDimensions = new SizeF(96F, 96F);
        MinimumSize = new Size(900, 640);
        ClientSize = new Size(1120, 740);
        BackColor = Color.FromArgb(12, 14, 21);
        Icon = LoadIcon();

        _web = new WebView2();
        _web.Dock = DockStyle.Fill;
        _web.DefaultBackgroundColor = Color.FromArgb(12, 14, 21);
        Controls.Add(_web);

        var initTask = InitAsync();
    }

    protected override void OnLoad(EventArgs e)
    {
        base.OnLoad(e);
        // DPI 感知下屏幕工作区是物理像素：窗口取工作区的 72%×80%，再钳到合理范围
        var wa = Screen.PrimaryScreen.WorkingArea;
        int w = (int)(wa.Width * 0.72);
        int h = (int)(wa.Height * 0.80);
        ClientSize = new Size(w, h);
        // 2026-12-13: 按新尺寸重新居中——CenterScreen 是构造时按旧尺寸算的，改完尺寸窗口会偏到右下
        Location = new Point(wa.X + (wa.Width - Width) / 2, wa.Y + (wa.Height - Height) / 2);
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

            // 2026-12-13: 输入框的剪切/复制/粘贴要靠 WebView2 默认菜单；插件自己的右键菜单在页面里 preventDefault 拦掉，
            // 普通区域不会冒出浏览器菜单，只有输入框会出原生的剪切/复制/粘贴。
            _web.CoreWebView2.Settings.AreDefaultContextMenusEnabled = true;
            _web.CoreWebView2.Settings.AreBrowserAcceleratorKeysEnabled = false; // 关掉 Ctrl+F/Ctrl+P 这些
            _web.CoreWebView2.Settings.AreDevToolsEnabled = false;
            _web.CoreWebView2.Settings.IsStatusBarEnabled = false;

            // 先显示本地「正在启动」页（不需要服务），再轮询 17890，就绪后才加载界面
            _web.CoreWebView2.NavigateToString(LOADING_HTML);
            var probe = new System.Net.Http.HttpClient { Timeout = TimeSpan.FromMilliseconds(1200) };
            var healthUrl = _url.Replace("/ui/app/", "") + "/api/health";
            var startedService = false;
            for (var i = 0; i < 90; i++)
            {
                try
                {
                    using (var res = await probe.GetAsync(healthUrl))
                    {
                        if (res.IsSuccessStatusCode)
                        {
                            _web.CoreWebView2.Navigate(_url);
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
            _web.CoreWebView2.Navigate(_url);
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
    [DllImport("user32.dll")]
    static extern bool SetForegroundWindow(IntPtr h);

    [STAThread]
    static void Main(string[] args)
    {
        // 高 DPI：不声明的话 150% 缩放下整个窗口会被拉糊
        SetProcessDPIAware();
        // 单实例：已有窗口就唤醒它
        bool created;
        var mutex = new Mutex(true, "Global\\XiaomanSingWindow", out created);
        if (!created)
        {
            var h = FindWindow(null, "小满的歌");
            if (h != IntPtr.Zero)
            {
                ShowWindow(h, 9);
                SetForegroundWindow(h);
            }
            return;
        }

        string url = args.Length > 0 ? args[0] : "http://127.0.0.1:17890/ui/app/";
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        Application.Run(new MainForm(url));
    }
}
