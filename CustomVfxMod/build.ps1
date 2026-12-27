$ErrorActionPreference = 'Stop'

$projRoot = $PSScriptRoot
$gameDir = 'D:\寶可夢工作\game\.minecraft'
$verModsDir = Join-Path $gameDir 'versions\Lets go cobblemon master [6.1]\mods'
$loaderJar = Join-Path $gameDir 'libraries\net\fabricmc\fabric-loader\0.19.1\fabric-loader-0.19.1.jar'
$fapiJar = Join-Path $verModsDir '[前置]fabric-api-0.116.17+1.21.1.jar'
$outJar = 'D:\寶可夢工作\05_成品區\cobblemon-evolution-vfx.jar'

# Locate JDK 21+ javac
$javacExe = $null
$javapExe = $null
$jdkCandidates = @()
if ($env:JAVA_HOME) { $jdkCandidates += (Join-Path $env:JAVA_HOME 'bin\javac.exe') }
$gradleJdks = Join-Path $env:USERPROFILE '.gradle\jdks'
if (Test-Path -LiteralPath $gradleJdks) {
    Get-ChildItem -LiteralPath $gradleJdks -Filter 'javac.exe' -Recurse -Depth 3 -ErrorAction SilentlyContinue | ForEach-Object {
        $jdkCandidates += $_.FullName
    }
}
$pathJavac = (Get-Command javac.exe -ErrorAction SilentlyContinue)
if ($pathJavac) { $jdkCandidates += $pathJavac.Source }
foreach ($cand in $jdkCandidates) {
    if (Test-Path -LiteralPath $cand) {
        $vStr = (& $cand -version 2>&1 | Out-String).Trim()
        if ($vStr -match 'javac\s+(\d+)' -and [int]$Matches[1] -ge 21) {
            $javacExe = $cand
            $javapExe = Join-Path (Split-Path -Parent $cand) 'javap.exe'
            Write-Host "Using $vStr at $javacExe"
            break
        }
    }
}
if (-not $javacExe) { throw "Cannot find JDK 21+ javac.exe (required for Minecraft 1.21.1 / Fabric API)." }

if (-not (Test-Path -LiteralPath $loaderJar)) { throw "Missing Fabric Loader jar: $loaderJar" }
if (-not (Test-Path -LiteralPath $fapiJar)) { throw "Missing Fabric API jar: $fapiJar" }

$work = Join-Path $env:TEMP ("cobblemon_custom_vfx_build_" + [System.Guid]::NewGuid().ToString('N'))
$frlJar = Join-Path $work 'fabric-resource-loader-v0.jar'
$stubClasses = Join-Path $work 'stub-classes'
$modClasses = Join-Path $work 'mod-classes'
$stageDir = Join-Path $work 'stage'

New-Item -ItemType Directory -Path $stubClasses, $modClasses, $stageDir -Force | Out-Null

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

try {
    # 1. Extract fabric-resource-loader-v0 nested jar from fabric-api
    $fapiZip = [System.IO.Compression.ZipFile]::OpenRead($fapiJar)
    try {
        $rlEntry = $fapiZip.Entries | Where-Object { $_.FullName -like 'META-INF/jars/fabric-resource-loader-v0-*.jar' } | Select-Object -First 1
        if (-not $rlEntry) { throw "Cannot find nested fabric-resource-loader-v0 jar in $fapiJar" }
        [System.IO.Compression.ZipFileExtensions]::ExtractToFile($rlEntry, $frlJar, $true)
    } finally {
        $fapiZip.Dispose()
    }

    # 2. Compile Intermediary stub (compile-time only, NEVER packaged)
    $stubSrc = Join-Path $projRoot 'stubs\net\minecraft\class_2960.java'
    & $javacExe --release 21 -encoding UTF-8 -d $stubClasses $stubSrc
    if ($LASTEXITCODE -ne 0) { throw "Failed to compile compile-time stub" }

    # 3. Compile mod client entrypoint
    $modSrc = Join-Path $projRoot 'src\main\java\com\cobblemonvfx\EvolutionVfxClient.java'
    $cp = "$loaderJar;$frlJar;$stubClasses"
    & $javacExe --release 21 -encoding UTF-8 -cp $cp -d $modClasses $modSrc
    if ($LASTEXITCODE -ne 0) { throw "Failed to compile EvolutionVfxClient.java" }

    # 4. Stage ONLY mod classes (NO stubs!) + resources + MANIFEST.MF
    Copy-Item -LiteralPath (Join-Path $modClasses 'com') -Destination (Join-Path $stageDir 'com') -Recurse -Force
    $resRoot = Join-Path $projRoot 'src\main\resources'
    Get-ChildItem -LiteralPath $resRoot -Force | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $stageDir $_.Name) -Recurse -Force
    }
    $metaInf = Join-Path $stageDir 'META-INF'
    New-Item -ItemType Directory -Path $metaInf -Force | Out-Null
    $manifestText = "Manifest-Version: 1.0`r`nFabric-Loom-Version: manual-intermediary`r`n`r`n"
    [System.IO.File]::WriteAllText((Join-Path $metaInf 'MANIFEST.MF'), $manifestText, [System.Text.Encoding]::ASCII)

    # 5. Pack JAR with strict forward-slash ZIP entry names
    $outParent = Split-Path -Parent $outJar
    if (-not (Test-Path -LiteralPath $outParent)) {
        New-Item -ItemType Directory -Path $outParent -Force | Out-Null
    }
    if (Test-Path -LiteralPath $outJar) {
        Remove-Item -LiteralPath $outJar -Force
    }

    $fs = [System.IO.File]::Open($outJar, [System.IO.FileMode]::Create)
    $zip = New-Object System.IO.Compression.ZipArchive($fs, [System.IO.Compression.ZipArchiveMode]::Create, $false)
    try {
        $stageFull = (Get-Item -LiteralPath $stageDir).FullName.TrimEnd('\')
        $files = Get-ChildItem -LiteralPath $stageDir -Recurse -File | Sort-Object FullName
        foreach ($f in $files) {
            $rel = $f.FullName.Substring($stageFull.Length + 1).Replace('\', '/')
            $entry = $zip.CreateEntry($rel, [System.IO.Compression.CompressionLevel]::Optimal)
            $inStream = [System.IO.File]::OpenRead($f.FullName)
            $outStream = $entry.Open()
            try {
                $inStream.CopyTo($outStream)
            } finally {
                $outStream.Dispose()
                $inStream.Dispose()
            }
        }
    } finally {
        $zip.Dispose()
        $fs.Dispose()
    }

    $info = Get-Item -LiteralPath $outJar
    $sha = (Get-FileHash -LiteralPath $outJar -Algorithm SHA256).Hash.ToLower()
    Write-Host "BUILD OK: $($info.FullName)"
    Write-Host "Size: $($info.Length) bytes ($([math]::Round($info.Length / 1MB, 2)) MB)"
    Write-Host "SHA-256: $sha"
} finally {
    if (Test-Path -LiteralPath $work) {
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
    }
}
