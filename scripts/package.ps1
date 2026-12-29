# Construit LiveSetup en release et produit, dans dist\ :
#   LiveSetup-v<version>-windows-x64.zip   application portable (dézipper, lancer LiveSetup.exe)
#   LiveSetup-Setup.exe                    installateur Windows (avec -Installer)
#   SHA256SUMS.txt                         empreintes des fichiers à publier
#
#   powershell -ExecutionPolicy Bypass -File scripts\package.ps1 -Installer  # tests + build + zip + installateur
#   -SkipBuild : reprend les programmes déjà compilés   -SkipTests : ne relance pas les tests
#   -TargetDir : autre dossier de compilation
#   -Dist : autre dossier de sortie (ex. dist\maj quand la version en place est en cours d'utilisation)
#   -Signed : dossier des 4 programmes déjà signés, à empaqueter tels quels (rien n'est recompilé)
#   -SignedSetup : installateur signé, à mettre à la place de celui de -Dist (refait seulement les empreintes)
#   -TauriCli : tauri.js déjà présent sur le PC (sinon npx le télécharge depuis npm)
param([switch]$SkipBuild, [switch]$SkipTests, [switch]$Installer, [string]$TargetDir = 'target', [string]$Dist = 'dist', [string]$TauriCli = '', [string]$Signed = '', [string]$SignedSetup = '')
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

# Le modèle crates\livesetup-ui\installer\installer.nsi vient de cette version : les changer ensemble.
$TauriCliVersion = '2.13.1'
$exes = 'LiveSetup.exe', 'livesetup-daemon.exe', 'livesetup-relay.exe', 'livesetup-cli.exe'

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "LiveSetup v$version" -ForegroundColor Cyan

# Tauri (UI) exige la toolchain MSVC : on la cible explicitement si rustup en a une.
$tc = @()
if (Get-Command rustup -ErrorAction SilentlyContinue) {
    if (rustup toolchain list | Where-Object { $_ -match '^stable-x86_64-pc-windows-msvc' }) { $tc = @('+stable-x86_64-pc-windows-msvc') }
}

function Assert-Signed($file) {
    $s = Get-AuthenticodeSignature -LiteralPath $file
    if (-not $s.SignerCertificate -or $s.Status -eq 'HashMismatch') { throw "$(Split-Path $file -Leaf) n'est pas signé, ou a changé après sa signature" }
}
# Fins de ligne LF : `sha256sum -c` refuse les autres.
function Write-Sums($dir, $files) {
    $sums = foreach ($a in $files) { "$((Get-FileHash -LiteralPath $a -Algorithm SHA256).Hash.ToLower())  $(Split-Path $a -Leaf)" }
    [IO.File]::WriteAllText((Join-Path $dir 'SHA256SUMS.txt'), ($sums -join "`n") + "`n", (New-Object Text.ASCIIEncoding))
    $sums | ForEach-Object { Write-Host $_ }
}

if ($SignedSetup) {
    Assert-Signed $SignedSetup
    $dir = Join-Path $root $Dist
    $zip = Join-Path $dir "LiveSetup-v$version-windows-x64.zip"
    if (-not (Test-Path $zip)) { throw "$zip introuvable" }
    $setup = Join-Path $dir 'LiveSetup-Setup.exe'
    Copy-Item -LiteralPath $SignedSetup $setup -Force
    Write-Sums $dir @($zip, $setup)
    exit 0
}

if ($Signed) {
    $SkipBuild = $true
    New-Item -ItemType Directory -Force "$TargetDir\release" | Out-Null
    foreach ($exe in $exes) {
        $f = Join-Path $Signed $exe
        if (-not (Test-Path $f)) { throw "$exe manque dans $Signed" }
        Assert-Signed $f
        Copy-Item -LiteralPath $f "$TargetDir\release\$exe" -Force
    }
}

if (-not $SkipBuild) {
    if (-not $SkipTests) {
        & cargo @tc test --workspace --locked --target-dir $TargetDir
        if ($LASTEXITCODE -ne 0) { throw 'tests en échec' }
    }
    # Sans cela, les programmes publiés contiennent les chemins de ce PC, donc le nom du compte Windows.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $before = $env:CARGO_ENCODED_RUSTFLAGS
    $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$cargoHome=cargo$([char]0x1f)--remap-path-prefix=$root=livesetup"
    try { & cargo @tc build --release --workspace --locked --target-dir $TargetDir } finally { $env:CARGO_ENCODED_RUSTFLAGS = $before }
    if ($LASTEXITCODE -ne 0) { throw 'compilation en échec' }
}

$name = "LiveSetup-v$version-windows-x64"
$distDir = Join-Path $root $Dist
$out = Join-Path $distDir $name
# Une version en cours d'utilisation serait supprimée à moitié : on s'arrête avant de toucher à quoi que ce soit.
$used = Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith("$out\", [StringComparison]::OrdinalIgnoreCase) }
if ($used) { throw "$(($used | ForEach-Object Name) -join ', ') tourne depuis $out : ferme LiveSetup (et son icône près de l'horloge), ou choisis un autre dossier avec -Dist." }
if (Test-Path $out) { Remove-Item -LiteralPath $out -Recurse -Force }
New-Item -ItemType Directory -Force $out | Out-Null

foreach ($exe in $exes) {
    $src = Join-Path $root "$TargetDir\release\$exe"
    if (-not (Test-Path $src)) { throw "$exe introuvable : lance d'abord la compilation" }
    Copy-Item $src $out
}
Copy-Item README.md, LICENSE, CHANGELOG.md $out

# Licences des bibliothèques liées dans les programmes : leurs auteurs demandent que le texte suive.
$meta = (& cargo @tc metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | Out-String | ConvertFrom-Json)
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata en échec' }
$texts = [ordered]@{}
$list = foreach ($p in ($meta.packages | Where-Object source | Sort-Object name, version)) {
    "$($p.name) $($p.version) - $(if ($p.license) { $p.license } else { 'voir le paquet' }) - $($p.repository)"
    Get-ChildItem (Split-Path $p.manifest_path) -File | Where-Object { $_.Name -match '^(LICEN[SC]E|COPYING|UNLICENSE|NOTICE)' } | ForEach-Object {
        $t = [IO.File]::ReadAllText($_.FullName).Replace("`r`n", "`n").Trim()
        if (-not $texts.Contains($t)) { $texts[$t] = [Collections.Generic.List[string]]::new() }
        $texts[$t].Add("$($p.name) $($p.version)")
    }
}
$sep = "`n`n" + ('=' * 78) + "`n"
$body = "LiveSetup v$version : composants tiers`n`n" + ($list -join "`n")
foreach ($t in $texts.Keys) { $body += $sep + ($texts[$t] -join ', ') + "`n`n$t" }
[IO.File]::WriteAllText((Join-Path $out 'LICENCES-TIERCES.txt'), $body.Replace("`n", "`r`n"), (New-Object Text.UTF8Encoding $true))

@"
LiveSetup v$version - par Lorzkr
================================

1. Lance LiveSetup.exe (aucune installation : garde tous les fichiers .exe dans le même dossier).
2. Suis les 4 étapes : Plateforme, Comptes, Look, Vérification. Ensuite, un seul bouton : Lancer mon live.
3. OBS se relance tout seul, configuré.

Prérequis : Windows 10/11 (WebView2, déjà présent sur Windows 11) et OBS Studio 30 ou plus.
Un souci, ou revenir à ton ancien OBS : bouton Aide, en haut à droite de LiveSetup.
"@ | Out-File -Encoding utf8 (Join-Path $out 'LISEZ-MOI.txt')

$zip = Join-Path $distDir "$name.zip"
if (Test-Path $zip) { Remove-Item -LiteralPath $zip -Force }
Compress-Archive -Path "$out\*" -DestinationPath $zip
$assets = @($zip)

if ($Installer) {
    # LiveSetup.exe cherche ses trois autres programmes à côté de lui : ils sont installés avec lui.
    $res = [ordered]@{}
    foreach ($f in ($exes | Where-Object { $_ -ne 'LiveSetup.exe' }) + 'LICENSE' + 'LICENCES-TIERCES.txt') { $res[(Join-Path $out $f).Replace('\', '/')] = $f }
    $extra = Join-Path ([IO.Path]::GetTempPath()) "livesetup-bundle-$PID.json"
    [IO.File]::WriteAllText($extra, (@{ bundle = @{ resources = $res } } | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))
    $made = Join-Path $root "$TargetDir\release\bundle\nsis"
    if (Test-Path $made) { Remove-Item -LiteralPath $made -Recurse -Force }
    $target = $env:CARGO_TARGET_DIR
    $env:CARGO_TARGET_DIR = Join-Path $root $TargetDir
    # Tauri inscrit le type de paquet dans LiveSetup.exe : sur un programme signé, cela casserait la signature.
    $keep = if ($Signed) { @('--no-binary-patching') } else { @() }
    Push-Location crates\livesetup-ui
    try {
        if ($TauriCli) { & node $TauriCli bundle --bundles nsis --config $extra --ci @keep }
        else { & npx --yes "@tauri-apps/cli@$TauriCliVersion" bundle --bundles nsis --config $extra --ci @keep }
        if ($LASTEXITCODE -ne 0) { throw "création de l'installateur en échec" }
    } finally {
        Pop-Location
        $env:CARGO_TARGET_DIR = $target
        Remove-Item -LiteralPath $extra -Force
    }
    $setup = Join-Path $distDir 'LiveSetup-Setup.exe'
    Copy-Item (Get-ChildItem $made -Filter '*-setup.exe' | Select-Object -First 1).FullName $setup -Force
    $assets += $setup
}

Write-Host "OK : $($assets -join ', ')" -ForegroundColor Green
Write-Sums $distDir $assets