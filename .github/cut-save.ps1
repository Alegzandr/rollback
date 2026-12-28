# Presses F8, then kills the program that writes the clip halfway through.
param([string]$Folder, [long]$After = 20MB)
$before = @(Get-ChildItem $Folder -Filter *.mp4 | ForEach-Object Name)
& "$PSScriptRoot/key.ps1" 0x77
$limit = (Get-Date).AddSeconds(20)
while ((Get-Date) -lt $limit) {
    $clip = Get-ChildItem $Folder -Filter *.mp4 | Where-Object { $_.Name -notin $before } | Select-Object -First 1
    if (-not $clip) { continue }
    # The folder shows an old size while the file is open.
    $stream = [System.IO.File]::Open($clip.FullName, "Open", "Read", "ReadWrite")
    $size = $stream.Length
    $stream.Dispose()
    if ($size -gt $After) {
        Stop-Process -Name obs-ffmpeg-mux -Force
        "Cut $($clip.Name) after $size bytes"
        exit 0
    }
}
"Nothing to cut"
exit 1
