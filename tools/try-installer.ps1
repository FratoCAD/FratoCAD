# Tries the installer for real, beside a FratoCAD of the user and without touching it. It takes trial packages only,
# which carry other names, codes and keys. Three versions, each in both languages, come from
#   cargo run --release -p xtask -- package --trial --version 0.9.1 --version 0.9.2 --version 0.9.3
#   powershell -ExecutionPolicy Bypass -File tools\try-installer.ps1 -Packages <target>\package-trial [-Until 3] [-Plant]
#
# No administrator rights are needed and no window of the installer opens. After every step it compares files, start menu, registry and the
# list of apps with what the tables of the package say, and everything of a real FratoCAD with how it was before.
# In the end, also after a failure, it removes the trial and says what is left. Exit code 0: no difference.
# -Until ends after that step. -Plant puts an old file of the same size into the folder after step 3 and leaves a start menu
# entry behind after step 8: the script has to find both, which are three differences (a wrong file is one missing and one too many).
param(
    [Parameter(Mandatory = $true)][string]$Packages,
    [string[]]$Versions = @('0.9.1', '0.9.2', '0.9.3'),
    [int]$Until = 99,
    [switch]$Plant,
    [int]$Longest = 180
)
$ErrorActionPreference = 'Stop'
$Name = 'FratoCAD-Probe'
$UpgradeCode = '{B7D1F0C4-52E9-4A6D-8C33-91E4A07F6D25}'
$Folder = "$env:LOCALAPPDATA\Programs\$Name"
$Menu = [Environment]::GetFolderPath('Programs')
$Key = "Software\$Name"
$Work = Join-Path ([IO.Path]::GetTempPath()) "$Name-$PID"
$Profiles = "$Work\profile"
$script:Faults = 0
$script:Runs = 0
$script:Untested = @()
$Windows = New-Object -ComObject WindowsInstaller.Installer
$Shell = New-Object -ComObject WScript.Shell

function Write-Fault([string]$text) { $script:Faults++; Write-Host "   DIFFERENT: $text" }
function Write-Untested([string]$text) { $script:Untested += $text; Write-Host "   NOT TESTED: $text" }
function Get-Member1($object, [string]$name, $values) { $object.GetType().InvokeMember($name, 'GetProperty', $null, $object, $values) }
function Invoke-Member1($object, [string]$name, $values) { $object.GetType().InvokeMember($name, 'InvokeMethod', $null, $object, $values) }

# Rows of a table of the package, read only.
function Get-Rows([string]$package, [string]$query, [int]$columns) {
    $base = Invoke-Member1 $Windows 'OpenDatabase' @($package, 0)
    $view = Invoke-Member1 $base 'OpenView' @($query)
    $null = Invoke-Member1 $view 'Execute' $null
    while ($row = Invoke-Member1 $view 'Fetch' $null) {
        , @(1..$columns | ForEach-Object { Get-Member1 $row 'StringData' @([int]$_) })
    }
    $null = Invoke-Member1 $view 'Close' $null
    foreach ($thing in $view, $base) { $null = [Runtime.InteropServices.Marshal]::ReleaseComObject($thing) }
}
function Get-Long([string]$name) { $name.Split('|')[-1] }

# Whether the package is a trial. `xtask` has looked at more; this is for a file from somewhere else.
function Test-Trial([string]$package) {
    $values = @{}
    Get-Rows $package 'SELECT `Property`, `Value` FROM `Property`' 2 | ForEach-Object { $values[$_[0]] = $_[1] }
    if ($values.ProductName -ne $Name -or $values.UpgradeCode -ne $UpgradeCode) { return $false }
    $tables = @(Get-Rows $package 'SELECT `Name` FROM `_Tables`' 1 | ForEach-Object { $_[0] })
    if ($tables | Where-Object { $_ -in 'Class', 'Extension', 'ProgId', 'Verb', 'MIME', 'TypeLib', 'CustomAction', 'RemoveFile', 'RemoveRegistry' }) { return $false }
    foreach ($row in Get-Rows $package 'SELECT `Root`, `Key` FROM `Registry`' 2) {
        if ($row[0] -ne '1' -or $row[1].Contains('[') -or -not ("$($row[1])\").StartsWith("$Key\", 'OrdinalIgnoreCase')) { return $false }
    }
    $place = Get-Rows $package 'SELECT `DefaultDir` FROM `Directory` WHERE `Directory`=''INSTALLDIR''' 1
    (Get-Long $place[0]) -eq $Name
}

# The contents of the files of a version: from its ZIP, and the picture of the file type, which is not in there, from the source.
$script:Contents = @{}
Add-Type -AssemblyName System.IO.Compression.FileSystem
function Get-Contents([string]$version) {
    if (-not $script:Contents[$version]) {
        $hashes = @{ 'frato-file.ico' = (Get-FileHash -LiteralPath "$PSScriptRoot\..\crates\fratocad\assets\frato-file.ico").Hash }
        $zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path (Join-Path $Packages "$Name-$version-portable.zip")).Path)
        try {
            foreach ($entry in $zip.Entries) {
                $stream = $entry.Open()
                try { $hashes[$entry.Name] = (Get-FileHash -InputStream $stream).Hash } finally { $stream.Dispose() }
            }
        }
        finally { $zip.Dispose() }
        $script:Contents[$version] = $hashes
    }
    $script:Contents[$version]
}

# What has to be there with this package installed, line by line.
function Get-Expected([string]$package) {
    $files = @{}; $values = @{}
    Get-Rows $package 'SELECT `Property`, `Value` FROM `Property`' 2 | ForEach-Object { $values[$_[0]] = $_[1] }
    foreach ($row in Get-Rows $package 'SELECT `File`, `FileName`, `FileSize` FROM `File`' 3) {
        $files["[#$($row[0])]"] = "$Folder\$(Get-Long $row[1])"
        "file $(Get-Long $row[1]) $($row[2]) $((Get-Contents $values.ProductVersion)[(Get-Long $row[1])])"
    }
    $fill = {
        param($text)
        foreach ($part in $files.Keys) { $text = $text.Replace($part, $files[$part]) }
        $text.Replace('[INSTALLDIR]', "$Folder\").Replace('[ProductVersion]', $values.ProductVersion)
    }
    foreach ($row in Get-Rows $package 'SELECT `Key`, `Name`, `Value` FROM `Registry`' 3) { "key $($row[0]) [$($row[1])] $(& $fill $row[2])" }
    foreach ($row in Get-Rows $package 'SELECT `Name`, `Target` FROM `Shortcut`' 2) { "start menu $(Get-Long $row[0]) -> $(& $fill $row[1])" }
    "app $($values.ProductCode) $Name $($values.ProductVersion)"
}

# The values below a key of the current user, line by line.
function Get-Values([string]$path, [string]$word = 'key') {
    $open = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($path)
    if ($null -eq $open) { return }
    $names = $open.GetValueNames(); $below = $open.GetSubKeyNames()
    foreach ($value in $names) { "$word $path [$value] $($open.GetValue($value, '', 'DoNotExpandEnvironmentNames') -join ',')" }
    if (-not $names.Count -and -not $below.Count) { "$word $path (empty)" }
    $open.Close()
    foreach ($sub in $below) { Get-Values "$path\$sub" $word }
}
function Get-Links([string]$pattern, [string]$not = '') {
    Get-ChildItem -LiteralPath $Menu -Recurse -Filter '*.lnk' | Where-Object { $_.Name -like $pattern -and (-not $not -or $_.Name -notlike $not) } |
        ForEach-Object { "start menu $($_.BaseName) -> $($Shell.CreateShortcut($_.FullName).TargetPath)" }
}
# Windows Installer keeps this list in HKLM also for a package of one user without administrator rights.
function Get-Apps([string]$pattern) {
    $list = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
    foreach ($root in 'HKCU:', 'HKLM:') {
        Get-ChildItem "$root\$list" -ErrorAction SilentlyContinue | ForEach-Object {
            $shown = $_.GetValue('DisplayName')
            if ($shown -like $pattern) { "app $($_.PSChildName) $shown $($_.GetValue('DisplayVersion'))" }
        }
    }
}
# What is there of the trial, in the same words as `Get-Expected`.
function Get-Actual {
    if (Test-Path -LiteralPath $Folder) {
        $found = @(Get-ChildItem -LiteralPath $Folder -Recurse -Force)
        if (-not $found) { "folder $Folder (empty)" }
        $found | ForEach-Object { "file $($_.FullName.Substring($Folder.Length + 1)) $($_.Length) $(if (-not $_.PSIsContainer) { (Get-FileHash -LiteralPath $_.FullName).Hash })" }
    }
    Get-Values $Key
    Get-Links "$Name*"
    Get-Apps "$Name*"
    # Windows' own list, which decides what is replaced.
    foreach ($code in $Windows.RelatedProducts($UpgradeCode)) { if (-not (@(Get-Apps "$Name*") -like "app $code *")) { "product $code without an app" } }
}
# Everything of a real FratoCAD, of the real file type, and of ours for all users. It has to stay as it is.
function Get-Real {
    foreach ($path in '.frato', 'FratoCAD.Document', 'Applications\fratocad.exe') { Get-Values "Software\Classes\$path" 'real' }
    Get-Values 'Software\FratoCAD' 'real'
    Get-Values 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.frato' 'real'
    foreach ($path in "$env:LOCALAPPDATA\Programs\FratoCAD", "$env:APPDATA\FratoCAD", "$env:LOCALAPPDATA\FratoCAD") {
        if (Test-Path -LiteralPath $path) { "real folder $path"; Get-ChildItem -LiteralPath $path -Recurse -Force | ForEach-Object { "real $($_.FullName) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" } }
    }
    Get-Links '*frato*' "$Name*"
    Get-Apps 'FratoCAD*' | Where-Object { $_ -notlike "app * $Name *" }
    foreach ($path in 'Classes\.frato', 'Classes\FratoCAD.Document', 'Classes\Applications\fratocad.exe', 'FratoCAD', $Name) {
        if (Test-Path -LiteralPath "HKLM:\Software\$path") { "for all users: HKLM\Software\$path" }
    }
}
function Compare-Lines([string]$what, [string[]]$expected, [string[]]$actual) {
    $expected = @($expected | Where-Object { $_ }); $actual = @($actual | Where-Object { $_ })
    $missing = @($expected | Where-Object { $_ -cnotin $actual }); $extra = @($actual | Where-Object { $_ -cnotin $expected })
    $missing | ForEach-Object { Write-Fault "$what, missing: $_" }
    $extra | ForEach-Object { Write-Fault "$what, not expected: $_" }
    if (-not $missing -and -not $extra) { Write-Host "   $what`: $($expected.Count) lines, as expected" }
}
function Compare-All([string[]]$expected) {
    Compare-Lines 'trial' $expected (Get-Actual)
    Compare-Lines 'real FratoCAD and file type' $script:Real (Get-Real)
}

# Windows Installer without a window, with an end. Returns its exit code.
function Invoke-Msi([string]$words, [string]$label) {
    $script:Runs++
    $script:Log = "$Work\msi-$($script:Runs)-$label.log"
    $process = Start-Process "$env:SystemRoot\System32\msiexec.exe" -ArgumentList "$words /qn /norestart /l*v `"$($script:Log)`"" -PassThru -WindowStyle Hidden
    $null = $process.Handle
    if (-not $process.WaitForExit($Longest * 1000)) { $process.Kill(); throw "msiexec $words did not end after $Longest s" }
    Write-Host "   msiexec $label`: exit $($process.ExitCode)"
    $process.ExitCode
}
function Install-Trial([string]$package, [int]$code = 0) {
    $exit = Invoke-Msi "/i `"$package`"" ([IO.Path]::GetFileNameWithoutExtension($package).Substring($Name.Length + 1))
    if ($exit -ne $code) { Write-Fault "exit code $exit instead of $code, see $($script:Log)" }
}
# The program with a profile of its own and the classes of the trial. Returns the process.
function Start-Program([string]$exe, [string]$words, [string]$in = $Work) {
    $start = New-Object Diagnostics.ProcessStartInfo $exe, "--german --light --size 1280x800 --profile-folder `"$Profiles`" --classes-key $Key\Classes $words"
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $in
    [Diagnostics.Process]::Start($start)
}
# Draws, saves and opens again; both runs take a picture.
function Test-Program([string]$exe, [string]$drawing) {
    $picture = "$drawing.png"
    # Only the name is typed: `\n` in a path such as C:\Users\nora would be Enter.
    $in, $short = (Split-Path $drawing), (Split-Path $drawing -Leaf)
    $turns = @("--type `"balken 0;0;0 x3000 100x200\nspeichern $short\n`" --picture `"$picture`"", "`"$drawing`" --picture `"$picture`"")
    foreach ($turn in $turns) {
        Remove-Item -LiteralPath $picture -ErrorAction SilentlyContinue
        $process = Start-Program $exe $turn $in
        if (-not $process.WaitForExit(60000)) { $process.Kill(); throw 'the program did not end' }
        if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $picture)) { Write-Fault "the program ended with $($process.ExitCode), picture: $(Test-Path -LiteralPath $picture)" }
        elseif (-not (Test-Path -LiteralPath $drawing)) { Write-Fault 'the drawing was not saved' }
        else { Write-Host "   program: picture of $((Get-Item -LiteralPath $picture).Length) bytes, drawing of $((Get-Item -LiteralPath $drawing).Length) bytes" }
    }
}
function Get-Kept { Get-ChildItem -LiteralPath $Profiles, "$Work\drawings" -Recurse -File | Where-Object { $_.FullName -notlike '*\recovery\*' } | ForEach-Object { "$($_.FullName) $((Get-FileHash -LiteralPath $_.FullName).Hash)" } }

$file = @{}
foreach ($version in $Versions) { foreach ($language in 'de', 'en') { $file["$version-$language"] = (Resolve-Path (Join-Path $Packages "$Name-$version-$language.msi")).Path } }
if ($Versions.Count -ne 3) { throw 'three versions are needed, the oldest first' }
$first, $second, $third = $Versions
foreach ($package in $file.Values) { if (-not (Test-Trial $package)) { throw "$package is no trial package; nothing was installed" } }
$there = @(Get-Actual)
if ($there) { throw "a trial is installed already or something of one is left; nothing was installed. Remove `"$Name`" in the Settings of Windows, Apps, and start again:`n$($there -join "`n")" }
$script:Real = @(Get-Real)
# Files that were in use wait for the next start of Windows, which removes them.
function Get-Waiting { @((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager').PendingFileRenameOperations | Where-Object { $_ -like '*\Config.Msi\*' }) }
$waiting = @(Get-Waiting)
$null = New-Item -ItemType Directory -Force "$Work\drawings", $Profiles
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.SecurityIdentifier]'S-1-5-32-544')
Write-Host "Logs and drawings: $Work. Administrator rights: $isAdmin. Session: $((Get-Process -Id $PID).SessionId)"
Write-Host "Of a real FratoCAD there are $($script:Real.Count) lines:"; $script:Real | ForEach-Object { Write-Host "   $_" }

$steps = @(
    @('fresh installation', {
            Install-Trial $file["$first-de"]
            Compare-All (Get-Expected $file["$first-de"])
        }),
    @('the installed program draws, saves and opens', {
            Test-Program "$Folder\fratocad.exe" "$Work\drawings\one.frato"
            Set-Content -LiteralPath "$Profiles\settings.json" -Value '{"language":"en"}' -Encoding ascii
            $script:Kept = @(Get-Kept)
            Compare-All (Get-Expected $file["$first-de"])
        }),
    @('newer over older', {
            Install-Trial $file["$second-de"]
            $readme = "$Folder\README.txt"
            if ($Plant) {
                $right = [IO.File]::ReadAllBytes($readme)
                [IO.File]::WriteAllText($readme, [IO.File]::ReadAllText($readme).Replace($second, $first))
            }
            Compare-All (Get-Expected $file["$second-de"])
            if ($Plant) { [IO.File]::WriteAllBytes($readme, $right) }
            Compare-Lines 'settings and drawings' $script:Kept (Get-Kept)
        }),
    @('older over newer is refused', {
            Install-Trial $file["$first-de"] 1603
            $wanted = (Get-Rows $file["$first-de"] 'SELECT `Condition`, `Description` FROM `LaunchCondition`' 2 | Where-Object { $_[0] -eq 'NOT NEWERFOUND' })[1]
            if (Select-String -LiteralPath $script:Log -SimpleMatch $wanted -Encoding unicode -Quiet) { Write-Host "   message: $wanted" } else { Write-Fault "the message is missing: $wanted" }
            Compare-All (Get-Expected $file["$second-de"])
        }),
    @('English over German, same version', {
            Install-Trial $file["$second-en"]
            Compare-All (Get-Expected $file["$second-en"])
        }),
    @('the same package again, and repair after files were deleted', {
            Install-Trial $file["$second-en"]
            Compare-All (Get-Expected $file["$second-en"])
            Remove-Item -LiteralPath "$Folder\Manual.html", "$Folder\fratocad.exe"
            Install-Trial $file["$second-en"]
            Compare-Lines 'trial after the same package once more' (Get-Expected $file["$second-en"]) (Get-Actual)
            Remove-Item -LiteralPath "$Folder\Manual.html", "$Folder\fratocad.exe" -ErrorAction SilentlyContinue
            $exit = Invoke-Msi "/fomus `"$($file["$second-en"])`"" 'repair'
            if ($exit -ne 0) { Write-Fault "repair ended with $exit" }
            Compare-All (Get-Expected $file["$second-en"])
        }),
    @('newer over older while the program runs with unsaved work', {
            $process = Start-Program "$Folder\fratocad.exe" "--recovery-seconds 1 --type `"balken 0;0;0 x4000 100x200\n`""
            $clock = [Diagnostics.Stopwatch]::StartNew()
            while ($clock.Elapsed.TotalSeconds -lt 30 -and -not (Get-ChildItem "$Profiles\recovery" -Filter '*.frato' -ErrorAction SilentlyContinue)) { Start-Sleep -Milliseconds 300 }
            $copies = { @(Get-ChildItem "$Profiles\recovery" -Filter '*.frato' -ErrorAction SilentlyContinue).Count }
            Write-Host "   before: program running $(-not $process.HasExited), copies of unsaved work $(& $copies)"
            if ($process.HasExited -or (& $copies) -eq 0) { Write-Fault 'no program with unsaved work was running before the upgrade' }
            try {
                $exit = Invoke-Msi "/i `"$($file["$third-de"])`"" "$third-de-running"
                Write-Host "   after: program running $(-not $process.HasExited), copies of unsaved work $(& $copies)"
                if ($exit -notin 0, 3010) { Write-Fault "exit code $exit" }
                if ((& $copies) -eq 0) { Write-Fault 'the copy of the unsaved work is gone' }
                $closed = Select-String -LiteralPath $script:Log -SimpleMatch 'Successfully shut down all applications' -Encoding unicode -Quiet
                if ($closed -and -not $process.HasExited) { Write-Untested 'how Windows closes the window of the program: it says that it did, but did not reach it on this desktop' }
                if ($exit -eq 3010) { Write-Host '   Windows wants a restart to finish.' }
            }
            finally { if (-not $process.HasExited) { $process.Kill(); $null = $process.WaitForExit(5000) } }
            Compare-All (Get-Expected $file["$third-de"])
            # The window has written its settings.
            $script:Kept = @(Get-Kept)
        }),
    @('uninstalling', {
            $code = @($Windows.RelatedProducts($UpgradeCode))[0]
            $link = "$Menu\$Name.lnk"
            if ($Plant) { Copy-Item -LiteralPath $link "$Work\planted.lnk" }
            $exit = Invoke-Msi "/x $code" 'uninstall'
            if ($exit -ne 0) { Write-Fault "uninstalling ended with $exit" }
            if ($Plant) { Copy-Item -LiteralPath "$Work\planted.lnk" $link }
            Compare-All @()
            if ($Plant) { Remove-Item -LiteralPath $link }
            Compare-Lines 'settings and drawings' $script:Kept (Get-Kept)
        }),
    @('the ZIP in a folder with blanks and umlauts, then without the right to write there', {
            $place = "$Work\Holzbau $([char]0xDC)bung gr$([char]0xF6)$([char]0xDF)er"
            Expand-Archive -LiteralPath (Join-Path $Packages "$Name-$first-portable.zip") -DestinationPath $place
            $exe = (Get-ChildItem -LiteralPath $place -Recurse -Filter 'fratocad.exe').FullName
            Test-Program $exe "$place\zwei.frato"
            $me = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
            $null = & icacls.exe $place /deny "*$me`:(OI)(CI)(WD,AD,WEA,WA)"
            try {
                $refused = $false; try { [IO.File]::WriteAllText("$place\x.txt", 'x') } catch { $refused = $true }
                if ($refused) { Write-Host '   writing there is refused' } else { Write-Fault 'writing there is not refused, so the program was not tried without the right' }
                Test-Program $exe "$Work\drawings\three.frato"
            }
            finally { $null = & icacls.exe $place /remove:d "*$me" }
            Remove-Item -LiteralPath (Split-Path $exe) -Recurse -Force
            Compare-All @()
        })
)
$number = 0
$done = 0
try {
    foreach ($step in $steps) {
        $number++
        if ($number -gt $Until) { break }
        Write-Host "$number. $($step[0])"
        & $step[1]
        $done = $number
    }
}
catch { Write-Fault "step $number stopped: $_" }
finally {
    Write-Host 'End'
    foreach ($code in @($Windows.RelatedProducts($UpgradeCode))) { $null = Invoke-Msi "/x $code" 'end' }
    Compare-All @()
    Get-Waiting | Where-Object { $_ -notin $waiting } | ForEach-Object { Write-Host "   until the next start of Windows there is still $($_.Split('?')[-1].TrimStart('\'))" }
}
for ($left = $done; $left -lt $steps.Count; $left++) { Write-Host "   NOT RUN$(if ($left -eq $number - 1 -and $number -le $Until) { ' to its end' }): $($left + 1). $($steps[$left][0])" }
$script:Untested | ForEach-Object { Write-Host "   NOT TESTED: $_" }
$said = "in $done of $($steps.Count) steps. Logs, profile and drawings: $Work"
if ($script:Faults) { Write-Host "$($script:Faults) differences $said"; exit 1 }
Write-Host "No difference $said"
