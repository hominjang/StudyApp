param(
    [string]$DataPath,
    [switch]$EmptyData,
    [string]$ArtifactRoot
)

# ASCII source keeps this entry point compatible with Windows PowerShell 5.1.
$ErrorActionPreference = 'Stop'
$taskWindowRoot = Split-Path -Parent $PSScriptRoot
$taskRepoRoot = Split-Path -Parent $taskWindowRoot

if (-not $ArtifactRoot) { $ArtifactRoot = Join-Path $taskWindowRoot 'artifacts' }
if ($EmptyData -and $DataPath) { throw 'Choose DataPath or EmptyData, not both.' }
if ($DataPath) {
    $DataPath = [IO.Path]::GetFullPath($DataPath)
    $taskDataArgs = @('--data', $DataPath)
} else { $taskDataArgs = @('--empty-data') }
$ArtifactRoot = [IO.Path]::GetFullPath($ArtifactRoot)
$taskNodeVersion = (Get-Content -LiteralPath (Join-Path $taskWindowRoot '.node-version') -Raw).Trim()
$taskNodeRoot = Join-Path $taskRepoRoot ('.tools/node-v' + $taskNodeVersion + '-win-x64')
$taskNodeExe = Join-Path $taskNodeRoot 'node.exe'
if (-not (Test-Path -LiteralPath $taskNodeExe)) {
    $taskNodeExe = (Get-Command node -ErrorAction Stop).Source
    $taskNodeRoot = Split-Path -Parent $taskNodeExe
}
if ((& $taskNodeExe --version) -ne ('v' + $taskNodeVersion)) { throw "Node $taskNodeVersion is required." }

$taskOriginalLocation = Get-Location
$taskOriginalEnvironment = @{}
foreach ($taskKey in @('PATH', 'CARGO_HOME', 'RUSTUP_HOME', 'RUSTUP_TOOLCHAIN')) {
    $taskOriginalEnvironment[$taskKey] = [Environment]::GetEnvironmentVariable($taskKey, 'Process')
}
try {
    $taskCargoRoot = Join-Path $taskRepoRoot '.tools/cargo'
    if (Test-Path -LiteralPath (Join-Path $taskCargoRoot 'bin/cargo.exe')) {
        $env:CARGO_HOME = $taskCargoRoot
        $env:RUSTUP_HOME = Join-Path $taskRepoRoot '.tools/rustup'
        $env:PATH = (Join-Path $taskCargoRoot 'bin') + ';' + $taskNodeRoot + ';' + $env:PATH
    } else { $env:PATH = $taskNodeRoot + ';' + $env:PATH }
    $env:RUSTUP_TOOLCHAIN = '1.100.0'
    Set-Location -LiteralPath $taskWindowRoot
    Write-Host '[1/6] Checking managed data...'
    & $taskNodeExe './scripts/package-exe.mjs' --check @taskDataArgs
    if ($LASTEXITCODE -ne 0) { throw 'Managed data check failed. No release was created.' }
    Write-Host '[2/6] Running web and Rust tests (real-data tests stay ignored)...'
    & (Join-Path $PSScriptRoot 'run-web.ps1') -Task test
    & cargo +1.100.0 test --manifest-path './src-tauri/Cargo.toml' --lib --offline --quiet
    if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed. No release was created.' }
    if ($DataPath) {
        & cargo +1.100.0 run --manifest-path './src-tauri/Cargo.toml' --example verify_managed_data --offline --quiet -- $DataPath
        if ($LASTEXITCODE -ne 0) { throw 'App material validation failed. No release was created.' }
    }
    Write-Host '[3/6] Building the web screen...'
    & (Join-Path $PSScriptRoot 'run-web.ps1') -Task build
    Write-Host '[4/6] Building the Windows release executable...'
    # Skip prepare:data: package only the validated source below.
    $taskRunRoot = Join-Path $taskRepoRoot ('.tools/release-runs/' + [Guid]::NewGuid().ToString())
    New-Item -ItemType Directory -Path $taskRunRoot -Force | Out-Null
    $taskConfigPath = Join-Path $taskRunRoot 'tauri-build.json'
    [IO.File]::WriteAllText($taskConfigPath, '{"build":{"beforeBuildCommand":""}}', (New-Object Text.UTF8Encoding($false)))
    & $taskNodeExe './node_modules/@tauri-apps/cli/tauri.js' build --no-bundle --config $taskConfigPath
    if ($LASTEXITCODE -ne 0) { throw 'Windows build failed. No release was created.' }
    Write-Host '[5/6] Creating a new folder and checking copied file hashes...'
    $taskResultPath = Join-Path $taskRunRoot 'package-result.json'
    & $taskNodeExe './scripts/package-exe.mjs' @taskDataArgs --output-root $ArtifactRoot --result $taskResultPath
    if ($LASTEXITCODE -ne 0) { throw 'Packaging failed. Incomplete output is not a release.' }
    $taskResult = Get-Content -LiteralPath $taskResultPath -Raw -Encoding UTF8 | ConvertFrom-Json
    Write-Host '[6/6] Creating and verifying ZIP...'
    $taskZip = $taskResult.directory + '.zip'
    if (Test-Path -LiteralPath $taskZip) { throw 'ZIP already exists; refusing to overwrite it.' }
    Compress-Archive -LiteralPath $taskResult.directory -DestinationPath $taskZip -CompressionLevel Optimal -ErrorAction Stop
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $taskArchive = [IO.Compression.ZipFile]::OpenRead($taskZip)
    try {
        $taskManifest = Get-Content -LiteralPath $taskResult.manifest -Raw -Encoding UTF8 | ConvertFrom-Json
        $taskArchivePaths = @($taskArchive.Entries | ForEach-Object { $_.FullName.Replace('\', '/') })
        foreach ($taskFolder in @('data', 'records')) {
            if (-not ($taskArchivePaths -match "/$taskFolder/")) { throw "ZIP is missing its $taskFolder directory." }
        }
        foreach ($taskFile in $taskManifest.files) {
            $taskEntry = @($taskArchive.Entries | Where-Object { $_.FullName.Replace('\', '/').EndsWith('/' + $taskFile.path.Replace('\', '/')) })
            if ($taskEntry.Count -ne 1) { throw 'ZIP is missing a manifest file.' }
            $taskStream = $taskEntry[0].Open()
            $taskHasher = [Security.Cryptography.SHA256]::Create()
            try { $taskHash = [BitConverter]::ToString($taskHasher.ComputeHash($taskStream)).Replace('-', '').ToLowerInvariant() }
            finally { $taskStream.Dispose(); $taskHasher.Dispose() }
            if ($taskHash -ne $taskFile.sha256) { throw 'ZIP integrity check failed.' }
        }
    } finally { $taskArchive.Dispose() }
    $taskSummary = [ordered]@{
        created_at = [DateTime]::UtcNow.ToString('o')
        directory = $taskResult.directory
        executable = $taskResult.executable
        zip = $taskZip
        zip_sha256 = (Get-FileHash -LiteralPath $taskZip -Algorithm SHA256).Hash.ToLowerInvariant()
        manifest = $taskResult.manifest
        automatically_launched = $false
    }
    $taskSummaryPath = Join-Path $ArtifactRoot 'latest-release.json'
    $taskSummaryTemp = Join-Path $ArtifactRoot ('latest-release.' + [Guid]::NewGuid().ToString() + '.tmp')
    [IO.File]::WriteAllText($taskSummaryTemp, ($taskSummary | ConvertTo-Json), (New-Object Text.UTF8Encoding($false)))
    Move-Item -LiteralPath $taskSummaryTemp -Destination $taskSummaryPath -Force
    Write-Host ''
    Write-Host 'Release ready. The app was NOT launched; the user DB was not opened.'
    Write-Host ('EXE: ' + $taskResult.executable)
    Write-Host ('ZIP: ' + $taskZip)
    Write-Host ('Latest output: ' + $taskSummaryPath)
} catch {
    throw ('Release failed: ' + $_.Exception.Message)
} finally {
    Set-Location -LiteralPath $taskOriginalLocation.Path
    foreach ($taskKey in $taskOriginalEnvironment.Keys) {
        [Environment]::SetEnvironmentVariable($taskKey, $taskOriginalEnvironment[$taskKey], 'Process')
    }
}
