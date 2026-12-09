# Télécharge les composants tiers figés dans Build/manifest.json, vérifie leur SHA-256 et les installe sous
# <Root>/Server (erupe, pgsql). Les archives restent en cache dans Build/downloads.
#   powershell -ExecutionPolicy Bypass -File Build\Get-Components.ps1 [-Root <dossier d'installation>]
param(
    [string]$Root = (Split-Path -Parent $PSScriptRoot)
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$manifest = Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot 'manifest.json') | ConvertFrom-Json
$cache = Join-Path $PSScriptRoot 'downloads'
New-Item -ItemType Directory -Force $cache | Out-Null

function Get-Verified($component) {
    $file = Join-Path $cache ([IO.Path]::GetFileName($component.url))
    # Une archive en cache d'une version précédente (même nom de fichier, autre empreinte) est retéléchargée une fois.
    foreach ($attempt in 1, 2) {
        if (-not (Test-Path $file)) {
            Write-Host "Téléchargement de $($component.url)"
            & curl.exe -sSL -o $file $component.url
            if ($LASTEXITCODE -ne 0) { throw "échec du téléchargement : $($component.url)" }
        }
        $hash = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLowerInvariant()
        if ($hash -eq $component.sha256) { return $file }
        Remove-Item $file
    }
    throw "empreinte inattendue pour $file : $hash (attendu $($component.sha256))"
}

$tar = Join-Path $env:SystemRoot 'System32\tar.exe'

# Erupe : erupe-ce.exe + configurations d'exemple, à plat dans Server/erupe.
$erupeZip = Get-Verified $manifest.components.erupe
$erupeDir = Join-Path $Root 'Server\erupe'
New-Item -ItemType Directory -Force $erupeDir | Out-Null
& $tar -xf $erupeZip -C $erupeDir
if ($LASTEXITCODE -ne 0) { throw 'échec de l''extraction d''Erupe' }
Write-Host "Erupe $($manifest.components.erupe.tag) installé dans $erupeDir"

# PostgreSQL : seuls bin, lib et share servent (ni pgAdmin, ni StackBuilder, ni documentation).
$pgZip = Get-Verified $manifest.components.postgresql
$serverDir = Join-Path $Root 'Server'
& $tar -xf $pgZip -C $serverDir 'pgsql/bin' 'pgsql/lib' 'pgsql/share' 'pgsql/server_license.txt'
if ($LASTEXITCODE -ne 0) { throw 'échec de l''extraction de PostgreSQL' }
Write-Host "PostgreSQL $($manifest.components.postgresql.version) installé dans $(Join-Path $serverDir 'pgsql')"

# Traductions françaises du client (GPL-3.0) : décompressées à part, lues par le launcher (onglet Français).
$trGz = Get-Verified $manifest.components.'translation-fr'
$locDir = Join-Path $Root 'Localization'
New-Item -ItemType Directory -Force $locDir | Out-Null
$in = [IO.File]::OpenRead($trGz)
try {
    $gz = New-Object IO.Compression.GZipStream($in, [IO.Compression.CompressionMode]::Decompress)
    $out = [IO.File]::Create((Join-Path $locDir 'translations-fr.json'))
    try { $gz.CopyTo($out) } finally { $out.Dispose(); $gz.Dispose() }
} finally { $in.Dispose() }
Write-Host "Traductions $($manifest.components.'translation-fr'.tag) installées dans $locDir"

# Traductions communautaires en attente de validation (GPL-3.0) : CSV copiés tels quels, appliqués avant le paquet.
$pending = $manifest.components.'translation-fr-communaute'
$pendingDir = Join-Path $locDir 'translations-fr-communaute'
foreach ($f in $pending.files) {
    $csv = Get-Verified $f
    $dest = Join-Path $pendingDir ($f.path -replace '/', '\')
    New-Item -ItemType Directory -Force (Split-Path -Parent $dest) | Out-Null
    Copy-Item $csv $dest -Force
}
Write-Host "Traductions communautaires en attente ($($pending.files.Count) fichier(s)) installées dans $pendingDir"

# Traductions des quêtes du serveur (versionnées dans ce dépôt).
$questTsv = Join-Path (Split-Path -Parent $PSScriptRoot) 'Localization\quetes-fr.tsv'
$questDest = Join-Path $locDir 'quetes-fr.tsv'
if ((Test-Path $questTsv) -and ((Resolve-Path $questTsv).Path -ne $questDest)) {
    Copy-Item $questTsv $questDest -Force
    Write-Host "Traductions des quêtes copiées dans $locDir"
}

# DXVK (zlib) : seul le d3d9.dll 32 bits sert ; le launcher le copie dans Tools/mhf-iel quand l'option est active.
$dxvkTgz = Get-Verified $manifest.components.dxvk
$dxvkDir = Join-Path $Root 'Tools\dxvk'
New-Item -ItemType Directory -Force $dxvkDir | Out-Null
$dxvkTop = "dxvk-$($manifest.components.dxvk.tag.TrimStart('v'))"
& $tar -xzf $dxvkTgz -C $dxvkDir --strip-components 2 "$dxvkTop/x32/d3d9.dll"
if ($LASTEXITCODE -ne 0) { throw 'échec de l''extraction de DXVK' }
Copy-Item (Join-Path $PSScriptRoot 'licences\LICENSE-DXVK.txt') $dxvkDir -Force
Write-Host "DXVK $($manifest.components.dxvk.tag) installé dans $dxvkDir"

# mhfz-plus (MIT) : seuls le d3d9.dll du mod, ses réglages par défaut et sa licence servent ; le launcher les copie
# dans Tools/mhf-iel quand l'option « Fluidité » est active (DXVK, s'il est demandé, reste celui de Tools/dxvk).
$mhfzZip = Get-Verified $manifest.components.'mhfz-plus'
$mhfzDir = Join-Path $Root 'Tools\mhfz-plus'
New-Item -ItemType Directory -Force $mhfzDir | Out-Null
$mhfzTop = "MHFZ-Plus-$($manifest.components.'mhfz-plus'.tag.TrimStart('v'))"
& $tar -xf $mhfzZip -C $mhfzDir --strip-components 3 "$mhfzTop/payload/fps/d3d9.dll" "$mhfzTop/payload/fps/mhfz-fps.ini"
if ($LASTEXITCODE -ne 0) { throw 'échec de l''extraction de mhfz-plus' }
& $tar -xf $mhfzZip -C $mhfzDir --strip-components 2 "$mhfzTop/payload/LICENSE.txt"
if ($LASTEXITCODE -ne 0) { throw 'échec de l''extraction de la licence de mhfz-plus' }
Write-Host "mhfz-plus $($manifest.components.'mhfz-plus'.tag) installé dans $mhfzDir"
