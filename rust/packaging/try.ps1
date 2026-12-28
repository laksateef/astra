# Starts the Windows program, checks that it opens its window and stays open, and takes a picture of the screen.
$ErrorActionPreference = "Stop"
$program = (Get-ChildItem "astra-lite-*/astra-lite.exe").FullName
$first = Start-Process $program -PassThru -RedirectStandardError first.log
$null = $first.Handle
Start-Sleep 10
$first.Refresh()
if ($first.HasExited) { throw "Astra lite stopped, code $($first.ExitCode)" }
if ($first.MainWindowTitle -ne "Astra lite") { throw "No window: '$($first.MainWindowTitle)'" }

# A second one hands over its files to the first and stops.
$second = Start-Process $program -ArgumentList "`"$env:SystemRoot\Media`"" -PassThru -RedirectStandardError second.log
$null = $second.Handle
if (-not $second.WaitForExit(10000)) { throw "Two at once" }
$library = "$env:USERPROFILE\.local\share\io.github.laksateef.astra-tauri"
# The machine is slow at times: the folder has a minute to be read.
foreach ($second_waited in 1..60) {
    if (Select-String -Path "$library\*.json" -Pattern "Media" -Quiet) { break }
    Start-Sleep 1
}
"waited $second_waited s"
Get-ChildItem $library
# What happened, should a check below fail.
$first.Refresh()
if ($first.HasExited) { "first: stopped, code $($first.ExitCode)" }
else { "first: running, answering $($first.Responding), $($first.TotalProcessorTime.TotalSeconds) s of processor" }
"second: code $($second.ExitCode)"
Get-Content first.log, second.log
if (-not (Select-String -Path "$library\*.json" -Pattern "Media" -Quiet)) { throw "The folder did not reach the library" }

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object System.Drawing.Bitmap $area.Width, $area.Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
$picture.Save("$PWD\screen.png")
$first.Refresh()
if ($first.HasExited) { throw "Astra lite stopped, code $($first.ExitCode)" }
Stop-Process $first
