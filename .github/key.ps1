# Presses keys as a keyboard would, or takes F8 as another program would.
#   key.ps1 0x77             presses F8
#   key.ps1 0x11 0x10 0x78   presses Ctrl+Shift+F9
#   key.ps1 -TakeF8 10       holds the F8 shortcut for 10 seconds
[CmdletBinding(PositionalBinding = $false)]
param([int]$TakeF8, [Parameter(ValueFromRemainingArguments)][string[]]$Names)
[byte[]]$Keys = @($Names) -ne $null | ForEach-Object { [Convert]::ToByte($_, 16) }
$user32 = Add-Type -PassThru -Name Keys -Namespace Test -MemberDefinition @"
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern bool RegisterHotKey(System.IntPtr window, int id, uint modifiers, uint key);
"@
if ($TakeF8) {
    "F8 taken: $($user32::RegisterHotKey([IntPtr]::Zero, 1, 0, 0x77))"
    Start-Sleep $TakeF8
    exit
}
foreach ($key in $Keys) { $user32::keybd_event($key, 0, 0, [UIntPtr]::Zero) }
Start-Sleep -Milliseconds 50
[array]::Reverse($Keys)
foreach ($key in $Keys) { $user32::keybd_event($key, 0, 2, [UIntPtr]::Zero) }
