# Records what each Control Center feature changes on this laptop.
#
# It only READS: EC bytes through the vendor's driver, the OemMagicVariable
# firmware variable, and the vendor's registry key. You change things in the
# Control Center; this notes the difference. Double-click run.cmd to start.
#
#   recorder.ps1 -SelfTest   checks the program itself, touching no hardware
param([switch]$SelfTest, [int]$DelayMs = 20)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'lib.ps1')

# EC address ranges worth watching (from the vendor's ECSpec register list).
$EcRanges = @(@(0x0400, 0x04FF), @(0x0700, 0x07FF), @(0x0D00, 0x0D4F), @(0x0F00, 0x0F5F))
# Factory power defaults at 0x0730, seen in this laptop's EC dump. If the
# driver returns anything else, we are not reading what we think we are.
$CheckAddress = 0x0730
$CheckValues = @(0x4B, 0x55, 0x64, 0x01, 0x2D, 0x2D, 0x64)
$VariableName = 'OemMagicVariable'
$VariableGuid = '{9f33f85c-13ca-4fd1-9c4a-96217722c593}'
$RegistryRoot = 'HKLM:\SOFTWARE\OEM\GamingCenter2'

function Add-Native {
    Add-Type -TypeDefinition (Get-Content -Raw (Join-Path $PSScriptRoot 'native.cs'))
}

function Read-Ec($Device, $Address) {
    $value = [CcNative]::ReadEcByte($Device, $Address)
    # Gentle on purpose: hammering the EC can make it shut the laptop down.
    Start-Sleep -Milliseconds $DelayMs
    return $value
}

function Get-EcSnapshot($Device) {
    $map = @{}
    foreach ($range in $EcRanges) {
        for ($address = $range[0]; $address -le $range[1]; $address++) {
            $map['0x{0:X4}' -f $address] = '{0:X2}' -f (Read-Ec $Device $address)
        }
    }
    return $map
}

function Get-FirmwareSnapshot {
    $map = @{}
    $data = [CcNative]::ReadFirmwareVariable($VariableName, $VariableGuid)
    for ($offset = 0; $offset -lt $data.Length; $offset++) {
        $map['offset 0x{0:X2}' -f $offset] = '{0:X2}' -f $data[$offset]
    }
    return $map
}

function Get-RegistrySnapshot {
    $map = @{}
    if (-not (Test-Path $RegistryRoot)) { return $map }
    $keys = @(Get-Item $RegistryRoot) + @(Get-ChildItem $RegistryRoot -Recurse)
    foreach ($key in $keys) {
        foreach ($name in $key.GetValueNames()) {
            $map["$($key.Name)\$name"] = @($key.GetValue($name)) -join ','
        }
    }
    return $map
}

function Get-Snapshot($Device) {
    return @{
        Ec       = Get-EcSnapshot $Device
        Firmware = Get-FirmwareSnapshot
        Registry = Get-RegistrySnapshot
    }
}

function Save-Snapshot($Snapshot, $Path) {
    $lines = foreach ($part in 'Ec', 'Firmware', 'Registry') {
        foreach ($name in ($Snapshot[$part].Keys | Sort-Object)) {
            "$part`t$name`t$($Snapshot[$part][$name])"
        }
    }
    Set-Content -Path $Path -Value $lines -Encoding UTF8
}

function Invoke-SelfTest {
    $changes = @(Compare-Maps @{ a = '01'; b = '02' } @{ a = '01'; b = '03'; c = '04' })
    $found = ($changes | ForEach-Object { "$($_.Name)=$($_.Old)>$($_.New)" }) -join ' '
    if ($found -cne 'b=02>03 c=(absent)>04') { throw "comparison is wrong: $found" }
    Add-Native
    Write-Host 'PASS: comparison works and the Windows calls compile.'
}

function Test-ReadPath($Device) {
    for ($i = 0; $i -lt $CheckValues.Count; $i++) {
        $value = Read-Ec $Device ($CheckAddress + $i)
        if ($value -ne $CheckValues[$i]) {
            throw ('EC 0x{0:X4} reads 0x{1:X2}, expected 0x{2:X2}. Stopping.' -f
                ($CheckAddress + $i), $value, $CheckValues[$i])
        }
    }
}

function Invoke-Recording {
    Add-Native
    $device = [CcNative]::OpenDriver()
    Test-ReadPath $device
    $folder = Join-Path $PSScriptRoot ('recording-{0:yyyyMMdd-HHmmss}' -f (Get-Date))
    New-Item -ItemType Directory -Path $folder | Out-Null
    $log = Join-Path $folder 'changes.txt'

    Write-Host 'Read check passed. Measuring what changes by itself; touch nothing...'
    $first = Get-Snapshot $device
    Start-Sleep -Seconds 5
    $second = Get-Snapshot $device
    Save-Snapshot $second (Join-Path $folder 'step-00.txt')
    $noisy = @{}
    foreach ($change in Compare-Maps $first.Ec $second.Ec) { $noisy[$change.Name] = $true }

    for ($step = 1; ; $step++) {
        $title = Read-Host "`nStep $step - what will you change? (empty = finish)"
        if (-not $title) { break }
        $before = Get-Snapshot $device
        Read-Host 'Change it in Control Center now, wait 5 seconds, then press Enter' | Out-Null
        $after = Get-Snapshot $device
        $report = @("Step $step - $title")
        $report += Format-Changes 'EC' $before.Ec $after.Ec $noisy
        $report += Format-Changes 'Firmware' $before.Firmware $after.Firmware @{}
        $report += Format-Changes 'Registry' $before.Registry $after.Registry @{}
        Add-Content -Path $log -Value $report -Encoding UTF8
        $report | Write-Host
        Save-Snapshot $after (Join-Path $folder ('step-{0:D2}.txt' -f $step))
    }
    Write-Host "Saved in $folder - bring that folder back to Linux."
}

try {
    if ($SelfTest) { Invoke-SelfTest } else { Invoke-Recording }
}
catch {
    Write-Host "ERROR: $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
