# How long the program needs from the start to its window, what it holds in memory and what it does while nobody
# touches it: tools\start-speed.ps1 -Program fratocad.exe [-Drawing FILE] [-Times 3] [-Size 1500x950]
# The numbers of the commands come from `cargo run --release -p fratocad --example speed`.
#
# window:  the window is on the screen; it comes with its first picture
# done:    the last moment at which the program worked before it was quiet for two seconds
# rest:    processor time in five seconds of rest afterwards, in per cent of one processor
param(
    [Parameter(Mandatory = $true)][string]$Program,
    [string]$Drawing = '',
    [int]$Times = 3,
    [string]$Size = '1500x950',
    [int]$Longest = 120
)
$ErrorActionPreference = 'Stop'
# A process has other windows, which nobody sees, so the one with the title is looked for.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Seen {
    delegate bool Each(IntPtr window, IntPtr more);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr more);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int most);
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr window, int which);
    public static bool Window(uint process) {
        bool found = false;
        EnumWindows((window, more) => {
            uint owner; GetWindowThreadProcessId(window, out owner);
            if (owner != process || !IsWindowVisible(window)) return true;
            // The picture shown while the program starts has the same title, but is a tool window.
            if ((GetWindowLong(window, -20) & 0x80) != 0) return true;
            var text = new StringBuilder(300); GetWindowText(window, text, 300);
            found = text.ToString().Contains("FratoCAD");
            return !found;
        }, IntPtr.Zero);
        return found;
    }
}
'@
$folder = Join-Path ([IO.Path]::GetTempPath()) "fratocad-start-$PID"
$null = New-Item -ItemType Directory -Force $folder
$words = @('--profile-folder', "`"$folder`"", '--size', $Size)
if ($Drawing) { $words += "`"$((Resolve-Path $Drawing).Path)`"" }
$Program = (Resolve-Path $Program).Path
'{0,8} {1,8} {2,12} {3,12} {4,10} {5,8}' -f 'window', 'done', 'private MB', 'working MB', 'cpu s', 'rest %'
try {
    foreach ($run in 1..$Times) {
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $process = Start-Process -FilePath $Program -ArgumentList $words -PassThru
        try {
            $window = $null; $done = 0; $used = 0.0; $looked = 0
            while ($clock.Elapsed.TotalSeconds -lt $Longest) {
                Start-Sleep -Milliseconds 15
                $process.Refresh()
                if ($process.HasExited) { throw 'The program ended by itself.' }
                $now = $clock.ElapsedMilliseconds
                if ($null -eq $window -and [Seen]::Window($process.Id)) { $window = $now }
                if ($now - $looked -ge 150) {
                    $total = $process.TotalProcessorTime.TotalMilliseconds
                    # The blinking mark in the command line is no work, so half a processor is the least.
                    if ($total - $used -gt 0.5 * ($now - $looked)) { $done = $now }
                    $used = $total; $looked = $now
                    if ($window -and $now - $done -gt 2000) { break }
                }
            }
            $process.Refresh()
            $before = $process.TotalProcessorTime.TotalMilliseconds
            $private = $process.PrivateMemorySize64 / 1MB
            $working = $process.WorkingSet64 / 1MB
            Start-Sleep -Seconds 5
            $process.Refresh()
            $rest = ($process.TotalProcessorTime.TotalMilliseconds - $before) / 50
            '{0,8} {1,8} {2,12:n0} {3,12:n0} {4,10:n1} {5,8:n2}' -f $window, $done, $private, $working, ($before / 1000), $rest
        }
        finally {
            if (-not $process.HasExited) { $process.Kill(); $null = $process.WaitForExit(5000) }
        }
    }
}
finally { Remove-Item -Recurse -Force $folder }
