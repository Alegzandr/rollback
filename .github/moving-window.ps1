# Fills the screen with a colour that changes ten times per second, for the capture test.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$form = New-Object System.Windows.Forms.Form
$form.Text = "Moving window"
$form.FormBorderStyle = "None"
$form.WindowState = "Maximized"
$form.TopMost = $true
$script:step = 0
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 100
$timer.Add_Tick({
    $script:step = ($script:step + 10) % 100
    $form.BackColor = [System.Drawing.Color]::FromArgb(100 + $script:step, 120, 200 - $script:step)
})
$form.Add_Shown({ $form.Activate(); $timer.Start() })
[System.Windows.Forms.Application]::Run($form)
