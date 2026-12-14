<#
Prueba real de la Papelera por disco (REQ-012): crea dos discos virtuales de 256 MB, ejecuta
crates/cleaner/tests/two_bins.rs sobre ellos y los quita.

Solo crear y quitar los discos pide permisos de administrador, en una única ventana de Windows; la
prueba corre sin ellos. El proceso con permisos solo toca sus dos ficheros .vhdx y, pase lo que
pase, los desmonta a los diez minutos.
#>
param([switch]$Disks, [string]$Dir, [string]$Letters)
$ErrorActionPreference = 'Stop'

if ($Disks) {
    # Con permisos de administrador: crear, esperar a que acabe la prueba y quitar.
    $made = @()
    try {
        $labels = 'SW-PRUEBA-A', 'SW-PRUEBA-B'
        for ($i = 0; $i -lt 2; $i++) {
            $path = Join-Path $Dir "prueba-$i.vhdx"
            if (Test-Path -LiteralPath $path) { throw "ya existe $path" }
            New-VHD -Path $path -SizeBytes 256MB -Dynamic | Out-Null
            $made += $path
            $disk = Mount-VHD -Path $path -NoDriveLetter -Passthru | Get-Disk
            $disk | Initialize-Disk -PartitionStyle GPT
            $part = $disk | New-Partition -UseMaximumSize
            $part | Format-Volume -FileSystem NTFS -NewFileSystemLabel $labels[$i] -Confirm:$false | Out-Null
            $part | Add-PartitionAccessPath -AccessPath "$($Letters[$i]):\"
        }
        Set-Content -LiteralPath (Join-Path $Dir 'listo') -Value 'ok'
        $limit = (Get-Date).AddMinutes(10)
        while (-not (Test-Path -LiteralPath (Join-Path $Dir 'fin')) -and (Get-Date) -lt $limit) {
            Start-Sleep -Milliseconds 300
        }
    } catch {
        Set-Content -LiteralPath (Join-Path $Dir 'error') -Value "$_"
    } finally {
        foreach ($path in $made) {
            Dismount-VHD -Path $path -ErrorAction SilentlyContinue
            Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
        }
        Set-Content -LiteralPath (Join-Path $Dir 'quitado') -Value 'ok'
    }
    return
}

$root = Resolve-Path (Join-Path $PSScriptRoot '../..')
Push-Location $root
try {
    # Se compila antes: los discos viven solo lo que dura la prueba.
    cargo test -p spacewise-cleaner --test two_bins --no-run
    if ($LASTEXITCODE -ne 0) { throw 'la prueba no compila' }
    $used = [IO.DriveInfo]::GetDrives() | ForEach-Object { $_.Name[0] }
    $free = [char[]]'RSTUVWXYZ' | Where-Object { $_ -notin $used } | Select-Object -First 2
    if ($free.Count -lt 2) { throw 'no quedan dos letras libres' }
    $work = Join-Path ([IO.Path]::GetTempPath()) "spacewise-two-bins-$PID"
    New-Item -ItemType Directory -Path $work | Out-Null
    $wait = { param($names, $seconds)
        $limit = (Get-Date).AddSeconds($seconds)
        while ((Get-Date) -lt $limit) {
            foreach ($n in $names) { if (Test-Path -LiteralPath (Join-Path $work $n)) { return $n } }
            Start-Sleep -Milliseconds 300
        }
        return $null
    }
    $shell = (Get-Process -Id $PID).Path
    Start-Process -FilePath $shell -Verb RunAs -WindowStyle Hidden -ArgumentList @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"",
        '-Disks', '-Dir', "`"$work`"", '-Letters', (-join $free))
    $code = 1
    try {
        $state = & $wait @('listo', 'error') 120
        if ($state -ne 'listo') {
            $why = Join-Path $work 'error'
            throw "no se pudieron crear los discos: $((Test-Path $why) ? (Get-Content $why -Raw) : 'sin respuesta')"
        }
        cargo test -p spacewise-cleaner --test two_bins -- --ignored --nocapture
        $code = $LASTEXITCODE
    } finally {
        Set-Content -LiteralPath (Join-Path $work 'fin') -Value 'ok'
        if ((& $wait @('quitado') 60) -and -not (Get-ChildItem $work -Filter *.vhdx)) {
            Remove-Item -LiteralPath $work -Recurse -Force
            Write-Output 'Discos virtuales quitados.'
        } else {
            Write-Warning "Revisa $work : puede quedar un disco virtual montado."
        }
    }
    exit $code
} finally {
    Pop-Location
}
