<#
.SYNOPSIS
    macstyle for Windows: a macOS-like Windows 10 or 11, in one command.

.DESCRIPTION
    Run it as your normal user (not "Run as administrator"), from the macstyle folder:

        powershell -ExecutionPolicy Bypass -File .\windows\install.ps1

    It installs free, open-source tools with winget (a dock and a top bar, Quick Look, a Spotlight-
    like search, automatic dark mode), the macOS cursor, the Inter and JetBrains Mono fonts,
    day-and-night wallpapers that follow dark mode, and a terminal with the macstyle prompt. Before
    changing anything it saves what it changes; .\windows\uninstall.ps1 puts it all back.

.PARAMETER Yes
    Answer every question with its default (no prompts).
.PARAMETER NoApps
    Do not install the dock, top bar, Quick Look, search and dark-mode apps.
.PARAMETER NoTerminal
    Leave the terminal and PowerShell alone.
.PARAMETER NoIcons
    Leave all icons alone.
.PARAMETER NoKeyboard
    Leave the keyboard alone (no Mac shortcuts with Alt).
.PARAMETER WindowButtons
    Also draw red, yellow and green window buttons at the top left of app windows. Off by default:
    most apps (Edge, Chrome, Teams, Terminal, File Explorer) draw their own title bar, so the Mac
    buttons would sit beside Windows' own and over the app's tabs.
.PARAMETER NoAdmin
    Skip the one step that needs administrator: the icons of every folder, the C: drive and the
    shortcuts shared by all users.
#>
[CmdletBinding()]
param([switch]$Yes, [switch]$NoApps, [switch]$NoTerminal, [switch]$NoIcons, [switch]$NoAdmin, [switch]$NoKeyboard, [switch]$WindowButtons)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 2
. (Join-Path $PSScriptRoot 'lib\common.ps1')

$FontNerdUrl = 'https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/JetBrainsMono.zip'
$FontInterUrl = 'https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip'
$CursorUrl = 'https://github.com/ful1e5/apple_cursor/releases/download/v2.0.1/macOS-Windows.zip'
$DefaultWallpaper = 'mountain'

# winget packages: id, what it is
$Apps = @(
    @('Seelen.SeelenUI', 'Seelen UI: a dock and a top bar'),
    @('QL-Win.QuickLook', 'QuickLook: press Space on a file to preview it'),
    @('Microsoft.PowerToys', 'PowerToys: Alt+Space searches apps and files, like Spotlight')
)
# (the leading comma keeps a one-item list a list: PowerShell would flatten it into its two strings)
$StoreApps = @(
    ,@('XP8JK4HZBVF435', 'Auto Dark Mode: dark mode at sunset, and a tray switch')
)
# How each app starts at sign-in: Start menu name, text that identifies its own startup entry,
# 'shortcut' (macstyle puts one in the Startup folder) or 'self' (the app registers itself the
# first time it runs; a shortcut is added only if it does not), its process, arguments
$Autostart = @(
    @('Seelen UI', 'Seelen', 'shortcut', 'seelen-ui', ''),
    @('QuickLook', 'QuickLook', 'shortcut', 'QuickLook', '/autorun'),
    @('PowerToys', 'PowerToys', 'self', 'PowerToys', ''),
    @('Auto Dark Mode', 'AutoDarkMode', 'self', 'AutoDarkModeSvc', '')
)
$TerminalApps = @(
    @('Starship.Starship', 'Starship: the prompt'),
    @('Fastfetch-cli.Fastfetch', 'fastfetch: system summary in new windows'),
    @('ajeetdsouza.zoxide', 'zoxide: z NAME jumps to a folder'),
    @('junegunn.fzf', 'fzf: fuzzy search'),
    @('lsd-rs.lsd', 'lsd: ls with icons')
)

# ---------------------------------------------------------------------------------------- steps

function Test-Preflight {
    Step 'Checking this computer'
    if ($PSVersionTable.PSVersion.Major -lt 5) { Fail 'PowerShell 5.1 or newer is needed.' }
    $build = [Environment]::OSVersion.Version.Build
    if ($build -lt 17763) { Fail "Windows 10 1809 or newer is needed (this is build $build)." }
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    if ((New-Object Security.Principal.WindowsPrincipal $id).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator) -and -not $env:MACSTYLE_ALLOW_ADMIN) {
        Fail 'run it as your normal user, not "Run as administrator": the settings would go to the wrong account.'
    }
    $script:HaveWinget = [bool](Get-Command winget -ErrorAction SilentlyContinue)
    $edition = if ($build -ge 22000) { 'Windows 11' } else { 'Windows 10' }
    Ok "$edition (build $build), PowerShell $($PSVersionTable.PSVersion)"
    if (-not $HaveWinget) { Warn 'winget is missing (install "App Installer" from the Microsoft Store): apps and terminal tools are skipped' }
}

function Install-WingetApp([string]$Id, [string]$What, [string]$Source = 'winget', [switch]$User) {
    $listed = winget list --id $Id -e --source $Source --accept-source-agreements 2>$null | Out-String
    if ($listed -match [regex]::Escape($Id)) { Ok "$What (already installed)"; return }
    Info "installing $What..."
    # Another installation still running (Windows Update, the Store, an earlier app) is waited out
    # -User: for you only, without administrator (fzf, for one, became an all-users .msi in 2026 and
    # keeps its portable zip for this scope); the default scope is tried when there is no such installer
    $scope = if ($User) { @('--scope', 'user') } else { @() }
    for ($try = 1; $try -le 4; $try++) {
        winget install --id $Id -e --source $Source @scope --silent --accept-package-agreements --accept-source-agreements --disable-interactivity | Out-Null
        $code = $LASTEXITCODE
        if ($code -ne 0 -and $scope -and $code -notin @(-1978334974, -1978334975)) { $scope = @(); $try--; continue }
        if ($code -notin @(-1978334974, -1978334975) -or $try -eq 4) { break }   # 0x8A150102 install in progress, 0x8A150101 package in use
        Info "another installation is running; trying again in 30 seconds ($try of 3)..."
        Start-Sleep -Seconds 30
    }
    if ($code -eq 0) {
        Add-Content -Path (Join-Path $State 'winget.txt') -Value $Id
        Ok $What
    } else {
        Warn "$What did not install (winget exit code $code)"
    }
}

function Install-Apps {
    Step 'Apps: dock and top bar, Quick Look, search, dark mode'
    if ($NoApps) { Warn 'skipped (-NoApps)'; return }
    if (-not $HaveWinget) { Warn 'skipped: no winget'; return }
    foreach ($a in $Apps) { Install-WingetApp $a[0] $a[1] }
    foreach ($a in $StoreApps) { Install-WingetApp $a[0] $a[1] 'msstore' }
}

function Test-SelfAutostart([string]$Match) {
    $run = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue
    if ($run) {
        foreach ($p in $run.PSObject.Properties) {
            if ($p.Name -notlike 'PS*' -and "$($p.Name) $($p.Value)" -like "*$Match*") { return $true }
        }
    }
    foreach ($t in @(Get-ScheduledTask -ErrorAction SilentlyContinue)) {
        $exe = @($t.Actions | ForEach-Object { $x = $_.PSObject.Properties['Execute']; if ($x) { $x.Value } }) -join ' '
        if ("$($t.TaskPath)$($t.TaskName) $exe" -like "*$Match*") { return $true }
    }
    return $false
}

function Start-AppsAtSignIn {
    Step 'Apps: running now and at every sign-in'
    if ($NoApps) { Warn 'skipped (-NoApps)'; return }
    try { $startApps = @(Get-StartApps) } catch { Warn "the Start menu list is not available, so the apps were not set to start: $($_.Exception.Message)"; return }
    $startup = [Environment]::GetFolderPath('Startup')
    $explorer = Join-Path $env:WINDIR 'explorer.exe'
    foreach ($a in $Autostart) {
        $name = $a[0]; $match = $a[1]; $how = $a[2]; $proc = $a[3]; $arg = $a[4]
        $app = $startApps | Where-Object { $_.Name -like "$name*" } | Select-Object -First 1
        if (-not $app) { Warn "$name is not installed: skipped"; continue }

        # A desktop app is started by its file, a Store app through the Apps folder
        if (Test-Path -LiteralPath $app.AppID -PathType Leaf) {
            $target = $app.AppID
            if ($proc -eq 'AutoDarkModeSvc') {
                $svc = Join-Path (Split-Path (Split-Path $target)) 'core\AutoDarkModeSvc.exe'
                if (Test-Path $svc) { $target = $svc }
            }
        } else {
            $target = $explorer; $arg = "shell:AppsFolder\$($app.AppID)"
        }

        if (-not (Get-Process -Name $proc -ErrorAction SilentlyContinue)) {
            if ($arg) { Start-Process -FilePath $target -ArgumentList $arg } else { Start-Process -FilePath $target }
        }

        $self = Test-SelfAutostart $match
        if ($how -eq 'self' -and -not $self) {
            for ($i = 0; $i -lt 15 -and -not $self; $i++) { Start-Sleep -Seconds 1; $self = Test-SelfAutostart $match }
        }
        if ($self) { Ok "$name (starts at sign-in by itself)"; continue }

        $lnk = Join-Path $startup "$name (macstyle).lnk"
        $shell = New-Object -ComObject WScript.Shell
        $s = $shell.CreateShortcut($lnk)
        $s.TargetPath = $target
        $s.Arguments = $arg
        $s.WindowStyle = 7
        $s.Description = "macstyle: starts $name at sign-in"
        $s.Save()
        Add-Installed $lnk
        Ok "$name (starts at sign-in)"
    }
}

function Set-FolderIcon([string]$Folder, [string]$Icon) {
    # A folder's own icon lives in its hidden desktop.ini ([.ShellClassInfo] IconResource=...)
    $ini = Join-Path $Folder 'desktop.ini'
    Save-File $ini
    $lines = @()
    if (Test-Path -LiteralPath $ini) {
        $lines = @(Get-Content -LiteralPath $ini)
        (Get-Item -LiteralPath $ini -Force).Attributes = 'Normal'
    }
    $out = New-Object System.Collections.Generic.List[string]
    $inSection = $false; $done = $false
    foreach ($l in $lines) {
        if ($l -match '^\s*\[') {
            if ($inSection -and -not $done) { $out.Add("IconResource=$Icon,0"); $done = $true }
            $inSection = $l -match '^\s*\[\.ShellClassInfo\]'
        } elseif ($inSection -and $l -match '^\s*(IconResource|IconFile|IconIndex)\s*=') { continue }
        $out.Add($l)
    }
    if (-not $done) {
        if (-not $inSection) { $out.Add('[.ShellClassInfo]') }
        $out.Add("IconResource=$Icon,0")
    }
    [IO.File]::WriteAllLines($ini, $out, [Text.Encoding]::Unicode)
    (Get-Item -LiteralPath $ini -Force).Attributes = 'Hidden, System'
    # Explorer reads desktop.ini only in read-only or system folders
    $d = Get-Item -LiteralPath $Folder -Force
    if (-not ($d.Attributes -band ([IO.FileAttributes]::ReadOnly -bor [IO.FileAttributes]::System))) {
        $d.Attributes = $d.Attributes -bor [IO.FileAttributes]::ReadOnly
        Add-Content -Path (Join-Path $Original 'readonly-folders.txt') -Value $Folder   # cleared again by the uninstall
    }
}

function Set-ContentFolderIcons([string[]]$Parents, [string]$Icon, [int]$Max = 600) {
    # Windows 11 draws a folder that has files in it from its contents (the yellow folder with a
    # page), ignoring the folder icon set for the whole computer: only a folder's own icon wins over
    # that. So the folders you see (on the desktop and directly in your folders) get their own.
    # Folders with an icon of their own already, hidden or system folders and links are left alone.
    $n = 0
    foreach ($parent in $Parents) {
        if (-not $parent -or -not (Test-Path -LiteralPath $parent -PathType Container)) { continue }
        foreach ($d in @(Get-ChildItem -LiteralPath $parent -Directory -ErrorAction SilentlyContinue)) {
            if ($n -ge $Max) { return $n }
            if ($d.Name.StartsWith('.') -or $d.Attributes -band ([IO.FileAttributes]::Hidden -bor [IO.FileAttributes]::System -bor [IO.FileAttributes]::ReparsePoint)) { continue }
            $ini = Join-Path $d.FullName 'desktop.ini'
            if (Test-Path -LiteralPath $ini) {
                $text = Get-Content -LiteralPath $ini -Raw -ErrorAction SilentlyContinue
                if ($text -match '(?im)^\s*(IconResource|IconFile)\s*=') { continue }   # its own icon (or macstyle's already)
            }
            try { Set-FolderIcon $d.FullName $Icon; $n++ } catch { }
        }
    }
    return $n
}

function Install-SeelenIcons([string]$SvgDir) {
    # An icon pack for the Seelen UI dock, switched on in its settings
    $root = Join-Path $env:APPDATA 'com.seelen.seelen-ui'
    $seelen = $null
    try { $seelen = Get-StartApps | Where-Object { $_.Name -eq 'Seelen UI' } | Select-Object -First 1 } catch { }
    if (-not $seelen -and -not (Test-Path $root)) { Warn 'Seelen UI is not installed: dock icons skipped'; return }

    $pack = Join-Path $root 'iconpacks\macstyle'
    New-Item -ItemType Directory -Force -Path (Join-Path $pack 'icons') | Out-Null
    Copy-Item (Join-Path $SvgDir '*.svg') (Join-Path $pack 'icons') -Force
    Add-Installed $pack

    $entries = New-Object System.Collections.Generic.List[object]
    $seen = @{}
    $add = {
        param([string]$Kind, [string]$Value, [string]$Icon)
        if (-not $Value -or $seen.ContainsKey("$Kind|$Value")) { return }
        $seen["$Kind|$Value"] = $true
        $e = [ordered]@{ type = 'unique' }
        $e[$Kind] = $Value
        $e['icon'] = [ordered]@{ base = "icons/$Icon.svg" }
        $entries.Add($e)
    }
    try {
        foreach ($app in @(Get-StartApps)) {
            $icon = Get-IconFor $app.Name
            if (-not $icon) { continue }
            if (Test-Path -LiteralPath $app.AppID -PathType Leaf) { & $add 'path' $app.AppID $icon } else { & $add 'umid' $app.AppID $icon }
        }
    } catch { }
    $shell = New-Object -ComObject WScript.Shell
    $menus = @((Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'), (Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'))
    foreach ($lnk in @(Get-ChildItem -LiteralPath $menus -Filter '*.lnk' -Recurse -ErrorAction SilentlyContinue)) {
        $icon = Get-IconFor $lnk.BaseName
        if (-not $icon) { continue }
        & $add 'path' $lnk.FullName $icon
        try { $t = $shell.CreateShortcut($lnk.FullName).TargetPath; if ($t -like '*.exe') { & $add 'path' $t $icon } } catch { }
    }
    & $add 'path' (Join-Path $env:WINDIR 'explorer.exe') 'finder'
    & $add 'umid' 'Microsoft.Windows.Explorer' 'finder'
    $entries.Add([ordered]@{ type = 'custom'; key = '@seelen/weg::folder'; icon = [ordered]@{ base = 'icons/folder.svg' } })
    $entries.Add([ordered]@{ type = 'custom'; key = '@seelen/weg::start-menu'; icon = [ordered]@{ base = 'icons/launchpad.svg' } })

    $meta = [ordered]@{
        id       = '@macstyle/icons'
        metadata = [ordered]@{ displayName = 'macstyle'; description = 'macOS icons (MacTahoe) for the dock' }
        entries  = $entries.ToArray()
    }
    # JSON is valid YAML; written without a byte order mark
    $utf8 = New-Object Text.UTF8Encoding $false
    [IO.File]::WriteAllText((Join-Path $pack 'metadata.yml'), (ConvertTo-Json -InputObject $meta -Depth 6), $utf8)

    # Switch the pack on (Seelen UI stopped while its settings are written)
    $settings = Join-Path $root 'settings.json'
    $keep = Join-Path $Original 'seelen-settings.json'
    [void](Invoke-SeelenStopped {
        if ((Test-Path $settings) -and -not (Test-Path $keep)) { Copy-Item $settings $keep }   # a copy, just in case
        Set-SeelenIconPack $true
    })
    Start-Seelen
    Ok "dock: $($entries.Count) apps and places with macOS icons (Seelen UI icon pack)"
}

function Install-Icons {
    Step 'macOS icons: desktop, your folders, shortcuts and the dock'
    if ($NoIcons) { Warn 'skipped (-NoIcons)'; return }
    $dir = Join-Path $State 'icons'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item (Join-Path $PSScriptRoot 'icons\*') $dir -Recurse -Force
    $ico = Join-Path $dir 'ico'

    # Desktop icons, for you only (what Settings > Desktop icon settings > Change Icon does)
    $clsid = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID'
    $desk = [ordered]@{
        '{20D04FE0-3AEA-1069-A2D8-08002B30309D}' = 'computer'        # This PC
        '{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}' = 'network'         # Network
        '{59031a47-3f72-44a7-89c5-5595fe6b30ee}' = 'folder-home'     # your user folder
        '{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}' = 'control-panel'   # Control Panel
    }
    foreach ($k in $desk.Keys) { Set-RegValue "$clsid\$k\DefaultIcon" '' ((Join-Path $ico "$($desk[$k]).ico") + ',0') 'String' }
    $bin = "$clsid\{645FF040-5081-101B-9F08-00AA002F954E}\DefaultIcon"
    Set-RegValue $bin '' ((Join-Path $ico 'trash-empty.ico') + ',0') 'String'
    Set-RegValue $bin 'empty' ((Join-Path $ico 'trash-empty.ico') + ',0') 'String'
    Set-RegValue $bin 'full' ((Join-Path $ico 'trash-full.ico') + ',0') 'String'
    Ok 'desktop: This PC, Recycle Bin, Network, your folder, Control Panel'

    # Your own folders
    $folders = [ordered]@{}
    $folders[[Environment]::GetFolderPath('Desktop')] = 'folder-desktop'
    $folders[[Environment]::GetFolderPath('MyDocuments')] = 'folder-documents'
    $folders[[Environment]::GetFolderPath('MyMusic')] = 'folder-music'
    $folders[[Environment]::GetFolderPath('MyPictures')] = 'folder-pictures'
    $folders[[Environment]::GetFolderPath('MyVideos')] = 'folder-videos'
    $dlName = '{374DE290-123F-4565-9164-B4BA2B7A4F2B}'
    $dl = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders' -Name $dlName -ErrorAction SilentlyContinue
    if ($dl) { $folders[$dl.$dlName] = 'folder-downloads' } else { $folders[(Join-Path $HOME 'Downloads')] = 'folder-downloads' }
    foreach ($od in @($env:OneDrive, $env:OneDriveCommercial)) { if ($od) { $folders[$od] = 'folder-cloud' } }
    $done = @()
    foreach ($f in $folders.Keys) {
        if (-not $f -or -not (Test-Path -LiteralPath $f -PathType Container)) { continue }
        try { Set-FolderIcon $f (Join-Path $ico "$($folders[$f]).ico"); $done += (Split-Path $f -Leaf) }
        catch { Warn "${f}: $($_.Exception.Message)" }
    }
    Ok "your folders: $($done -join ', ')"
    $parents = @([Environment]::GetFolderPath('Desktop')) + @($folders.Keys) + @($HOME)
    $m = Set-ContentFolderIcons ($parents | Select-Object -Unique) (Join-Path $ico 'folder.ico')
    Ok "$m folders on your desktop and in your folders: the blue macOS folder"

    # Shortcuts: your Start menu, desktop and taskbar pins
    $n = Set-ShortcutIcons @(
        (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'),
        [Environment]::GetFolderPath('Desktop'),
        (Join-Path $env:APPDATA 'Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar')
    ) $ico
    if ($n) { Ok "$n app shortcuts in your Start menu, desktop and taskbar" }
    else { Ok 'app shortcuts in your Start menu, desktop and taskbar: already done' }

    if (-not $NoApps) { Install-SeelenIcons (Join-Path $dir 'svg') }
    Update-Icons
}

function Install-MachineIcons {
    Step 'macOS icons for every folder, the C: drive and shared shortcuts (administrator, once)'
    if ($NoIcons -or $NoAdmin) { Warn 'skipped'; return }
    if (-not $Yes) {
        $a = Read-Host '       Windows allows these only for the whole computer and will ask for administrator. Go ahead? [Y/n]'
        if ($a -match '^[nN]') { Warn 'skipped'; return }
    }
    $psArgs = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ('"' + (Join-Path $PSScriptRoot 'lib\machine-icons.ps1') + '"'),
        '-Source', ('"' + (Join-Path $State 'icons\ico') + '"'))
    # Recorded before it runs: if it stops halfway, uninstall.ps1 still undoes what it changed
    $marker = Join-Path $State 'machine-icons.txt'
    $hadMarker = Test-Path $marker
    Set-Content -Path $marker -Value (Get-Date -Format o)
    try {
        $p = Start-Process -FilePath (Get-Command powershell.exe).Source -ArgumentList $psArgs -Verb RunAs -WindowStyle Hidden -Wait -PassThru
    } catch {
        if (-not $hadMarker) { Remove-Item $marker -Force }   # nothing ran
        Warn 'skipped: administrator was not approved (run the install again to try once more)'
        return
    }
    if ($p.ExitCode -ne 0) {
        Warn "did not finish (exit code $($p.ExitCode)); see $(Join-Path $env:ProgramData 'macstyle\machine-icons.log')"
        return
    }
    Update-Icons
    Ok 'every folder, the C: drive and the Start menu shortcuts shared by all users'
}

function Install-Fonts {
    Step 'Fonts: Inter (like SF Pro) and JetBrains Mono with icons'
    $dir = Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Fonts'
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $tmp = New-TempDir
    try {
        $sets = @(
            @($FontInterUrl, @('InterVariable.ttf', 'InterVariable-Italic.ttf')),
            @($FontNerdUrl, @('JetBrainsMonoNerdFont-Regular.ttf', 'JetBrainsMonoNerdFont-Bold.ttf', 'JetBrainsMonoNerdFont-Italic.ttf', 'JetBrainsMonoNerdFont-BoldItalic.ttf'))
        )
        foreach ($set in $sets) {
            $zip = Join-Path $tmp ([IO.Path]::GetFileName($set[0]))
            Get-Download $set[0] $zip
            $out = Join-Path $tmp ([IO.Path]::GetFileNameWithoutExtension($zip))
            Expand-Archive -Path $zip -DestinationPath $out -Force
            foreach ($name in $set[1]) {
                $src = Get-ChildItem -Path $out -Recurse -Filter $name | Select-Object -First 1
                if (-not $src) { Warn "$name is not in $($set[0])"; continue }
                $dest = Join-Path $dir $name
                if (-not (Test-Path $dest)) {
                    Copy-Item $src.FullName $dest
                    Add-Installed $dest
                }
                $reg = ([IO.Path]::GetFileNameWithoutExtension($name) -replace '-', ' ') + ' (TrueType)'
                Set-RegValue 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts' $reg $dest 'String'
                [void][Native]::AddFontResource($dest)
            }
        }
    } finally { Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue }
    [void][Native]::SendMessageTimeout([IntPtr]0xffff, 0x001D, [IntPtr]::Zero, [IntPtr]::Zero, 2, 1000, [ref][IntPtr]::Zero)
    Ok 'Inter and JetBrainsMono Nerd Font (for you only, no administrator needed)'
}

function Install-Cursor {
    Step 'The macOS cursor'
    $dest = Join-Path $State 'cursors'
    if (-not (Test-Path (Join-Path $dest 'Pointer.cur'))) {
        $tmp = New-TempDir
        try {
            Get-Download $CursorUrl (Join-Path $tmp 'cursor.zip')
            Expand-Archive -Path (Join-Path $tmp 'cursor.zip') -DestinationPath $tmp -Force
            New-Item -ItemType Directory -Force -Path $dest | Out-Null
            Copy-Item (Join-Path $tmp 'macOS-Regular-Windows\*') $dest -Recurse -Force
        } finally { Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue }
    }
    $key = 'HKCU:\Control Panel\Cursors'
    $map = [ordered]@{
        'Arrow' = 'Pointer.cur'; 'Help' = 'Help.cur'; 'AppStarting' = 'Work.ani'; 'Wait' = 'Busy.ani';
        'Crosshair' = 'Cross.cur'; 'IBeam' = 'Text.cur'; 'NWPen' = 'Handwriting.cur'; 'No' = 'Unavailiable.cur';
        'SizeNS' = 'Vert.cur'; 'SizeWE' = 'Horz.cur'; 'SizeNWSE' = 'Dng1.cur'; 'SizeNESW' = 'Dng2.cur';
        'SizeAll' = 'Move.cur'; 'UpArrow' = 'Alternate.cur'; 'Hand' = 'Link.cur'; 'Pin' = 'Pin.cur'; 'Person' = 'Person.cur'
    }
    Set-RegValue $key '' 'macOS (macstyle)' 'String'
    foreach ($k in $map.Keys) { Set-RegValue $key $k (Join-Path $dest $map[$k]) 'ExpandString' }
    Set-RegValue $key 'Scheme Source' 1 'DWord'
    [void][Native]::SystemParametersInfo(0x0057, 0, $null, 3)   # SPI_SETCURSORS: load them now
    Ok 'macOS cursor (by ful1e5, apple_cursor)'
}

function Install-Wallpapers {
    Step 'Wallpapers that follow dark mode'
    $dest = Join-Path $State 'wallpapers'
    New-Item -ItemType Directory -Force -Path $dest | Out-Null
    Copy-Item (Join-Path $Repo 'wallpapers\*.jpg') $dest -Force
    Copy-Item (Join-Path $Repo 'wallpapers\CREDITS.txt') $dest -Force
    $cfg = Join-Path $State 'config.json'
    if (-not (Test-Path $cfg)) { @{ wallpaper = $DefaultWallpaper } | ConvertTo-Json | Set-Content -Path $cfg -Encoding UTF8 }
    Set-RegValue 'HKCU:\Control Panel\Desktop' 'WallpaperStyle' '10' 'String'   # fill
    Set-RegValue 'HKCU:\Control Panel\Desktop' 'TileWallpaper' '0' 'String'
    Save-RegValue 'HKCU:\Control Panel\Desktop' 'WallPaper'

    # The dark-mode watcher: picks the day or night picture now and whenever dark mode changes,
    # started at every sign-in from the Startup folder. Built from lib\macstyle-darkswitch.cs: it
    # sleeps until Windows reports the change (no CPU while waiting). The PowerShell script is the
    # fallback where the C# compiler is missing.
    $bin = Join-Path $State 'bin'
    New-Item -ItemType Directory -Force -Path $bin | Out-Null
    Copy-Item (Join-Path $PSScriptRoot 'lib\macstyle-darkswitch.ps1') $bin -Force
    $script = Join-Path $bin 'macstyle-darkswitch.ps1'
    Stop-DarkSwitch
    $exe = Join-Path $bin 'macstyle-darkswitch.exe'
    $csc = Get-Csc
    if ($csc) {
        $p = Start-Process -FilePath $csc -ArgumentList @('/nologo', '/target:winexe', '/optimize', "`"/out:$exe`"",
            "`"$(Join-Path $PSScriptRoot 'lib\macstyle-darkswitch.cs')`"") -NoNewWindow -Wait -PassThru -RedirectStandardOutput (Join-Path $State 'darkswitch-build.log')
        if ($p.ExitCode -ne 0) { Remove-Item $exe -Force -ErrorAction SilentlyContinue }
    }
    $lnk = Join-Path ([Environment]::GetFolderPath('Startup')) 'macstyle dark mode.lnk'
    $shell = New-Object -ComObject WScript.Shell
    $s = $shell.CreateShortcut($lnk)
    if (Test-Path $exe) {
        Add-Installed $exe
        $s.TargetPath = $exe; $s.Arguments = ''
    } else {
        $s.TargetPath = (Get-Command powershell.exe).Source
        $s.Arguments = "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$script`""
    }
    $s.WindowStyle = 7
    $s.Description = 'macstyle: wallpapers that follow dark mode'
    $s.Save()
    Add-Installed $lnk
    if (Test-Path $exe) {
        Start-Process -FilePath $exe -ArgumentList '-once' -Wait
        Start-Process -FilePath $exe
    } else {
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $script -Once
        Start-Process -WindowStyle Hidden -FilePath (Get-Command powershell.exe).Source -ArgumentList @('-NoProfile', '-WindowStyle', 'Hidden', '-ExecutionPolicy', 'Bypass', '-File', "`"$script`"")
    }
    Ok "six day-and-night pairs in $dest; `"$DefaultWallpaper`" set"
}

function Set-TopBarAndDock {
    Step 'Top bar and dock like macOS (Seelen UI)'
    if ($NoApps) { Warn 'skipped (-NoApps)'; return }
    if (-not (Get-Seelen) -and -not (Test-Path $SeelenRoot)) { Warn 'Seelen UI is not installed: skipped'; return }
    $script:dockCount = 0
    [void](Invoke-SeelenStopped { $script:dockCount = Set-SeelenLook })
    $n = $script:dockCount
    Start-Seelen
    Ok 'top bar: system menu, the app name in bold, status icons, Control Centre and the clock on the right'
    Ok "dock: Finder, Launchpad and $($n - 2) more, the Trash after a divider; magnified under the pointer"
    Ok "a dock on every screen: the main one with your apps, the others with the windows open on them"
}

function Install-WindowButtons {
    Step 'Window buttons: close, minimize and zoom at the top left, like macOS'
    if (-not $WindowButtons) {
        # off unless asked for (-WindowButtons); a copy started by an earlier install is stopped
        Stop-WindowButtons
        Remove-Item (Join-Path ([Environment]::GetFolderPath('Startup')) 'macstyle window buttons.lnk') -Force -ErrorAction SilentlyContinue
        Ok "Windows' own window buttons (add -WindowButtons for the Mac ones)"
        return
    }
    # Built here with the C# compiler that is part of Windows (.NET Framework 4), so nothing is
    # downloaded and the program is made from the source in this repository
    $csc = Get-Csc
    if (-not $csc) { Warn 'skipped: the .NET Framework 4 C# compiler is not on this computer'; return }
    $bin = Join-Path $State 'bin'
    New-Item -ItemType Directory -Force -Path $bin | Out-Null
    $exe = Join-Path $bin 'macstyle-buttons.exe'
    Stop-WindowButtons
    $src = Join-Path $PSScriptRoot 'buttons\macstyle-buttons.cs'
    $logFile = Join-Path $State 'buttons-build.log'
    $p = Start-Process -FilePath $csc -ArgumentList @('/nologo', '/target:winexe', '/optimize', "`"/out:$exe`"",
        '/r:System.Windows.Forms.dll', '/r:System.Drawing.dll', "`"$src`"") -NoNewWindow -Wait -PassThru -RedirectStandardOutput $logFile
    if ($p.ExitCode -ne 0 -or -not (Test-Path $exe)) { Warn "could not build them, see $logFile"; return }
    Add-Installed $exe
    $lnk = Join-Path ([Environment]::GetFolderPath('Startup')) 'macstyle window buttons.lnk'
    $shell = New-Object -ComObject WScript.Shell
    $s = $shell.CreateShortcut($lnk)
    $s.TargetPath = $exe
    $s.Description = 'macstyle: close, minimize and zoom buttons at the top left of app windows'
    $s.Save()
    Add-Installed $lnk
    Start-Process -FilePath $exe
    Ok 'red, yellow and green buttons at the top left of every app window (they start at every sign-in)'
}

function Set-Desktop {
    Step 'Desktop settings'
    $adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
    if ([Environment]::OSVersion.Version.Build -ge 22000) {
        Set-RegValue $adv 'TaskbarAl' 1 'DWord'   # taskbar icons in the middle, like a dock
    }
    # Accent colour: the macOS blue (ABGR), on title bars and the Start menu off
    $dwm = 'HKCU:\Software\Microsoft\Windows\DWM'
    Set-RegValue $dwm 'AccentColor' 0xFFFF840A 'DWord'
    Set-RegValue $dwm 'ColorizationColor' 0xC40A84FF 'DWord'
    Set-RegValue 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent' 'AccentColorMenu' 0xFFFF840A 'DWord'
    Ok 'taskbar centred, accent colour blue'
}

function Set-Finder {
    Step 'File Explorer like Finder'
    $adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
    Set-RegValue $adv 'HideFileExt' 1 'DWord'                    # names without .docx, .jpg, as in Finder
    Set-RegValue $adv 'ShowStatusBar' 0 'DWord'
    Set-RegValue $adv 'AutoCheckSelect' 0 'DWord'                # no tick boxes on files
    Set-RegValue $adv 'UseCompactMode' 0 'DWord'
    Set-RegValue $adv 'ShowSyncProviderNotifications' 0 'DWord'  # no OneDrive banners in the window
    # Gallery out of the sidebar; Home stays: its recent files are Finder's Recents
    Set-RegValue 'HKCU:\Software\Classes\CLSID\{e88865ea-0e1c-4e20-9aa6-edcd0212c87c}' 'System.IsPinnedToNameSpaceTree' 0 'DWord'
    Ok 'file extensions hidden, no status bar or tick boxes, Gallery out of the sidebar'
}

function Set-QuietSounds {
    Step 'Sounds: quiet, like a Mac'
    # macOS plays a sound for notifications and alerts, not for every click, folder or device.
    # Every other event of the current sound scheme is set to no sound (each one is saved first).
    $keep = @('.Default', 'SystemAsterisk', 'SystemExclamation', 'SystemHand', 'CriticalBatteryAlarm', 'LowBatteryAlarm')
    $n = 0
    foreach ($app in @(Get-ChildItem 'HKCU:\AppEvents\Schemes\Apps' -ErrorAction SilentlyContinue)) {
        foreach ($ev in @(Get-ChildItem -LiteralPath $app.PSPath -ErrorAction SilentlyContinue)) {
            if ($keep -contains $ev.PSChildName -or $ev.PSChildName -like 'Notification*') { continue }
            $cur = $ev.Name -replace '^HKEY_CURRENT_USER', 'HKCU:'
            $cur = "$cur\.Current"
            if (-not (Test-Path -LiteralPath $cur)) { continue }
            $v = (Get-Item -LiteralPath $cur).GetValue('')
            if (-not $v) { continue }
            Set-RegValue $cur '' '' 'ExpandString'
            $n++
        }
    }
    if ($n) { Ok "$n event sounds off; notifications and alerts keep theirs" }
    else { Ok 'event sounds already off; notifications and alerts keep theirs' }
}

function Set-LockScreen {
    Step 'Lock screen: the same picture as the desktop'
    $pic = Join-Path $State "wallpapers\$DefaultWallpaper-l.jpg"
    if (-not (Test-Path $pic)) { Warn 'no wallpaper to use: skipped'; return }
    try {
        $cdm = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'
        $none = Join-Path $Original 'lockscreen-none.txt'
        if (-not (Get-SavedLockScreen) -and -not (Test-Path $none)) {
            $saved = $null; $why = $null
            try { $saved = Save-LockScreenImage (Join-Path $Original 'lockscreen') } catch { $why = $_.Exception.Message }
            if (-not $saved) {
                # Some Windows 11 builds do not hand the picture over. With Windows Spotlight on (the
                # default) nothing is lost: the uninstall switches Spotlight back on. A picture of your
                # own that cannot be kept is left where it is.
                $spot = (Get-ItemProperty $cdm -Name RotatingLockScreenEnabled -ErrorAction SilentlyContinue)
                if ($why -and $spot -and $spot.RotatingLockScreenEnabled -eq 0) {
                    Warn 'your own lock screen picture could not be saved for the uninstall, so it stays as it is'
                    return
                }
                Set-Content $none $(if ($why) { 'spotlight' } else { 'none' })
            }
        }
        # Windows Spotlight would replace it with its own pictures
        Set-RegValue $cdm 'RotatingLockScreenEnabled' 0 'DWord'
        Set-RegValue $cdm 'RotatingLockScreenOverlayEnabled' 0 'DWord'
        Set-LockScreenImage $pic
        Ok "$DefaultWallpaper picture on the lock screen"
    } catch {
        Warn "the lock screen picture could not be set here: $($_.Exception.Message)"
    }
}

function Set-PowerToysLean($s) {
    # Only what macstyle uses keeps running: Command Palette (Alt+Space) and Keyboard Manager.
    # These modules each run in the background (about 400 MB together) and are switched off;
    # File Explorer add-ons (PowerRename, Image Resizer, previews) only load when used and stay.
    foreach ($m in @('AlwaysOnTop', 'Awake', 'ColorPicker', 'FancyZones', 'FindMyMouse', 'MouseHighlighter',
            'Measure Tool', 'Peek', 'Shortcut Guide')) {
        if ($s.enabled.PSObject.Properties[$m]) { $s.enabled.$m = $false }
        else { $s.enabled | Add-Member -NotePropertyName $m -NotePropertyValue $false }
    }
    if ($s.enabled.PSObject.Properties['CmdPal']) { $s.enabled.CmdPal = $true }
    else { $s.enabled | Add-Member -NotePropertyName 'CmdPal' -NotePropertyValue $true }
}

function Set-PowerToysOnlySearch {
    # With -NoKeyboard the keyboard step is skipped; the unused modules still go off
    if (-not ($NoKeyboard -and -not $NoApps)) { return }
    $settings = Join-Path $env:LOCALAPPDATA 'Microsoft\PowerToys\settings.json'
    if (-not (Test-Path $settings)) { return }
    Save-File $settings
    $s = Read-Text $settings | ConvertFrom-Json
    if (-not $s.PSObject.Properties['enabled']) { return }
    Set-PowerToysLean $s
    [IO.File]::WriteAllText($settings, (ConvertTo-Json -InputObject $s -Depth 30), (New-Object Text.UTF8Encoding $false))
}

function Set-MacKeyboard {
    Step 'Keyboard: Mac shortcuts with the key where Cmd is (Alt)'
    if ($NoKeyboard -or $NoApps) { Warn 'skipped'; return }
    $pt = Join-Path $env:LOCALAPPDATA 'Microsoft\PowerToys'
    $exe = @((Join-Path $env:LOCALAPPDATA 'PowerToys\PowerToys.exe'), (Join-Path $env:ProgramFiles 'PowerToys\PowerToys.exe')) |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    if (-not $exe) { Warn 'PowerToys is not installed: skipped'; return }
    # Alt (18) + key -> Ctrl (17) + key, in PowerToys Keyboard Manager (key codes as PowerToys stores them)
    $maps = @()
    foreach ($k in @(67, 86, 88, 90, 65, 83, 70, 84, 87, 78, 80, 82, 76)) {   # C V X Z A S F T W N P R L
        $maps += [ordered]@{ originalKeys = "18;$k"; exactMatch = $false; newRemapKeys = "17;$k" }
    }
    foreach ($k in @(90, 84)) {   # Alt+Shift+Z redo, Alt+Shift+T reopen tab
        $maps += [ordered]@{ originalKeys = "18;16;$k"; exactMatch = $false; newRemapKeys = "17;16;$k" }
    }
    $maps += [ordered]@{ originalKeys = '18;81'; exactMatch = $false; newRemapKeys = '18;115' }   # Alt+Q quits (Alt+F4)

    $file = Join-Path $pt 'Keyboard Manager\default.json'
    Save-File $file
    $cfg = $null
    if (Test-Path $file) { try { $cfg = Read-Text $file | ConvertFrom-Json } catch { $cfg = $null } }
    $global = @()
    if ($cfg -and $cfg.PSObject.Properties['remapShortcuts'] -and $cfg.remapShortcuts.PSObject.Properties['global']) {
        $global = @($cfg.remapShortcuts.global | Where-Object { $_ })
    }
    $taken = @($global | ForEach-Object { $_.originalKeys })
    foreach ($m in $maps) { if ($taken -notcontains $m.originalKeys) { $global += New-Object psobject -Property $m } }
    if (-not $cfg) {
        $cfg = New-Object psobject -Property ([ordered]@{
            remapKeys = [ordered]@{ inProcess = @() }; remapKeysToText = [ordered]@{ inProcess = @() }
            remapShortcuts = [ordered]@{ global = @(); appSpecific = @() }; remapShortcutsToText = [ordered]@{ global = @(); appSpecific = @() }
        })
    }
    $cfg.remapShortcuts.global = $global
    $utf8 = New-Object Text.UTF8Encoding $false
    New-Item -ItemType Directory -Force -Path (Split-Path $file) | Out-Null
    [IO.File]::WriteAllText($file, (ConvertTo-Json -InputObject $cfg -Depth 10), $utf8)

    # Keyboard Manager switched on in PowerToys' own settings
    $settings = Join-Path $pt 'settings.json'
    Save-File $settings
    $s = New-Object psobject
    if (Test-Path $settings) { try { $s = Read-Text $settings | ConvertFrom-Json } catch { $s = New-Object psobject } }
    if (-not $s.PSObject.Properties['enabled']) { $s | Add-Member -NotePropertyName 'enabled' -NotePropertyValue (New-Object psobject) }
    if ($s.enabled.PSObject.Properties['Keyboard Manager']) { $s.enabled.'Keyboard Manager' = $true }
    else { $s.enabled | Add-Member -NotePropertyName 'Keyboard Manager' -NotePropertyValue $true }
    Set-PowerToysLean $s
    [IO.File]::WriteAllText($settings, (ConvertTo-Json -InputObject $s -Depth 30), $utf8)

    # PowerToys reads them when it starts
    $running = @(Get-Process -Name 'PowerToys' -ErrorAction SilentlyContinue)
    if ($running) { $running | Stop-Process -Force; Start-Sleep -Seconds 2; Start-Process -FilePath $exe }
    Ok 'Alt+C, V, X, Z, A, S, F, T, W, N, P, R, L work like Cmd; Alt+Q quits (PowerToys Keyboard Manager)'
    Ok 'PowerToys: only search (Alt+Space) and Keyboard Manager run; 9 unused modules off'
}

function Install-Terminal {
    Step 'Terminal: the macstyle prompt, colours, font and a see-through window'
    if ($NoTerminal) { Warn 'skipped (-NoTerminal)'; return }
    if ($HaveWinget) {
        foreach ($a in $TerminalApps) { Install-WingetApp $a[0] $a[1] -User }
        if (-not (Get-Command wt.exe -ErrorAction SilentlyContinue)) { Install-WingetApp 'Microsoft.WindowsTerminal' 'Windows Terminal' }
    }
    $env:Path = [Environment]::GetEnvironmentVariable('Path', 'User') + ';' + [Environment]::GetEnvironmentVariable('Path', 'Machine')

    # Configs: the prompt, fastfetch and lsd
    $cfg = Join-Path $HOME '.config'
    Put-File (Join-Path $PSScriptRoot 'terminal\starship.toml') (Join-Path $cfg 'macstyle\starship.toml')
    Put-File (Join-Path $Repo 'terminal\fastfetch.jsonc') (Join-Path $cfg 'fastfetch\config.jsonc')
    Put-File (Join-Path $Repo 'terminal\lsd\config.yaml') (Join-Path $env:APPDATA 'lsd\config.yaml')
    Put-File (Join-Path $Repo 'terminal\lsd\colors.yaml') (Join-Path $env:APPDATA 'lsd\colors.yaml')

    # PowerShell runs profile scripts only with this policy (for you only)
    $policy = Get-ExecutionPolicy -Scope CurrentUser
    if ($policy -notin @('RemoteSigned', 'Unrestricted', 'Bypass')) {
        Save-Value 'executionpolicy' ([string]$policy)
        # Throws even on success when a narrower scope (this run's -ExecutionPolicy Bypass) overrides it
        try { Set-ExecutionPolicy RemoteSigned -Scope CurrentUser -Force } catch [System.Security.SecurityException] { }
        if ((Get-ExecutionPolicy -Scope CurrentUser) -ne 'RemoteSigned') { Fail 'could not let PowerShell run your profile (execution policy).' }
        Ok 'PowerShell may run your profile (RemoteSigned, for you only)'
    }

    # Grey suggestions as you type need PSReadLine 2.1 or newer (Windows PowerShell 5.1 has 2.0)
    if (-not (Get-Module -ListAvailable PSReadLine | Where-Object { $_.Version -ge [version]'2.1' })) {
        try {
            Install-PackageProvider -Name NuGet -MinimumVersion 2.8.5.201 -Scope CurrentUser -Force | Out-Null
            Install-Module PSReadLine -Scope CurrentUser -Force -SkipPublisherCheck -AllowClobber
            Ok 'PSReadLine updated (suggestions from your history as you type)'
        } catch { Warn "PSReadLine was not updated: $($_.Exception.Message)" }
    }

    # The profile block, in Windows PowerShell's and PowerShell 7's profiles
    $block = Read-Text (Join-Path $PSScriptRoot 'terminal\profile.ps1')
    $docs = [Environment]::GetFolderPath('MyDocuments')
    foreach ($p in @((Join-Path $docs 'WindowsPowerShell\Microsoft.PowerShell_profile.ps1'), (Join-Path $docs 'PowerShell\Microsoft.PowerShell_profile.ps1'))) {
        Add-ProfileBlock $p $block
    }
    Ok 'PowerShell: the prompt, suggestions, z jumps, ls with icons, fastfetch in new windows'

    # Windows Terminal: the macstyle colours (light and dark), the font, see-through, as default
    $wtDir = Join-Path $env:LOCALAPPDATA 'Microsoft\Windows Terminal\Fragments\macstyle'
    New-Item -ItemType Directory -Force -Path $wtDir | Out-Null
    $frag = Join-Path $wtDir 'macstyle.json'
    New-TerminalFragment (Join-Path $Repo 'terminal\macstyle.palette') | Set-Content -Path $frag -Encoding UTF8
    Add-Installed $wtDir
    # (from the Store, its Preview, and installed without the Store)
    $settings = @(Get-ChildItem -Path (Join-Path $env:LOCALAPPDATA 'Packages\Microsoft.WindowsTerminal*\LocalState\settings.json'),
        (Join-Path $env:LOCALAPPDATA 'Microsoft\Windows Terminal\settings.json') -ErrorAction SilentlyContinue)
    $set = 0
    foreach ($f in $settings) {
        $text = Read-Text $f.FullName
        $line = '"defaultProfile": "' + $TerminalProfileGuid + '"'
        if ($text -match '"defaultProfile"\s*:\s*"[^"]*"') { $new = $text -replace '"defaultProfile"\s*:\s*"[^"]*"', $line }
        else { $new = $text -replace '^\s*\{', ('{' + "`n    $line,") }
        if (-not $new.Contains($line)) { continue }   # not a settings file as Windows Terminal writes it
        Save-File $f.FullName
        [IO.File]::WriteAllText($f.FullName, $new, (New-Object Text.UTF8Encoding $false))
        $set++
    }
    if ($set) { Ok 'Windows Terminal: the macstyle profile opens by default' }
    else { Ok 'Windows Terminal: the macstyle profile is ready (choose it as default in its settings after the first start)' }
}

function Write-Finish {
    Step 'Done'
    Write-Host @"
    Sign out and back in once, so every app picks up the fonts and the cursor.

    After that:
      - The dock and top bar run from Seelen UI (its settings: right-click the top bar).
        Click the Windows logo at the top left to sleep, restart, shut down or lock.
        It, QuickLook, PowerToys and Auto Dark Mode start by themselves at every sign-in.
      - Icons: some apps and taskbar pins show the new icon only after signing in again.
      - Press Space on a file in File Explorer to preview it; Alt+Space to search.
      - Dark mode (Settings > Personalization > Colors, or Auto Dark Mode's tray icon)
        switches the wallpaper too.
      - Alt works like Cmd on a Mac: Alt+C copy, Alt+V paste, Alt+Z undo, Alt+S save,
        Alt+W close, Alt+Q quit (Ctrl works as before). Alt+Space searches.
      - The dock magnifies the icon under the pointer, like macOS.
      - Open Windows Terminal for the macstyle prompt.

    Undo everything:  .\windows\uninstall.ps1
    Log of this run:  notepad "$Log"
"@
}

# ---------------------------------------------------------------------------------------- main

New-Item -ItemType Directory -Force -Path $State | Out-Null
$Log = Join-Path $State ("install-{0:yyyyMMdd-HHmmss}.log" -f (Get-Date))
Start-Transcript -Path $Log -Append | Out-Null
try {
    Write-Host 'macstyle: a macOS-like Windows' -ForegroundColor Cyan
    Test-Preflight
    if (-not (Test-Path (Join-Path $Original 'date.txt'))) {
        New-Item -ItemType Directory -Force -Path $Original | Out-Null
        Get-Date -Format o | Set-Content (Join-Path $Original 'date.txt')
    }
    Install-Apps
    Start-AppsAtSignIn
    Install-Icons
    Install-MachineIcons
    Set-TopBarAndDock
    Install-Fonts
    Install-Cursor
    Install-Wallpapers
    Install-WindowButtons
    Set-Desktop
    Set-Finder
    Set-QuietSounds
    Set-LockScreen
    Set-MacKeyboard
    Set-PowerToysOnlySearch
    Install-Terminal
    Write-Finish
} catch {
    Write-Host ''
    Write-Host "Error: $($_.Exception.Message)" -ForegroundColor Red
    Write-Host 'Your desktop is half set up: run .\windows\install.ps1 again, or .\windows\uninstall.ps1 to go back.'
    Stop-Transcript | Out-Null
    exit 1
}
Stop-Transcript | Out-Null
