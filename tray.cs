using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Windows.Forms;

// 小满的歌 · 系统托盘
// 左键单击 = 打开/唤回界面；右键 = 打开 / 退出
class Program
{
    [STAThread]
    static void Main(string[] args)
    {
        string dir = AppDomain.CurrentDomain.BaseDirectory.TrimEnd('\\');
        string icoPath = Path.Combine(dir, "ui", "app", "favicon.ico");
        // 2026-12-20 去 VBS：托盘点击直接启动原生窗口 xiaoman-sing.exe（不再经 wscript 启动脚本）
        string exe = Path.Combine(dir, "xiaoman-sing.exe");

        // 单实例
        bool createdNew;
        var mutex = new System.Threading.Mutex(true, "Global\\XiaomanSingTray", out createdNew);
        if (!createdNew) return;

        var icon = new NotifyIcon();
        try
        {
            if (File.Exists(icoPath)) icon.Icon = new Icon(icoPath, 32, 32);
            else icon.Icon = SystemIcons.Application;
        }
        catch { icon.Icon = SystemIcons.Application; }
        icon.Text = "小满的歌";
        icon.Visible = true;

        var menu = new ContextMenuStrip();
        var openItem = menu.Items.Add("打开小满的歌");
        openItem.Click += (s, e) => OpenWindow(exe, dir);
        var resetCloseItem = menu.Items.Add("关闭窗口时重新询问");
        resetCloseItem.Click += (s, e) =>
        {
            try
            {
                var f = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "XiaomanSing", "close-pref.txt");
                if (File.Exists(f)) File.Delete(f);
            }
            catch { }
            MessageBox.Show("下次点窗口右上角 × 时会重新问：全部退出，还是最小化到托盘。", "小满的歌", MessageBoxButtons.OK, MessageBoxIcon.Information);
        };
        menu.Items.Add(new ToolStripSeparator());
        var exitItem = menu.Items.Add("退出（关掉服务）");
        exitItem.Click += (s, e) =>
        {
            KillServer();
            icon.Visible = false;
            icon.Dispose();
            Application.Exit();
        };
        icon.ContextMenuStrip = menu;
        icon.MouseClick += (s, e) =>
        {
            if (e.Button == MouseButtons.Left) OpenWindow(exe, dir);
        };
        icon.DoubleClick += (s, e) => OpenWindow(exe, dir);

        icon.ShowBalloonTip(3000, "小满的歌", "在右下角托盘里，点我打开界面", ToolTipIcon.Info);

        Application.Run();
        GC.KeepAlive(mutex); // 防 JIT 提前回收 Mutex 导致托盘单实例失效
    }

    static void OpenWindow(string exe, string dir)
    {
        try
        {
            if (!File.Exists(exe)) return;
            var psi = new ProcessStartInfo(exe);
            psi.WorkingDirectory = dir;
            psi.UseShellExecute = false;
            Process.Start(psi);
        }
        catch { }
    }

    static void KillServer()
    {
        // 1) 关窗口进程
        try
        {
            foreach (var p in System.Diagnostics.Process.GetProcessesByName("xiaoman-sing"))
            {
                try { p.Kill(); } catch { }
            }
        }
        catch { }
        // 2) 关服务（监听 17890 的 node）
        try
        {
            var psi = new ProcessStartInfo("cmd.exe", "/c for /f \"tokens=5\" %a in ('netstat -ano ^| findstr :17890 ^| findstr LISTENING') do taskkill /F /PID %a");
            psi.UseShellExecute = false;
            psi.CreateNoWindow = true;
            psi.WindowStyle = ProcessWindowStyle.Hidden;
            Process.Start(psi).WaitForExit(5000);
        }
        catch { }
    }
}
