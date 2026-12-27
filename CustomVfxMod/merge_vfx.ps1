$ErrorActionPreference = 'Stop'

$projRoot = $PSScriptRoot
$gameDir = 'D:\寶可夢工作\game\.minecraft'
$verModsDir = Join-Path $gameDir 'versions\Lets go cobblemon master [6.1]\mods'
$loaderJar = Join-Path $gameDir 'libraries\net\fabricmc\fabric-loader\0.19.1\fabric-loader-0.19.1.jar'
$mixinJar = Join-Path $gameDir 'libraries\net\fabricmc\sponge-mixin\0.17.1+mixin.0.8.7\sponge-mixin-0.17.1+mixin.0.8.7.jar'
$asmJar = Join-Path $gameDir 'libraries\org\ow2\asm\asm\9.9\asm-9.9.jar'
$asmTreeJar = Join-Path $gameDir 'libraries\org\ow2\asm\asm-tree\9.9\asm-tree-9.9.jar'
$cobblemonJar = Join-Path $verModsDir '[宝可梦-本体]Cobblemon-fabric-1.8.4+1.21.1.jar'
$sanOrigJar = 'D:\寶可夢工作\04_特效\Inferno\san-cobblemon招式技能-1.0.6.original.jar.bak'
$sanSrcJar = 'D:\寶可夢工作\05_成品區\san-cobblemon招式技能.jar'
$evJar = 'D:\寶可夢工作\05_成品區\cobblemon-evolution-vfx.jar'
$backupDir = Join-Path $projRoot 'backups'

foreach ($req in @($loaderJar, $mixinJar, $asmJar, $asmTreeJar, $cobblemonJar, $sanOrigJar, $sanSrcJar, $evJar)) {
    if (-not (Test-Path -LiteralPath $req)) { throw "Missing required file: $req" }
}

# Locate JDK 21+ javac/javap
$javacExe = $null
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
            Write-Host "Using $vStr at $javacExe"
            break
        }
    }
}
if (-not $javacExe) { throw "Cannot find JDK 21+ javac.exe" }

# Backup current cobblemon-evolution-vfx.jar before modifying
New-Item -ItemType Directory -Path $backupDir -Force | Out-Null
$bakPath = Join-Path $backupDir ('cobblemon-evolution-vfx-pre-merge-' + (Get-Date -Format 'yyyyMMddHHmmss') + '.jar')
Copy-Item -LiteralPath $evJar -Destination $bakPath -Force
Write-Host "Backed up base JAR to: $bakPath"

$work = Join-Path $env:TEMP ('cobblemon_vfx_merge_' + [System.Guid]::NewGuid().ToString('N'))
$stubClasses = Join-Path $work 'stub-classes'
$outClasses = Join-Path $work 'out-classes'
$stageDir = Join-Path $work 'stage'
New-Item -ItemType Directory -Path $stubClasses, $outClasses, $stageDir -Force | Out-Null

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

try {
    # 1. Compile MC Intermediary stubs (compile-time only, NEVER packaged)
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $stubFiles = @(Get-ChildItem -LiteralPath (Join-Path $projRoot 'inferno-src\stubs') -Recurse -Filter '*.java' | ForEach-Object { $_.FullName })
    & $javacExe -proc:none --release 21 -encoding UTF-8 -d $stubClasses @stubFiles 2>&1 | Out-String | Write-Host
    $stubExit = $LASTEXITCODE
    if ($stubExit -ne 0) { $ErrorActionPreference = $prevEap; throw "Failed to compile MC stubs (exit $stubExit)" }

    # Copy JARs with non-ASCII / bracket filenames to pure-ASCII temp paths so javac reads them reliably on Windows
    $cpDir = Join-Path $work 'cp'
    New-Item -ItemType Directory -Path $cpDir -Force | Out-Null
    $cpSan = Join-Path $cpDir 'san-orig.jar'
    $cpCob = Join-Path $cpDir 'cobblemon.jar'
    $cpLoader = Join-Path $cpDir 'fabric-loader.jar'
    $cpMixin = Join-Path $cpDir 'sponge-mixin.jar'
    $cpAsm = Join-Path $cpDir 'asm.jar'
    $cpAsmTree = Join-Path $cpDir 'asm-tree.jar'
    Copy-Item -LiteralPath $sanOrigJar -Destination $cpSan -Force
    Copy-Item -LiteralPath $cobblemonJar -Destination $cpCob -Force
    Copy-Item -LiteralPath $loaderJar -Destination $cpLoader -Force
    Copy-Item -LiteralPath $mixinJar -Destination $cpMixin -Force
    Copy-Item -LiteralPath $asmJar -Destination $cpAsm -Force
    Copy-Item -LiteralPath $asmTreeJar -Destination $cpAsmTree -Force

    # 2. Compile Inferno V4 classes + isolated Mixins + plugin against ORIGINAL unmodified SAN 1.0.6
    $srcFiles = @(Get-ChildItem -LiteralPath (Join-Path $projRoot 'inferno-src\main') -Recurse -Filter '*.java' | ForEach-Object { $_.FullName })
    $cp = "$stubClasses;$cpSan;$cpCob;$cpLoader;$cpMixin;$cpAsm;$cpAsmTree"
    & $javacExe -proc:none --release 21 -encoding UTF-8 -cp $cp -d $outClasses @srcFiles 2>&1 | Out-String | Write-Host
    $modExit = $LASTEXITCODE
    $ErrorActionPreference = $prevEap
    if ($modExit -ne 0) { throw "Failed to compile Inferno V4 sources (exit $modExit)" }
    Write-Host "Compiled $($srcFiles.Count) Inferno V4 source files OK."

    # 3. Unpack existing v1.2.0 cobblemon-evolution-vfx.jar completely (preserving cinema/*, pearl.mixins.json, Pearl v4 assets)
    $evZip = [System.IO.Compression.ZipFile]::OpenRead($bakPath)
    try {
        foreach ($e in $evZip.Entries) {
            if ($e.FullName.EndsWith('/')) { continue }
            $dst = Join-Path $stageDir ($e.FullName.Replace('/', '\'))
            $parent = Split-Path -Parent $dst
            if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
            [System.IO.Compression.ZipFileExtensions]::ExtractToFile($e, $dst, $true)
        }
    } finally {
        $evZip.Dispose()
    }
    Write-Host "Extracted existing base JAR entries."

    # 4. Copy compiled Inferno V4 classes + inferno.mixins.json (NO stubs!)
    $outFull = (Get-Item -LiteralPath $outClasses).FullName.TrimEnd('\')
    Get-ChildItem -LiteralPath $outClasses -Recurse -File | ForEach-Object {
        $rel = $_.FullName.Substring($outFull.Length + 1)
        $dst = Join-Path $stageDir $rel
        $parent = Split-Path -Parent $dst
        if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
        Copy-Item -LiteralPath $_.FullName -Destination $dst -Force
    }
    Copy-Item -LiteralPath (Join-Path $projRoot 'inferno.mixins.json') -Destination (Join-Path $stageDir 'inferno.mixins.json') -Force

    # 5. Extract Mega Evolution (15 files) + flamethrower.json directly from san-cobblemon招式技能.jar
    $packRoot = Join-Path $stageDir 'resourcepacks\evolution_vfx'
    $sanZip = [System.IO.Compression.ZipFile]::OpenRead($sanSrcJar)
    $megaCount = 0
    $ftCount = 0
    try {
        foreach ($e in $sanZip.Entries) {
            if ($e.FullName.EndsWith('/')) { continue }
            if ($e.FullName -like 'assets/cobblemon/bedrock/particles/mega_*.particle.json' -or
                $e.FullName -like 'assets/cobblemon/textures/particle/mega_eclipse/*.png') {
                $dst = Join-Path $packRoot ($e.FullName.Replace('/', '\'))
                $parent = Split-Path -Parent $dst
                if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
                [System.IO.Compression.ZipFileExtensions]::ExtractToFile($e, $dst, $true)
                $megaCount++
            } elseif ($e.FullName -eq 'resourcepacks/iris_moves/data/cobblemon/action_effects/moves/flamethrower.json') {
                $dst = Join-Path $packRoot 'data\cobblemon\action_effects\moves\flamethrower.json'
                $parent = Split-Path -Parent $dst
                if (-not (Test-Path -LiteralPath $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
                [System.IO.Compression.ZipFileExtensions]::ExtractToFile($e, $dst, $true)
                $ftCount++
            }
        }
    } finally {
        $sanZip.Dispose()
    }
    Write-Host "Pulled from san-cobblemon: mega=$megaCount flamethrower.json=$ftCount"
    if ($megaCount -ne 15 -or $ftCount -ne 1) {
        throw "Unexpected extracted count from san-cobblemon: mega=$megaCount ft=$ftCount"
    }

    # 6. Update fabric.mod.json (preserve all existing fields, bump to 1.3.0, add inferno.mixins.json)
    $fmjPath = Join-Path $stageDir 'fabric.mod.json'
    $fmj = Get-Content -LiteralPath $fmjPath -Raw -Encoding UTF8 | ConvertFrom-Json
    $fmj.version = '1.3.0'
    $fmj.description = '為 Cobblemon 提供高優先權的特效覆蓋包：普通進化（Wide Pearl v4 + Cinema）、Mega 進化（Wide Radiance）與噴射火焰（Inferno V4），不修改 Cobblemon 本體 JAR。'
    $mixinsList = New-Object System.Collections.ArrayList
    foreach ($mx in $fmj.mixins) {
        if ($mx -ne 'inferno.mixins.json') { [void]$mixinsList.Add($mx) }
    }
    [void]$mixinsList.Add('inferno.mixins.json')
    $fmj.mixins = $mixinsList.ToArray()
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($fmjPath, ($fmj | ConvertTo-Json -Depth 10), $utf8NoBom)

    # 7. Repack JAR with strict forward-slash ZIP entry names
    $outTmp = Join-Path $work 'cobblemon-evolution-vfx-new.jar'
    $fs = [System.IO.File]::Open($outTmp, [System.IO.FileMode]::Create)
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

    Move-Item -LiteralPath $outTmp -Destination $evJar -Force
    $info = Get-Item -LiteralPath $evJar
    $sha = (Get-FileHash -LiteralPath $evJar -Algorithm SHA256).Hash.ToLower()
    Write-Host "MERGE OK: $($info.FullName)"
    Write-Host "Size: $($info.Length) bytes ($([math]::Round($info.Length / 1MB, 2)) MB)"
    Write-Host "SHA-256: $sha"
} finally {
    if (Test-Path -LiteralPath $work) {
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
    }
}
