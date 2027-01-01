param(
    [ValidateSet("lite", "full", "both")]
    [string]$Variant = "both"
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$tauriDir = Join-Path $root "src-tauri"
$outDir = Join-Path $root "dist-installers"
$tauriConf = Join-Path $tauriDir "tauri.conf.json"

if (-not (Test-Path $outDir)) {
    New-Item -ItemType Directory -Path $outDir -Force | Out-Null
}

function Build-Lite {
    Write-Host "=== Building Hint-Lite-Setup.exe (dictionary bundled, no LLM models) ==="
    $originalConf = Get-Content $tauriConf -Raw -Encoding UTF8
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    $dictDb = Join-Path $tauriDir "resources\hint_dict.db"
    $json = $originalConf | ConvertFrom-Json
    if (Test-Path $dictDb) {
        $json.bundle | Add-Member -NotePropertyName "resources" -NotePropertyValue @{
            "resources/hint_dict.db" = "resources/hint_dict.db"
        } -Force
    }
    Push-Location $root
    try {
        [System.IO.File]::WriteAllText($tauriConf, ($json | ConvertTo-Json -Depth 10), $utf8NoBom)
        npm run build
        if ($LASTEXITCODE -ne 0) { throw "Frontend build failed" }
        npx tauri build --bundles nsis --ignore-version-mismatches
        if ($LASTEXITCODE -ne 0) { throw "Tauri Lite build failed" }

        $nsisDir = Join-Path $tauriDir "target\release\bundle\nsis"
        $exe = Get-ChildItem -Path $nsisDir -Filter "*_x64-setup.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if (-not $exe) { throw "NSIS setup exe not found in $nsisDir" }

        $dest = Join-Path $outDir "Hint-Lite-Setup.exe"
        Copy-Item $exe.FullName $dest -Force
        (Get-FileHash $dest -Algorithm SHA256).Hash | Set-Content "$dest.sha256"
        $mb = [math]::Round((Get-Item $dest).Length / 1MB, 2)
        Write-Host ">>> Created: $dest ($mb MB)"
    } finally {
        [System.IO.File]::WriteAllText($tauriConf, $originalConf, $utf8NoBom)
        Pop-Location
    }
}

function Build-Full {
    Write-Host "=== Building Hint-Full-Offline-Setup.exe (with Mozilla Bergamot 48.5 MB) ==="
    $mozillaDir = Join-Path $root "models\mozilla"
    if (-not (Test-Path $mozillaDir)) {
        throw "models\mozilla not found. Download Mozilla Bergamot models first."
    }

    $originalConf = Get-Content $tauriConf -Raw -Encoding UTF8
    $json = $originalConf | ConvertFrom-Json
    $resMap = @{
        "../models/mozilla" = "models/mozilla"
        "../models/manifest.full.json" = "models/manifest.json"
    }
    $dictDb = Join-Path $tauriDir "resources\hint_dict.db"
    if (Test-Path $dictDb) {
        $resMap["resources/hint_dict.db"] = "resources/hint_dict.db"
    }
    $json.bundle | Add-Member -NotePropertyName "resources" -NotePropertyValue $resMap -Force

    # Write a minimal full-offline manifest bundling only mozilla
    $tmpManifest = Join-Path $root "models\manifest.full.json"
    $fullManifest = @{
        version = "1.0.0"
        active_tier = "mozilla"
        smart_routing = $true
        installed_tiers = @("mozilla")
    } | ConvertTo-Json -Depth 4
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($tmpManifest, $fullManifest, $utf8NoBom)

    try {
        [System.IO.File]::WriteAllText($tauriConf, ($json | ConvertTo-Json -Depth 10), $utf8NoBom)
        Push-Location $root
        try {
            npm run build
            if ($LASTEXITCODE -ne 0) { throw "Frontend build failed" }
            npx tauri build --bundles nsis --ignore-version-mismatches
            if ($LASTEXITCODE -ne 0) { throw "Tauri Full build failed" }

            $nsisDir = Join-Path $tauriDir "target\release\bundle\nsis"
            $exe = Get-ChildItem -Path $nsisDir -Filter "*_x64-setup.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
            if (-not $exe) { throw "NSIS setup exe not found in $nsisDir" }

            $dest = Join-Path $outDir "Hint-Full-Offline-Setup.exe"
            Copy-Item $exe.FullName $dest -Force
            (Get-FileHash $dest -Algorithm SHA256).Hash | Set-Content "$dest.sha256"
            $mb = [math]::Round((Get-Item $dest).Length / 1MB, 2)
            Write-Host ">>> Created: $dest ($mb MB)"
        } finally {
            Pop-Location
        }
    } finally {
        [System.IO.File]::WriteAllText($tauriConf, $originalConf, $utf8NoBom)
        Remove-Item $tmpManifest -ErrorAction SilentlyContinue
    }
}

if ($Variant -eq "lite" -or $Variant -eq "both") { Build-Lite }
if ($Variant -eq "full" -or $Variant -eq "both") { Build-Full }

Write-Host "=== Done! Installers saved in: $outDir ==="
