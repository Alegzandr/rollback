# Fails unless what enters games, and what loads it, are the originals that OBS signed.
# Value: the folder of OBS.
param([string]$Folder)
$ErrorActionPreference = "Stop"
$hook = "$Folder/data/obs-plugins/win-capture"
$signatures = @(Get-Item "$Folder/obs.dll", "$hook/graphics-hook*.dll", "$hook/inject-helper*.exe" |
  Get-AuthenticodeSignature)
$signatures | Format-List Path, Status, @{ n = "Signer"; e = { $_.SignerCertificate.Subject } }
$originals = @($signatures | Where-Object {
  $_.Status -eq "Valid" -and $_.SignerCertificate.Subject -like 'CN="OBS Project, LLC",*'
})
if ($signatures.Count -ne 5 -or $originals.Count -ne 5) { throw "OBS is not the signed original" }
