@echo off
rem Bench trees only (mkoem build --bench). Started at every logon by the Facts Run value in bench.inf. It writes what this system says about
rem itself to %SystemDrive%\FACTS.TXT, which tools/bootcheck reads off the kept disk and matches with a check file's [[fact]] tables.
rem Each part opens with a "==== NAME" line. The file is FACTS.NEW until the "==== end" line is written, so a reader never sees half of it, and
rem winmsd, which may be slow, comes after that: its report is evidence and no check waits on it for long.
cd /d %SystemRoot%
if exist %SystemDrive%\FACTS.TXT del %SystemDrive%\FACTS.TXT
if exist %SystemDrive%\FACTS.NEW del %SystemDrive%\FACTS.NEW
echo ==== ver>%SystemDrive%\FACTS.NEW
ver>>%SystemDrive%\FACTS.NEW
echo ==== set>>%SystemDrive%\FACTS.NEW
set>>%SystemDrive%\FACTS.NEW
echo ==== ipconfig>>%SystemDrive%\FACTS.NEW
ipconfig /all>>%SystemDrive%\FACTS.NEW 2>&1
echo ==== net-start>>%SystemDrive%\FACTS.NEW
net start>>%SystemDrive%\FACTS.NEW 2>&1
rem the registry parts, as regedit /e writes them: the hardware tree (the identifier, every processor), the build and kernel type, and every
rem service and driver with its Start, Type and Group, the names HALs register their resources under, and the video devices that started (DEVICEMAP\VIDEO: which miniport is Video0). regedit is a Windows program, so start /wait.
echo ==== registry>>%SystemDrive%\FACTS.NEW
start "facts" /wait regedit /e %SystemRoot%\FACTS1.REG "HKEY_LOCAL_MACHINE\HARDWARE\DESCRIPTION\System"
if exist %SystemRoot%\FACTS1.REG type %SystemRoot%\FACTS1.REG>>%SystemDrive%\FACTS.NEW
start "facts" /wait regedit /e %SystemRoot%\FACTS2.REG "HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion"
if exist %SystemRoot%\FACTS2.REG type %SystemRoot%\FACTS2.REG>>%SystemDrive%\FACTS.NEW
start "facts" /wait regedit /e %SystemRoot%\FACTS3.REG "HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services"
if exist %SystemRoot%\FACTS3.REG type %SystemRoot%\FACTS3.REG>>%SystemDrive%\FACTS.NEW
start "facts" /wait regedit /e %SystemRoot%\FACTS4.REG "HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Control\Session Manager\Environment"
if exist %SystemRoot%\FACTS4.REG type %SystemRoot%\FACTS4.REG>>%SystemDrive%\FACTS.NEW
start "facts" /wait regedit /e %SystemRoot%\FACTS5.REG "HKEY_LOCAL_MACHINE\HARDWARE\RESOURCEMAP\Hardware Abstraction Layer"
if exist %SystemRoot%\FACTS5.REG type %SystemRoot%\FACTS5.REG>>%SystemDrive%\FACTS.NEW
start "facts" /wait regedit /e %SystemRoot%\FACTS6.REG "HKEY_LOCAL_MACHINE\HARDWARE\DEVICEMAP\VIDEO"
if exist %SystemRoot%\FACTS6.REG type %SystemRoot%\FACTS6.REG>>%SystemDrive%\FACTS.NEW
del %SystemRoot%\FACTS?.REG
echo ==== end>>%SystemDrive%\FACTS.NEW
ren %SystemDrive%\FACTS.NEW FACTS.TXT
start "facts" /wait winmsd /a /f
echo ==== winmsd>>%SystemDrive%\FACTS.TXT
if exist %SystemRoot%\%COMPUTERNAME%.TXT type %SystemRoot%\%COMPUTERNAME%.TXT>>%SystemDrive%\FACTS.TXT
echo ==== winmsd-end>>%SystemDrive%\FACTS.TXT
