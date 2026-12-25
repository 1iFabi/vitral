# Puts the compiled mod into Windhawk the way its own window does for a local one. Needs administrator.
param([Parameter(Mandatory)][string]$Dll, [Parameter(Mandatory)][string]$Source, [Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
try {
    $id = 'local@vitral-lock'; $data = "$env:ProgramData\Windhawk"; $mods = "$data\Engine\Mods\64"; $keys = 'HKLM:\SOFTWARE\Windhawk\Engine\Mods'
    $bin = "$env:ProgramFiles\Windhawk\Compiler\x86_64-w64-mingw32\bin"
    $version = [regex]::Match([IO.File]::ReadAllText($Source), '@version\s+(\S+)').Groups[1].Value
    New-Item -ItemType Directory -Force $mods, "$data\ModsSource" | Out-Null
    foreach ($p in @('libc++.dll','libc++.whl'), @('libunwind.dll','libunwind.whl'), @('windhawk-mod-shim.dll','windhawk-mod-shim.dll')) {
        if (-not (Test-Path "$mods\$($p[1])")) { Copy-Item -LiteralPath "$bin\$($p[0])" "$mods\$($p[1])" }
    }
    # the first trial, replaced by this one
    if (Test-Path -LiteralPath "$keys\local@vitral-lock-test") { Remove-Item -LiteralPath "$keys\local@vitral-lock-test" -Recurse }
    if (Test-Path -LiteralPath "$data\ModsSource\local@vitral-lock-test.wh.cpp") { Remove-Item -LiteralPath "$data\ModsSource\local@vitral-lock-test.wh.cpp" }
    $name = "${id}_${version}_$(Get-Random -Minimum 100000 -Maximum 999999).dll"
    Copy-Item -LiteralPath $Dll "$mods\$name"
    Copy-Item -LiteralPath $Source "$data\ModsSource\$id.wh.cpp" -Force
    if (-not (Test-Path -LiteralPath "$keys\$id")) { New-Item -Path "$keys\$id" | Out-Null }
    $text = @{ LibraryFileName = $name; Include = 'LockApp.exe'; Exclude = ''; Architecture = 'x86-64'; Version = $version }
    foreach ($k in $text.Keys) { New-ItemProperty -LiteralPath "$keys\$id" -Name $k -Value $text[$k] -PropertyType String -Force | Out-Null }
    New-ItemProperty -LiteralPath "$keys\$id" -Name Disabled -Value 0 -PropertyType DWord -Force | Out-Null
    # Windows starts what is in its Run list some 40 s after sign-in; a task starts at once, in time to cover the screen while Seelen loads
    $glass = "$env:LOCALAPPDATA\Vitral\vitral-glass.exe"; $me = "$env:USERDOMAIN\$env:USERNAME"
    $how = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0 -Priority 4
    Register-ScheduledTask -TaskName 'Vitral Glass' -Action (New-ScheduledTaskAction -Execute $glass -Argument '--logon') -Trigger (New-ScheduledTaskTrigger -AtLogOn -User $me) -Principal (New-ScheduledTaskPrincipal -UserId $me -LogonType Interactive) -Settings $how -Force | Out-Null
    # earlier copies of ours; one still loaded stays until the next time
    Get-ChildItem $mods -Filter 'local@vitral-lock*_*.dll' | Where-Object Name -ne $name | Remove-Item -ErrorAction SilentlyContinue
    "OK $name" | Out-File $Out -Encoding utf8
} catch { "FAILED $_" | Out-File $Out -Encoding utf8; exit 1 }
