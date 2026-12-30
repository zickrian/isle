// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;

internal static class Fixture
{
    [DllImport("user32.dll")]
    private static extern bool SetProcessDPIAware();

    [STAThread]
    private static void Main(string[] args)
    {
        SetProcessDPIAware();
        var form = new Form
        {
            Text = "Isle workspace fixture " + args[0],
            Size = new Size(380, 260),
            StartPosition = FormStartPosition.Manual,
            Location = new Point(int.Parse(args[1]), 125)
        };

        if (args[0] == "1-0")
        {
            form.WindowState = FormWindowState.Maximized;
        }
        if (args[0] == "2-0")
        {
            var timer = new Timer { Interval = 250 };
            timer.Tick += (sender, e) =>
            {
                timer.Stop();
                form.WindowState = FormWindowState.Minimized;
            };
            form.Shown += (sender, e) => timer.Start();
        }

        Application.Run(form);
    }
}
