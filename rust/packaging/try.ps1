# Starts the Windows program, checks that it opens its window and stays open, and takes a picture of the screen.
$ErrorActionPreference = "Stop"
$program = (Get-ChildItem "astra-light-*/astra-light.exe").FullName
$first = Start-Process $program -PassThru
Start-Sleep 10
$first.Refresh()
if ($first.HasExited) { throw "Astra light stopped, code $($first.ExitCode)" }
if ($first.MainWindowTitle -ne "Astra") { throw "No window: '$($first.MainWindowTitle)'" }

# A second one hands over its files to the first and stops.
$second = Start-Process $program -ArgumentList "`"$env:SystemRoot\Media`"" -PassThru
if (-not $second.WaitForExit(10000)) { throw "Two at once" }
Start-Sleep 5
$library = "$env:USERPROFILE\.local\share\io.github.laksateef.astra-tauri"
Get-ChildItem $library
if (-not (Select-String -Path "$library\*.json" -Pattern "Media" -Quiet)) { throw "The folder did not reach the library" }

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object System.Drawing.Bitmap $area.Width, $area.Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
$picture.Save("$PWD\screen.png")
$first.Refresh()
if ($first.HasExited) { throw "Astra light stopped, code $($first.ExitCode)" }
Stop-Process $first
