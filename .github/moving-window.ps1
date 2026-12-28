# Fills the screen with a colour that changes ten times per second, for the capture test.
# With -Noise, shows random pixels instead, which make big files.
param([switch]$Noise)
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$form = New-Object System.Windows.Forms.Form
$form.Text = "Moving window"
$form.FormBorderStyle = "None"
$form.WindowState = "Maximized"
$form.TopMost = $true
# White, to check how bright it comes out.
$square = New-Object System.Windows.Forms.Panel
$square.SetBounds(300, 300, 200, 200)
$square.BackColor = [System.Drawing.Color]::White
$form.Controls.Add($square)
$script:step = 0
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 100
$timer.Add_Tick({
    $script:step = ($script:step + 10) % 100
    $form.BackColor = [System.Drawing.Color]::FromArgb(100 + $script:step, 120, 200 - $script:step)
})
if ($Noise) {
    $size = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Size
    $random = New-Object System.Random 1
    $images = 1..8 | ForEach-Object {
        $image = New-Object System.Drawing.Bitmap $size.Width, $size.Height
        $area = New-Object System.Drawing.Rectangle 0, 0, $size.Width, $size.Height
        $data = $image.LockBits($area, "WriteOnly", "Format32bppRgb")
        $bytes = New-Object byte[] ($data.Stride * $size.Height)
        $random.NextBytes($bytes)
        [System.Runtime.InteropServices.Marshal]::Copy($bytes, 0, $data.Scan0, $bytes.Length)
        $image.UnlockBits($data)
        $image
    }
    $timer = New-Object System.Windows.Forms.Timer
    $timer.Interval = 15
    $timer.Add_Tick({
        $script:step = ($script:step + 1) % $images.Count
        $form.BackgroundImage = $images[$script:step]
    })
}
$form.Add_Shown({ $form.Activate(); $timer.Start() })
[System.Windows.Forms.Application]::Run($form)
