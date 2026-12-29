# FinStruct 4.1.1 for Windows

1. Download **FinStruct-4.1.1-x64.zip** (open it above, then choose Download raw file) and unzip it. It holds the installer, the user guide, the test report and a folder of test files.
2. Open **FinStruct-4.1.1-setup-x64.exe**. The program is not signed, so Windows may show "Windows protected your PC". Choose More info, then Run anyway.
3. Open **FinStruct 4.1** from the desktop.

It needs 64-bit Windows 10 or 11 and no administrator rights. It goes over versions 4.0 and 4.1 and keeps their data. It stands beside version 3 and does not change its program or data. The first screen can bring in a copy of the version 3 data.

To check a download, run `Get-FileHash` with its name in PowerShell. It must show:

    3f168c85b7266df0b4fdd73cadb8a98d4553ecd7273723192f539d61e5529fde  FinStruct-4.1.1-setup-x64.exe
    b37ae3d19c72c18d768471d445bb85e0bf09576a08a4c5e2cc7b03ff5e654b9c  FinStruct-4.1.1-x64.zip

Built from commit 4fdcce87c3eca8681b8d43c58b490c6c2ad1e782
