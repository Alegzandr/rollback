# Sends a message to the engine's window, as Windows would. Values: a message, then its wParam.
param([int]$Message, [int]$Parameter = 0)
Add-Type -Namespace Win32 -Name Window -MemberDefinition @"
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr FindWindowW(string className, string title);
[DllImport("user32.dll")]
public static extern bool PostMessageW(IntPtr window, int message, IntPtr wParam, IntPtr lParam);
"@
$window = [Win32.Window]::FindWindowW("RollbackEngine", "Rollback")
if ($window -eq [IntPtr]::Zero) { throw "the engine has no window" }
if (-not [Win32.Window]::PostMessageW($window, $Message, $Parameter, 0)) { throw "the message was refused" }
