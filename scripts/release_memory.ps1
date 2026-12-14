# SPDX-License-Identifier: FSL-1.1-ALv2
#
# More memory for the release build on a GitHub runner with Windows; see
# release_memory.sh. The settings of Windows for page files need a restart,
# which a runner cannot do, so this asks the system itself for one.
# When it fails, release.yml goes on for a tag, with a warning; a dry run
# stops.
#
#   release_memory.ps1         add a page file, or stop when no disk has room
#                              for it next to the build
#   release_memory.ps1 -Show   only say what the machine has and used
param([switch]$Show)
$ErrorActionPreference = 'Stop'

$pageFile = 16GB
# The build was measured at 4.0 GB, on Linux; the rest is room to spare.
$build = 10GB
# The toolchain and Cargo's downloads, in the user's folder.
$downloads = 5GB

function Get-Limit { (Get-CimInstance Win32_OperatingSystem).TotalVirtualMemorySize * 1KB }

# Only a report, which never fails the build.
function Show-Machine {
  try {
    $os = Get-CimInstance Win32_OperatingSystem
    Write-Host "processors: $env:NUMBER_OF_PROCESSORS"
    Write-Host ('memory: {0:N1} GB, with page files {1:N1} GB' -f ($os.TotalVisibleMemorySize / 1MB), ($os.TotalVirtualMemorySize / 1MB))
    foreach ($file in Get-CimInstance Win32_PageFileUsage) {
      Write-Host "page file $($file.Name): $($file.AllocatedBaseSize) MB, at most $($file.PeakUsage) MB used"
    }
    foreach ($disk in Get-CimInstance Win32_LogicalDisk -Filter 'DriveType = 3') {
      Write-Host ('disk {0} {1:N1} GB free' -f $disk.DeviceID, ($disk.FreeSpace / 1GB))
    }
  } catch {
    Write-Host "no report: $_"
  }
}

Show-Machine
if ($Show) { return }
# Not on a person's computer.
if ($env:GITHUB_ACTIONS -ne 'true') {
  throw "release_memory.ps1 adds a page file of $($pageFile / 1GB) GB: on a GitHub runner only"
}

# What the disks have to keep free; both may be on one.
$buildDisk = (Get-Location).Drive.Name + ':'
$userDisk = Split-Path -Qualifier $env:USERPROFILE
$disks = Get-CimInstance Win32_LogicalDisk -Filter 'DriveType = 3' | ForEach-Object {
  $room = [long]$_.FreeSpace
  if ($_.DeviceID -eq $buildDisk) { $room -= $build }
  if ($_.DeviceID -eq $userDisk) { $room -= $downloads }
  [pscustomobject]@{ Name = $_.DeviceID; Room = $room }
}
$best = $disks | Sort-Object Room -Descending | Select-Object -First 1
$full = @($disks | Where-Object { $_.Room -lt 0 -and $_.Name -in $buildDisk, $userDisk })
if ($best.Room -le $pageFile -or $full.Count -gt 0) {
  Write-Host "::error::the runner has no room for a page file of $($pageFile / 1GB) GB, $($build / 1GB) GB for the build and $($downloads / 1GB) GB for the downloads"
  exit 1
}

Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public static class PageFile {
    [StructLayout(LayoutKind.Sequential)]
    struct UnicodeString {
        public ushort Length;
        public ushort MaximumLength;
        public IntPtr Buffer;
    }

    [DllImport("ntdll.dll")]
    static extern int RtlAdjustPrivilege(int privilege,
        [MarshalAs(UnmanagedType.U1)] bool enable,
        [MarshalAs(UnmanagedType.U1)] bool thread,
        [MarshalAs(UnmanagedType.U1)] out bool before);

    [DllImport("ntdll.dll")]
    static extern int NtCreatePagingFile(ref UnicodeString name,
        ref long smallest, ref long largest, uint priority);

    const int CreatePageFilePrivilege = 15;

    public static void Create(string path, long size) {
        bool before;
        Check("the right to create a page file",
            RtlAdjustPrivilege(CreatePageFilePrivilege, true, false, out before));
        string full = @"\??\" + path;
        UnicodeString name;
        name.Length = (ushort)(full.Length * 2);
        name.MaximumLength = (ushort)(full.Length * 2 + 2);
        name.Buffer = Marshal.StringToHGlobalUni(full);
        Check("the page file", NtCreatePagingFile(ref name, ref size, ref size, 0));
    }

    static void Check(string what, int status) {
        if (status != 0)
            throw new Win32Exception("Windows refused " + what + ": 0x" + status.ToString("X8"));
    }
}
'@

$before = Get-Limit
[PageFile]::Create("$($best.Name)\signex-build.sys", $pageFile)
Show-Machine
if ((Get-Limit) - $before -lt 0.9 * $pageFile) {
  Write-Host '::error::the page file was created, but Windows does not count it'
  exit 1
}
