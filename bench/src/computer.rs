//! What the measurements were made on. Asked once, before anything is measured.

use std::process::{Command, Stdio};

/// Prints a line `name<tab>value` for each fact. Nothing in it is about the user.
const SCRIPT: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
function Say($name, $value) { if ($value) { "$name`t$value" } }
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
Say 'Processor' "$($cpu.Name.Trim()) ($($cpu.NumberOfCores) cores, $($cpu.NumberOfLogicalProcessors) threads)"
$memory = Get-CimInstance Win32_PhysicalMemory
Say 'Memory' "$([math]::Round(($memory | Measure-Object Capacity -Sum).Sum / 1GB)) GB at $($memory[0].ConfiguredClockSpeed) MT/s"
Get-CimInstance Win32_VideoController | Where-Object { $_.CurrentHorizontalResolution } | ForEach-Object {
  Say 'Graphics card' $_.Name
  $driver = $_.DriverVersion
  if ($_.Name -match 'NVIDIA') { $digits = $driver.Replace('.', ''); $digits = $digits.Substring($digits.Length - 5); $driver = "$($digits.Substring(0, 3)).$($digits.Substring(3))" }
  Say 'Graphics driver' $driver
  Say 'Monitor' "$($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution) at $($_.CurrentRefreshRate) Hz"
}
$windows = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Say 'Windows' "$((Get-CimInstance Win32_OperatingSystem).Caption -replace 'Microsoft ', '') $($windows.DisplayVersion), build $($windows.CurrentBuild).$($windows.UBR)"
$plan = powercfg /getactivescheme
Say 'Power plan' $(switch -Regex ($plan) {
  '8c5e7fda' { 'High performance' } '381b4222' { 'Balanced' } 'a1841308' { 'Power saver' } 'e9a42b02' { 'Ultimate performance' }
  default { 'custom' }
})
$scheduling = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers').HwSchMode
Say 'Hardware-accelerated GPU scheduling' $(if ($scheduling -eq 2) { 'on' } else { 'off' })
$mode = (Get-ItemProperty 'HKCU:\Software\Microsoft\GameBar').AutoGameModeEnabled
Say 'Game Mode' $(if ($mode -eq 0) { 'off' } else { 'on' })
if ((Get-CimInstance Win32_Battery | Select-Object -First 1).BatteryStatus -eq 1) { Say 'Power' 'battery' }
"#;

pub fn describe() -> Vec<(String, String)> {
    let output = Command::new("powershell")
        .args(["-NoProfile", "-Command", SCRIPT])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let text = output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    let line = |line: &str| {
        let (name, value) = line.trim_end().split_once('\t')?;
        Some((name.to_owned(), value.trim().to_owned()))
    };
    text.unwrap_or_default().lines().filter_map(line).collect()
}
