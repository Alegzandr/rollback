# Runs a command line at the integrity level of a normal user (medium), while this machine's
# user is an administrator. "runas /trustlevel" leaves the level high.
param([string]$Command)
Add-Type @"
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Security.Principal;
using System.Text;

public static class NormalUser {
    [StructLayout(LayoutKind.Sequential)] struct Label { public IntPtr Sid; public uint Attributes; }
    [StructLayout(LayoutKind.Sequential)] struct Startup {
        public int Size; public IntPtr A, Desktop, Title;
        public int X, Y, Width, Height, Columns, Rows, Fill, Flags; public short Show, Extra;
        public IntPtr B, Input, Output, Error;
    }
    [StructLayout(LayoutKind.Sequential)] struct Info { public IntPtr Process, Thread; public int ProcessId, ThreadId; }

    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool DuplicateTokenEx(IntPtr token, uint access, IntPtr security, int level, int type, out IntPtr copy);
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool SetTokenInformation(IntPtr token, int kind, ref Label label, int size);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool ConvertStringSidToSid(string text, out IntPtr sid);
    [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool CreateProcessWithTokenW(IntPtr token, uint logon, string application, StringBuilder command,
        uint flags, IntPtr environment, string folder, ref Startup startup, out Info info);

    static void Check(bool done) { if (!done) throw new Win32Exception(Marshal.GetLastWin32Error()); }

    public static int Run(string command, string folder) {
        IntPtr token;
        // Full access, for a primary token.
        using (var user = WindowsIdentity.GetCurrent(TokenAccessLevels.MaximumAllowed))
            Check(DuplicateTokenEx(user.Token, 0xF01FF, IntPtr.Zero, 2, 1, out token));
        var label = new Label { Attributes = 0x20 };
        Check(ConvertStringSidToSid("S-1-16-8192", out label.Sid));
        // 25: TokenIntegrityLevel.
        Check(SetTokenInformation(token, 25, ref label, Marshal.SizeOf(label)));
        var startup = new Startup { Size = Marshal.SizeOf(typeof(Startup)) };
        Info info;
        // 0x10: its own console.
        Check(CreateProcessWithTokenW(token, 0, null, new StringBuilder(command), 0x10, IntPtr.Zero, folder, ref startup, out info));
        return info.ProcessId;
    }
}
"@
[NormalUser]::Run($Command, (Get-Location).Path)
