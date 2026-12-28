# Gives a machine without sound a virtual card: what its output plays comes back as its microphone.
$ErrorActionPreference = "Stop"
$folder = Join-Path $env:RUNNER_TEMP "sound-card"
Invoke-WebRequest https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack45.zip -OutFile "$folder.zip"
if ((Get-FileHash "$folder.zip").Hash -ne "B950E39F01AF1D04EA623C8F6D8EB9B6EA5C477C637295FABF20631C85116BFB") {
    throw "not the expected file"
}
Expand-Archive "$folder.zip" $folder
# Windows would ask whether to trust the makers of the driver.
$trusted = New-Object System.Security.Cryptography.X509Certificates.X509Store "TrustedPublisher", "LocalMachine"
$trusted.Open("ReadWrite")
Get-ChildItem $folder -Filter *.cat | ForEach-Object {
    $signer = (Get-AuthenticodeSignature $_.FullName).SignerCertificate
    if ($signer) { $trusted.Add($signer) }
}
$trusted.Close()
Start-Service audiosrv
# Without this permission, Windows gives silence to the programs that record a microphone.
foreach ($root in "HKLM:", "HKCU:") {
    foreach ($key in "microphone", "microphone\NonPackaged") {
        $path = "$root\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\$key"
        if (-not (Test-Path $path)) { [void](New-Item $path -Force) }
        Set-ItemProperty $path Value Allow
    }
}
$setup = Start-Process "$folder\VBCABLE_Setup_x64.exe" -ArgumentList "-i", "-h" -PassThru
if (-not $setup.WaitForExit(90000)) { throw "the installation does not end" }
Start-Sleep 5
Get-PnpDevice -Class AudioEndpoint -Status OK | Format-Table FriendlyName
