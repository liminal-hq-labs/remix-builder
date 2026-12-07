# Start QEMU with the engine's options and no disk, talk to its monitor over an AF_UNIX socket from .NET, and print one JSON line. Python on
# Windows has no AF_UNIX sockets, so the survey uses this where scripts/tool-survey-helper.py cannot. Probe code only, not engine code.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Usage: pwsh -NoProfile -File tool-survey-monitor.ps1 QEMU FOLDER KIND ACCEL   (KIND is unix or chardev)
param([string]$Qemu, [string]$Folder, [string]$Kind, [string]$Accel)

$ErrorActionPreference = 'Continue'
$socketPath = Join-Path $Folder 'm.sock'
$result = [ordered]@{ kind = $Kind; accel = $Accel; dotnet = [Environment]::Version.ToString() }
$arguments = @('-accel', $Accel, '-machine', 'pc', '-cpu', 'pentium3,vendor=GenuineIntel', '-m', '64', '-vga', 'std', '-nic', 'none', '-display', 'none')
if ($Kind -eq 'chardev') {
	$arguments += @('-chardev', "socket,id=mon0,path=$socketPath,server=on,wait=off", '-mon', 'chardev=mon0,mode=readline')
} else {
	$arguments += @('-monitor', "unix:$socketPath,server,nowait")
}
$arguments += @('-pidfile', "$Folder/q.pid", '-D', "$Folder/q.log", '-serial', "file:$Folder/serial.txt", '-no-reboot')

function Read-Monitor([System.Net.Sockets.Socket]$Socket, [string]$Command, [int]$Seconds) {
	if ($Command) { $Socket.Send([Text.Encoding]::ASCII.GetBytes("$Command`n")) | Out-Null }
	$text = ''
	$buffer = New-Object byte[] 4096
	$end = (Get-Date).AddSeconds($Seconds)
	$Socket.ReceiveTimeout = 500
	while ((Get-Date) -lt $end) {
		try { $count = $Socket.Receive($buffer) } catch { if ($text.TrimEnd().EndsWith('(qemu)')) { break } else { continue } }
		if ($count -le 0) { break }
		$text += [Text.Encoding]::ASCII.GetString($buffer, 0, $count)
		if ($Command -and $text.TrimEnd().EndsWith('(qemu)')) { break }
	}
	return ($text -replace "\x1b\[[0-9;]*[A-Za-z]", '')
}

$started = Get-Date
$process = Start-Process -FilePath $Qemu -ArgumentList $arguments -PassThru -NoNewWindow -RedirectStandardOutput "$Folder/out.txt" -RedirectStandardError "$Folder/err.txt"
while (((Get-Date) - $started).TotalSeconds -lt 15 -and -not $process.HasExited -and -not (Test-Path $socketPath)) { Start-Sleep -Milliseconds 100 }
$result.exists_after = if (Test-Path $socketPath) { [math]::Round(((Get-Date) - $started).TotalSeconds, 2) } else { $null }
$result.running = -not $process.HasExited
if ($result.running) {
	$socket = $null
	for ($try = 0; $try -lt 50 -and -not $socket; $try++) {
		try {
			$candidate = New-Object System.Net.Sockets.Socket([System.Net.Sockets.AddressFamily]::Unix, [System.Net.Sockets.SocketType]::Stream, [System.Net.Sockets.ProtocolType]::Unspecified)
			$candidate.Connect([System.Net.Sockets.UnixDomainSocketEndPoint]::new($socketPath))
			$socket = $candidate
			$result.Remove('connect_error')
		} catch {
			$result.connect_error = $_.Exception.GetType().Name + ': ' + $_.Exception.Message
			Start-Sleep -Milliseconds 200
		}
	}
	if ($socket) {
		Read-Monitor $socket $null 2 | Out-Null
		$version = Read-Monitor $socket 'info version' 5
		$result.version = if ($version -match '\d+\.\d+\.\d+\S*') { $Matches[0] } else { $version.Trim() }
		$status = Read-Monitor $socket 'info status' 5
		$result.status = if ($status -match 'VM status: \w+') { $Matches[0] } else { $status.Trim() }
		Read-Monitor $socket 'quit' 3 | Out-Null
		$socket.Close()
	}
}
if (-not $process.WaitForExit(10000)) { Stop-Process -Id $process.Id -Force; $result.killed = $true }
$result.exit = $process.ExitCode
$result.output = ((Get-Content "$Folder/out.txt", "$Folder/err.txt" -Raw -ErrorAction SilentlyContinue) -join ' ').Trim()
$result | ConvertTo-Json -Compress
