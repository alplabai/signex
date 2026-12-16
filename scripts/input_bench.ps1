# The input bench on Windows, every scenario in one go (#3946).
#
# Usage, from the repository root in PowerShell:
#
#   .\scripts\input_bench.ps1 -Board <a .snxpcb> -LargeBoard <a larger .snxpcb>
#
# Without -Board the board scenarios are left out, and without -LargeBoard
# the larger board's. The script names no board of its own.
#
# It builds a release `signex.exe` with the bench into a folder of its own,
# `target\input-bench`, so a `signex.exe` of yours is left as it is. The
# first run is a full release build into that fresh folder: several GB and
# some minutes. Then it plays each scenario in turn and writes its table and
# CSV into one folder, `input-bench-<date>`, with a summary of all tables.
# The bench moves the real mouse: close other programs, plug the laptop in,
# and do not touch the mouse or the keyboard until it says it is done (about
# 12 minutes). Moving the mouse stops the scenario that is running; the next
# one starts anyway.
#
# docs/PERFORMANCE.md, "From the mouse to the screen", explains the rows.

param(
    # Where the tables go; a new folder named for the date by default.
    [string]$Out = "",
    # A board for the board scenarios, and a larger one; none by default.
    [string]$Board = "",
    [string]$LargeBoard = ""
)

$ErrorActionPreference = "Stop"
$Root = (Resolve-Path "$PSScriptRoot\..").Path
Set-Location $Root

# Always this build: one without the bench refuses its variables.
$TargetDir = Join-Path $Root "target\input-bench"
Write-Host "Building a release signex.exe with the input bench..."
cargo build --release -p signex-app --features input-bench --target-dir $TargetDir
if ($LASTEXITCODE -ne 0) { throw "the build failed" }
$Exe = Join-Path $TargetDir "release\signex.exe"
if ($Out -eq "") {
    $Out = Join-Path $Root ("input-bench-" + (Get-Date -Format "yyyy-MM-dd-HHmm"))
}
New-Item -ItemType Directory -Force -Path $Out | Out-Null

$Footprint = "assets\stock-library\footprints\01a229f1-29e1-718d-b3fd-98f731149fe4.snxfpt"
$Symbol = "assets\stock-library\symbols\Q_NMOS.snxsym"
$Library = "docs\fixtures\library-format\library\Conformance.snxlib"

# Name, document, and the bench's other switches.
$Scenarios = @(
    @{ Name = "sheet"; Document = "sample"; Extra = @{} },
    @{ Name = "board"; Document = $Board; Extra = @{} },
    @{ Name = "board-large"; Document = $LargeBoard; Extra = @{} },
    @{ Name = "sheet-and-board-tabs"; Document = "sample"; Extra = @{ SIGNEX_BENCH_ALSO = $Board } },
    @{ Name = "sheet-edge-pan-off"; Document = "sample"; Extra = @{ SIGNEX_BENCH_EDGE_PAN = "off" } },
    @{ Name = "sheet-selected"; Document = "sample"; Extra = @{ SIGNEX_BENCH_SELECTED = "1" } },
    @{ Name = "board-selected"; Document = $Board; Extra = @{ SIGNEX_BENCH_SELECTED = "1" } },
    @{ Name = "footprint"; Document = $Footprint; Extra = @{} },
    @{ Name = "symbol"; Document = $Symbol; Extra = @{} },
    @{ Name = "library"; Document = $Library; Extra = @{} },
    @{ Name = "board-3d"; Document = $Board; Extra = @{ SIGNEX_BENCH_VIEW = "3d" } }
)

# A scenario whose board was not given is left out.
$Scenarios = @($Scenarios | Where-Object {
    $_.Document -ne "" -and -not ($_.Extra.Values -contains "")
})

$Summary = Join-Path $Out "summary.txt"
"Input bench, $(Get-Date -Format 's')" | Set-Content $Summary
$Failed = @()
foreach ($Scenario in $Scenarios) {
    $Name = $Scenario.Name
    $Table = Join-Path $Out "$Name.txt"
    Write-Host "== $Name"
    $env:SIGNEX_BENCH_INPUT = $Scenario.Document
    $env:SIGNEX_BENCH_OUT = $Table
    foreach ($Key in $Scenario.Extra.Keys) {
        Set-Item -Path "Env:$Key" -Value $Scenario.Extra[$Key]
    }
    $Process = Start-Process -FilePath $Exe -Wait -NoNewWindow -PassThru `
        -RedirectStandardError (Join-Path $Out "$Name.log")
    Remove-Item Env:SIGNEX_BENCH_INPUT, Env:SIGNEX_BENCH_OUT
    foreach ($Key in $Scenario.Extra.Keys) {
        Remove-Item -Path "Env:$Key"
    }
    Add-Content $Summary ""
    Add-Content $Summary "== $Name"
    if ($Process.ExitCode -eq 0 -and (Test-Path $Table)) {
        Get-Content $Table | Add-Content $Summary
    } else {
        $Failed += $Name
        Add-Content $Summary "no table (exit $($Process.ExitCode)); see $Name.log"
    }
}

Write-Host ""
Write-Host "Done. The tables are in $Out; summary.txt holds them all."
if ($Failed.Count -gt 0) {
    Write-Host "No table for: $($Failed -join ', ')"
    exit 1
}
