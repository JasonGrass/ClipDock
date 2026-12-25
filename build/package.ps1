# Build the locked Windows release and its per-user installer.
$ErrorActionPreference = 'Stop'
$oldPath = $env:PATH
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $env:PATH = "$HOME\.cargo\bin;$env:PATH"
    $cargo = (Get-Command cargo.exe -ErrorAction Stop).Source
    $iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
    if (-not $iscc) {
        $iscc = foreach ($base in @("$env:LOCALAPPDATA\Programs",$env:ProgramFiles,${env:ProgramFiles(x86)})) {
            foreach ($ver in 7,6) {
                $candidate = Join-Path $base "Inno Setup $ver\ISCC.exe"
                if (Test-Path -LiteralPath $candidate) { $candidate }
            }
        }
        $iscc = $iscc | Select-Object -First 1
    }
    if (-not $iscc) { throw 'Install Inno Setup 7 (including ChineseSimplified.isl) or put ISCC.exe on PATH.' }

    $metadata = & $cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Failed to read Cargo.toml.' }
    $version = ($metadata | ConvertFrom-Json).packages[0].version
    & $cargo build --release --locked --target-dir target
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed.' }
    $runtime = Get-Item "$env:ProgramFiles\Microsoft Visual Studio\*\*\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\vcruntime140.dll" -ErrorAction SilentlyContinue |
        Sort-Object { $_.VersionInfo.FileVersionRaw } -Descending | Select-Object -First 1
    if (-not $runtime) { throw 'Install the x64 MSVC redistributable files in Visual Studio Installer.' }
    & $iscc /Qp "/DAppVersion=$version" "/DVCruntime=$($runtime.FullName)" "$PSScriptRoot\ClipDock.iss"
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup compilation failed.' }
    $output = Get-Item -LiteralPath "dist\ClipDock-$version-x64-Setup.exe"
    Write-Host "Created $($output.FullName)"
} finally {
    $env:PATH = $oldPath
    Pop-Location
}
