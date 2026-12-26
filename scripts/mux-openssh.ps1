# Windows' own ssh.exe, scp.exe and sftp.exe, and git, through a mux of podssh
# (GitHub #459), in a home of its own that it removes at the end. The far side
# is a host with a POSIX shell. Your ~/.ssh/config is neither read nor changed
# by the stock programs: they get the block of `podssh mux ssh-config` alone.
#
#   powershell -ExecutionPolicy Bypass -File scripts\mux-openssh.ps1 `
#     -Podssh C:\path\podssh.exe -Target user@host -Start '--direct','-p','2222'
#
# -Start holds the connection flags of `podssh mux start`. A far side that is a
# Windows with a POSIX shell needs -FarDir C:/a/new/folder, a name that its shell
# and its sftp-server read alike, and -Mirror COMMAND, a command that gives back
# its input, as the `cat` of Git for Windows reads the pipe of a Windows sshd
# wrong. One line for each
# check, ok or FAILED; the exit code is the number of checks that failed.
param(
    [Parameter(Mandatory)] [string] $Podssh,
    [Parameter(Mandatory)] [string] $Target,
    [string[]] $Start = @(),
    [string] $OpenSsh = "$env:SystemRoot\System32\OpenSSH",
    [string] $FarDir = '',
    [string] $Mirror = 'cat'
)
$ErrorActionPreference = 'Continue'
$failed = 0
# A space in the path, as many a home has.
$dir = Join-Path ([IO.Path]::GetTempPath()) ("podssh mux " + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory $dir | Out-Null
$muxHome = Join-Path $dir 'home'
$config = Join-Path $dir 'ssh_config'
$ssh = Join-Path $OpenSsh 'ssh.exe'
$far = if ($FarDir) { $FarDir } else { '/tmp/podssh-mux-' + [Guid]::NewGuid().ToString('N').Substring(0, 8) }

function Test-Case([string] $Name, [bool] $Good, [string] $Seen) {
    if ($Good) { Write-Output "ok      $Name" } else { $script:failed++; Write-Output "FAILED  $Name  $Seen" }
}
# A program of OpenSSH with its streams in files, and what it wrote on stdout; its exit code is in
# $code. With a pipe as stdout, as PowerShell gives it for `$x = & ssh`, `>` and `|`, Windows' own ssh
# can stand still at its end, also with no podssh on the way (seen with 9.5p2 and 10.4p1).
$git = Get-Command git -ErrorAction SilentlyContinue
$empty = Join-Path $dir 'empty'
[IO.File]::WriteAllText($empty, '')
function Start-Native([string] $Program, [string[]] $Words, [string] $Out, [string] $In = $empty) {
    $line = ($Words | ForEach-Object { if ($_ -match '[\s;"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } }) -join ' '
    $one = Start-Process -FilePath $Program -ArgumentList $line -PassThru -NoNewWindow -RedirectStandardInput $In `
        -RedirectStandardOutput $Out -RedirectStandardError "$Out.err"
    # PowerShell gives the exit code only of a process whose handle it has read.
    $null = $one.Handle
    $one
}
function Wait-Native($One) {
    if ($One.WaitForExit(60000)) { $script:code = $One.ExitCode } else {
        # With what it started: git leaves its ssh.
        $null = taskkill /T /F /PID $One.Id 2>&1
        $script:code = 'none within 60 s'
    }
}
function Invoke-Native([string] $Program, [string[]] $Words) {
    $out = Join-Path $dir 'native.out'
    Wait-Native (Start-Native $Program $Words $out)
    Get-Content $out
}
function Invoke-Ssh([string[]] $Words) { Invoke-Native $ssh (@('-F', $config) + $Words) }
function Get-Sum([string] $Path) { (Get-FileHash -Algorithm SHA256 $Path).Hash }

try {
    & $Podssh mux start --home $muxHome @Start $Target
    Test-Case 'mux start' ($LASTEXITCODE -eq 0) "exit $LASTEXITCODE"
    if ($failed) { exit $failed }
    # No byte-order mark: ssh.exe would read it as a part of the first word.
    $block = & $Podssh mux ssh-config --home $muxHome $Target box1
    [IO.File]::WriteAllLines($config, [string[]] $block)
    Write-Output "        $(& $ssh -V 2>&1)"

    foreach ($want in 0, 7, 255) {
        $out = Invoke-Ssh box1, "echo out; exit $want"
        Test-Case "ssh, exit code $want" (($code -eq $want) -and ("$out" -eq 'out')) "exit $code, $out"
    }
    $out = Invoke-Ssh '-tt', box1, 'tty'
    Test-Case 'ssh -tt, a terminal' ("$out" -match '/dev/') "$out"
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $good = 0
    foreach ($n in 1..20) { $null = Invoke-Ssh '-n', box1, 'cat'; if ($code -eq 0) { $good++ } }
    Test-Case 'ssh -n HOST cat, 20 times' ($good -eq 20) "$good right"
    Write-Output ("        {0:n0} ms each" -f ($clock.Elapsed.TotalMilliseconds / 20))

    # Each one a program of its own, all of them at one moment.
    $many = foreach ($n in 1..40) {
        $out = Join-Path $dir "out$n"
        [pscustomobject]@{ Out = $out; Want = "n$n"
            Process = Start-Native $ssh @('-F', $config, '-n', 'box1', "echo n$n") $out }
    }
    $right = 0
    foreach ($one in $many) {
        Wait-Native $one.Process
        if ($code -eq 0 -and "$(Get-Content $one.Out)" -eq $one.Want) { $right++ }
    }
    Test-Case 'ssh, 40 at once' ($right -eq 40) "$right right"

    # Every byte value, also those that a text mode would change.
    $near = Join-Path $dir 'near.bin'
    $bytes = New-Object byte[] (5MB)
    (New-Object Random 1).NextBytes($bytes)
    [IO.File]::WriteAllBytes($near, $bytes)
    $back = Join-Path $dir 'back.bin'
    # Against a sshd of Windows, Windows' own ssh stands still here too, with podssh or without; Git's does not.
    $both = $ssh
    $up = if ($FarDir -and $git) { Split-Path $git.Source }
    while ($up) {
        $gits = Join-Path $up 'usr\bin\ssh.exe'
        if (Test-Path $gits) { $both = $gits; break }
        $up = Split-Path $up
    }
    Wait-Native (Start-Native $both @('-F', $config, 'box1', $Mirror) $back $near)
    Test-Case "5 MB each way at once, $both" ((Get-Sum $near) -eq (Get-Sum $back)) "exit $code"

    $null = Invoke-Ssh box1, "mkdir -p $far"
    $null = Invoke-Native (Join-Path $OpenSsh 'scp.exe') '-q', '-F', $config, $near, "box1:$far/one"
    $null = Invoke-Native (Join-Path $OpenSsh 'scp.exe') '-q', '-F', $config, "box1:$far/one", (Join-Path $dir 'two.bin')
    Test-Case 'scp.exe, there and back' ((Get-Sum $near) -eq (Get-Sum (Join-Path $dir 'two.bin'))) "exit $code"
    $batch = Join-Path $dir 'batch'
    $three = (Join-Path $dir 'three.bin') -replace '\\', '/'
    [IO.File]::WriteAllText($batch, "get $far/one `"$three`"`n")
    $null = Invoke-Native (Join-Path $OpenSsh 'sftp.exe') '-q', '-F', $config, '-b', $batch, 'box1'
    Test-Case 'sftp.exe -b' ((Get-Sum $near) -eq (Get-Sum $three)) "exit $code"

    if ($git) {
        $work = Join-Path $dir 'work'
        $null = Invoke-Ssh box1, "git init -q --bare $far/far.git"
        git init -q $work
        Copy-Item $near (Join-Path $work 'file')
        git -C $work add file
        git -C $work -c user.name=test -c user.email=test@example.org commit -q -m one
        # Git takes its own ssh where nobody names another, and that one starts a sh for ProxyCommand.
        $programs = @(@{ Name = "Git's own ssh"; Path = 'ssh' })
        # Against a sshd of Windows this one stands still under git, which gives it pipes, with podssh or without.
        if (-not $FarDir) { $programs += @{ Name = 'ssh.exe of Windows'; Path = "`"$($ssh -replace '\\', '/')`"" } }
        foreach ($which in $programs) {
            $env:GIT_SSH_COMMAND = "$($which.Path) -F `"$($config -replace '\\', '/')`""
            $branch = "b$($which.Name.Length)"
            Wait-Native (Start-Native $git.Source @('-C', $work, 'push', '-q', "box1:$far/far.git", "HEAD:refs/heads/$branch") (Join-Path $dir 'git.out'))
            $pushed = $code
            $size = Invoke-Ssh box1, "git --git-dir $far/far.git cat-file -s ${branch}:file"
            Test-Case "git push, $($which.Name)" ("$size" -eq '5242880') "exit $pushed, $size"
        }
        Remove-Item Env:GIT_SSH_COMMAND
    }
} finally {
    if (Test-Path $config) { $null = Invoke-Ssh box1, "rm -rf $far" }
    & $Podssh mux stop --home $muxHome $Target
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $dir
    Write-Output "$failed failed"
}
exit $failed
