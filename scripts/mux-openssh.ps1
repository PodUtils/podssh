# Windows' own ssh.exe, scp.exe and sftp.exe, and git, through a mux of podssh
# (GitHub #459), in a home of its own that it removes at the end. The far side
# is a host with a POSIX shell. Your ~/.ssh/config is neither read nor changed
# by the stock programs: they get the block of `podssh mux ssh-config` alone.
#
#   powershell -ExecutionPolicy Bypass -File scripts\mux-openssh.ps1 `
#     -Podssh C:\path\podssh.exe -Target user@host -Start '--direct','-p','2222'
#
# -Start holds the connection flags of `podssh mux start`. One line for each
# check, ok or FAILED; the exit code is the number of checks that failed.
param(
    [Parameter(Mandatory)] [string] $Podssh,
    [Parameter(Mandatory)] [string] $Target,
    [string[]] $Start = @(),
    [string] $OpenSsh = "$env:SystemRoot\System32\OpenSSH"
)
$ErrorActionPreference = 'Continue'
$failed = 0
# A space in the path, as many a home has.
$dir = Join-Path ([IO.Path]::GetTempPath()) ("podssh mux " + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory $dir | Out-Null
$muxHome = Join-Path $dir 'home'
$config = Join-Path $dir 'ssh_config'
$ssh = Join-Path $OpenSsh 'ssh.exe'
$far = '/tmp/podssh-mux-' + [Guid]::NewGuid().ToString('N').Substring(0, 8)

function Test-Case([string] $Name, [bool] $Good, [string] $Seen) {
    if ($Good) { Write-Output "ok      $Name" } else { $script:failed++; Write-Output "FAILED  $Name  $Seen" }
}
function Get-Sum([string] $Path) { (Get-FileHash -Algorithm SHA256 $Path).Hash }

try {
    & $Podssh mux start --home $muxHome @Start $Target
    Test-Case 'mux start' ($LASTEXITCODE -eq 0) "exit $LASTEXITCODE"
    if ($failed) { exit $failed }
    # No byte-order mark: ssh.exe would read it as a part of the first word.
    $block = & $Podssh mux ssh-config --home $muxHome $Target box1
    [IO.File]::WriteAllLines($config, [string[]] $block)
    & $ssh -V

    foreach ($code in 0, 7, 255) {
        $out = & $ssh -F $config box1 "echo out; exit $code" 2>&1
        Test-Case "ssh, exit code $code" (($LASTEXITCODE -eq $code) -and ("$out" -eq 'out')) "exit $LASTEXITCODE, $out"
    }
    $out = & $ssh -F $config -tt box1 'tty' 2>$null
    Test-Case 'ssh -tt, a terminal' ("$out" -match '/dev/') "$out"
    $clock = [Diagnostics.Stopwatch]::StartNew()
    foreach ($n in 1..20) { & $ssh -F $config -n box1 cat }
    Test-Case 'ssh -n HOST cat, 20 times' ($LASTEXITCODE -eq 0) "exit $LASTEXITCODE"
    Write-Output ("        {0:n0} ms each" -f ($clock.Elapsed.TotalMilliseconds / 20))

    # Every byte value, also those that a text mode would change.
    $near = Join-Path $dir 'near.bin'
    $bytes = New-Object byte[] (5MB)
    (New-Object Random 1).NextBytes($bytes)
    [IO.File]::WriteAllBytes($near, $bytes)
    $back = Join-Path $dir 'back.bin'
    cmd /c "`"`"$ssh`" -F `"$config`" box1 cat < `"$near`" > `"$back`"`""
    Test-Case 'ssh HOST cat, 5 MB each way' ((Get-Sum $near) -eq (Get-Sum $back)) "exit $LASTEXITCODE"

    & $ssh -F $config box1 "mkdir -p $far"
    & (Join-Path $OpenSsh 'scp.exe') -q -F $config $near "box1:$far/one"
    & (Join-Path $OpenSsh 'scp.exe') -q -F $config "box1:$far/one" (Join-Path $dir 'two.bin')
    Test-Case 'scp.exe, there and back' ((Get-Sum $near) -eq (Get-Sum (Join-Path $dir 'two.bin'))) "exit $LASTEXITCODE"
    $batch = Join-Path $dir 'batch'
    $three = (Join-Path $dir 'three.bin') -replace '\\', '/'
    [IO.File]::WriteAllText($batch, "get $far/one `"$three`"`n")
    & (Join-Path $OpenSsh 'sftp.exe') -q -F $config -b $batch box1 | Out-Null
    Test-Case 'sftp.exe -b' ((Get-Sum $near) -eq (Get-Sum $three)) "exit $LASTEXITCODE"

    if (Get-Command git -ErrorAction SilentlyContinue) {
        $env:GIT_SSH_COMMAND = "`"$($ssh -replace '\\', '/')`" -F `"$($config -replace '\\', '/')`""
        $work = Join-Path $dir 'work'
        & $ssh -F $config box1 "git init -q --bare $far/far.git"
        git init -q $work
        Copy-Item $near (Join-Path $work 'file')
        git -C $work add file
        git -C $work -c user.name=test -c user.email=test@example.org commit -q -m one
        git -C $work push -q "ssh://box1$far/far.git" HEAD:refs/heads/main
        $size = & $ssh -F $config box1 "git --git-dir $far/far.git cat-file -s main:file"
        Test-Case 'git push' ("$size" -eq '5242880') "exit $LASTEXITCODE, $size"
        Remove-Item Env:GIT_SSH_COMMAND
    }
} finally {
    if (Test-Path $config) { & $ssh -F $config box1 "rm -rf $far" }
    & $Podssh mux stop --home $muxHome $Target
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $dir
    Write-Output "$failed failed"
}
exit $failed
