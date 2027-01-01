# Ends every process with this name, with the exit code of a crash unless told otherwise.
param([string]$Name, [int]$Code = 0xC0000005)
Add-Type -Namespace Win32 -Name Process -MemberDefinition @"
[DllImport("kernel32.dll")]
public static extern bool TerminateProcess(IntPtr process, int code);
"@
foreach ($process in @(Get-Process $Name -ErrorAction Stop)) {
  if (-not [Win32.Process]::TerminateProcess($process.Handle, $Code)) { throw "$Name does not end" }
}
