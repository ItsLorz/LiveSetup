# Contrôle avant publication : secrets, chemins personnels, fichiers interdits, versions, liens, puis build.
# Ne modifie aucun fichier suivi et n'envoie rien.
#
#   powershell -ExecutionPolicy Bypass -File scripts\pre-release-check.ps1             # tout, avec tests, build et installateur
#   powershell -ExecutionPolicy Bypass -File scripts\pre-release-check.ps1 -SkipBuild  # fichiers seulement (rapide, CI)
#   -Tag v1.0.0 : vérifie aussi que le tag correspond à la version
#   -Dist : dossier contenant des paquets déjà construits, à contrôler sans recompiler
#   -RequireSigned : refuse un programme ou un installateur sans signature reconnue par Windows
#   -TargetDir, -TauriCli : transmis à package.ps1
param([switch]$SkipBuild, [string]$Tag = '', [string]$Dist = '', [string]$TargetDir = 'target', [string]$TauriCli = '', [switch]$RequireSigned)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$script:bad = 0
function Write-Ok($m) { Write-Host "  OK      $m" -ForegroundColor Green }
function Write-Bad($m) { $script:bad++; Write-Host "  ERREUR  $m" -ForegroundColor Red }
function Write-Info($m) { Write-Host "  INFO    $m" -ForegroundColor Yellow }
function Test-Group($title, [scriptblock]$body) {
    Write-Host "`n$title" -ForegroundColor Cyan
    $n = $script:bad
    & $body
    if ($script:bad -eq $n) { Write-Ok 'rien à signaler' }
}
function Read-Text($path) { [IO.File]::ReadAllText((Join-Path $root $path)) }

# ── Fichiers qui seraient publiés ───────────────────────────────────────────
$isRepo = (Test-Path .git) -and [bool](Get-Command git -ErrorAction SilentlyContinue)
if ($isRepo) {
    # Suivis + nouveaux non ignorés : exactement ce que `git add .` enverrait. Un fichier suivi supprimé est sauté.
    $files = @(git -c core.quotepath=false ls-files --cached --others --exclude-standard | Where-Object { Test-Path -LiteralPath $_ })
    # Suivi malgré .gitignore : ajouté de force, ou avant la règle.
    $forced = @(git -c core.quotepath=false ls-files --cached --ignored --exclude-standard)
} else {
    $skip = '^(target|dist|node_modules|\.git|\.claude|crates/livesetup-ui/gen)/'
    $files = @(Get-ChildItem -Recurse -File -Force | ForEach-Object { $_.FullName.Substring($root.Length + 1).Replace('\', '/') } |
        Where-Object { $_ -notmatch $skip -and $_ -notmatch '\.(mp4|mov|mkv|webm)$' })
    $forced = @()
}
Write-Host "LiveSetup : $($files.Count) fichiers à publier"
if (-not $isRepo) { Write-Info "pas de dépôt Git (ou Git absent) : l'historique n'est pas contrôlé, relance ce script après « git add »" }

$forbidden = '(^|/)(\.env(\..+)?|service\.json|basic\.ini|global\.ini|user\.ini|streamEncoder\.json|multistream\.toml|auto_context\.json|owned\.json|bus\.token|config\.toml|SHA256SUMS\.txt)$' +
    '|(^|/)(target|dist|node_modules|snapshots|backups|obs-studio|plugin_config)/' +
    '|\.(exe|dll|msi|pdb|zip|7z|mp4|mov|mkv|webm|log|log\.1|dpapi|pem|key|pfx|p12|bak|tmp|lnk)$'
$allowed = '(^|/)\.env\.example$|^\.cargo/config\.toml$'

# Jetons au format connu. `live_123…_abcdef…` est la fausse clé des tests.
$secrets = [ordered]@{
    'clé de stream Twitch' = 'live_\d{6,}_(?!abcdef)[A-Za-z0-9]{20,}'
    'jeton GitHub'         = 'gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}'
    'jeton OAuth Twitch'   = 'oauth:[a-z0-9]{25,}'
    'clé AWS ou Google'    = 'AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}'
    'clé privée'           = '-----BEGIN [A-Z ]*PRIVATE KEY-----'
    'webhook Discord'      = 'discord(app)?\.com/api/webhooks/\d+/[\w-]{30,}'
    'jeton JWT'            = 'eyJ[A-Za-z0-9_-]{15,}\.eyJ[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{15,}'
    'widget avec jeton'    = 'streamelements\.com/overlay/[0-9a-f]{20,}/|streamlabs\.com/(alert-box|widgets)[^\s"'']*/[A-Z0-9]{16,}'
    'mot de passe OBS'     = '"server_password"\s*:\s*"(?![a-z-]+")[^"]{6,}"' # un simple mot est une valeur de test
}
# Noms fictifs des tests et de la documentation.
$homePath = '[A-Za-z]:[\\/]{1,2}Users[\\/]{1,2}(?!(x|\.\.\.|Jo Doe|Jo%20Doe|Zo\u00e9\.K|zo\u00e9\.k|runneradmin|<[^>]+>)([\\/"''\s`]|$))[^\\/"''\s<>|]+'
# Nom du compte Windows de ce PC, sauf s'il est trop court ou trop courant pour être significatif.
$me = if ($env:USERNAME -and $env:USERNAME.Length -ge 4 -and $env:USERNAME -notin 'runneradmin', 'user', 'admin', 'administrateur', 'lorzkr') { $env:USERNAME } else { '' }
$meRx = if ($me) { "(?i)(?<![\p{L}\p{N}])$([regex]::Escape($me))(?![\p{L}\p{N}])" } else { '(?!)' }
$anySecret = ($secrets.Values | ForEach-Object { "(?:$_)" }) -join '|'
$binary = '\.(png|ico|jpg|jpeg|webp|gif|woff2?|ttf|glb)$'

Test-Group 'Fichiers interdits ou trop lourds' {
    foreach ($f in $files) {
        if ($f -match $forbidden -and $f -notmatch $allowed) { Write-Bad $f }
        elseif ((Get-Item -LiteralPath $f -Force).Length -gt 5MB) { Write-Bad "$f dépasse 5 Mo" }
    }
    foreach ($f in $forced) { Write-Bad "$f est suivi par Git alors que .gitignore l'exclut : git rm --cached `"$f`"" }
}

Test-Group 'Secrets et chemins personnels' {
    foreach ($f in $files) {
        if ($f -match $binary) {
            $raw = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes((Join-Path $root $f)))
            if ($me -and $raw.IndexOf($me, [StringComparison]::OrdinalIgnoreCase) -ge 0) { Write-Bad "$f contient le nom du compte Windows" }
            continue
        }
        # Tout le fichier d'abord, ligne par ligne seulement s'il y a quelque chose à situer.
        $text = Read-Text $f
        if ($text -cnotmatch $anySecret -and $text -notmatch $homePath -and $text -notmatch $meRx) { continue }
        $n = 0
        foreach ($line in $text -split "\r?\n") {
            $n++
            # La valeur trouvée n'est jamais affichée : ce journal peut être public (CI).
            foreach ($k in $secrets.Keys) { if ($line -cmatch $secrets[$k]) { Write-Bad "${f}:$n $k" } }
            if ($line -match $homePath) { Write-Bad "${f}:$n chemin d'un dossier utilisateur" }
            elseif ($line -match $meRx) { Write-Bad "${f}:$n nom du compte Windows" }
        }
    }
}

if ($isRepo) {
    Test-Group 'Historique Git' {
        git rev-parse --verify --quiet HEAD | Out-Null
        if ($LASTEXITCODE -ne 0) { Write-Info 'aucun commit pour le moment'; return }
        $names = git -c core.quotepath=false log --all --pretty=format: --name-only | Where-Object { $_ } | Sort-Object -Unique
        foreach ($f in $names) { if ($f -match $forbidden -and $f -notmatch $allowed) { Write-Bad "$f a existé dans l'historique" } }
        $seen = @{}
        git -c core.quotepath=false log --all -p --no-color --unified=0 -- . ':!templates/overlays/_vendor' | ForEach-Object {
            if ($_ -cnotmatch '^\+(?!\+\+)') { return }
            foreach ($k in $secrets.Keys) { if (-not $seen[$k] -and $_ -cmatch $secrets[$k]) { $seen[$k] = 1; Write-Bad "$k dans un ancien commit : à retirer de l'historique, et à régénérer" } }
            if (-not $seen['home'] -and $_ -match $homePath) { $seen['home'] = 1; Write-Bad "chemin d'un dossier utilisateur dans un ancien commit" }
        }
        $mails = git log --all --format='%ae' | Sort-Object -Unique | Where-Object { $_ -notmatch 'noreply' }
        if ($mails) { Write-Info 'une adresse e-mail personnelle signe des commits : elle sera publique (voir « Keep my email addresses private » sur GitHub)' }
    }
}

Test-Group 'Versions' {
    $v = [regex]::Match((Read-Text 'Cargo.toml'), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
    $t = (Read-Text 'crates/livesetup-ui/tauri.conf.json' | ConvertFrom-Json).version
    if ($v -ne $t) { Write-Bad "Cargo.toml dit $v, tauri.conf.json dit $t" }
    if ((Read-Text 'CHANGELOG.md') -notmatch "(?m)^## v$([regex]::Escape($v))( |\r?$)") { Write-Bad "CHANGELOG.md n'a pas de section « ## v$v »" }
    if ($Tag -and $Tag -ne "v$v") { Write-Bad "le tag $Tag ne correspond pas à la version $v" }
    foreach ($n in 'livesetup-core', 'livesetup-daemon', 'livesetup-multistream', 'livesetup-ui') {
        if ((Read-Text 'Cargo.lock') -notmatch "name = `"$n`"\r?\nversion = `"$([regex]::Escape($v))`"") { Write-Bad "Cargo.lock : $n n'est pas en $v (lance cargo build)" }
    }
}

Test-Group 'Fichiers attendus et liens' {
    foreach ($f in 'README.md', 'LICENSE', 'SECURITY.md', 'CONTRIBUTING.md', 'CHANGELOG.md', '.gitignore', '.github/workflows/release.yml', '.github/ISSUE_TEMPLATE/bug_report.yml', '.github/PULL_REQUEST_TEMPLATE.md') {
        if ($files -notcontains $f) { Write-Bad "$f manque" }
    }
    $known = @{}; foreach ($f in $files) { $known[$f.ToLower()] = $f }
    foreach ($f in ($files | Where-Object { $_ -match '\.md$' })) {
        $dir = Split-Path $f
        $text = [regex]::Replace((Read-Text $f), '(?s)```.*?```|<!--.*?-->|`[^`\n]*`', '')
        foreach ($m in [regex]::Matches($text, '\]\(([^)\s]+)\)|(?:src|href)="([^"]+)"')) {
            $l = ($m.Groups[1].Value + $m.Groups[2].Value) -replace '#.*$', ''
            if (-not $l -or $l -match '^[a-z]+:') { continue }
            $full = [IO.Path]::GetFullPath((Join-Path (Join-Path $root $dir) ([Uri]::UnescapeDataString($l))))
            $rel = if ($full.Length -gt $root.Length) { $full.Substring($root.Length + 1).Replace('\', '/') } else { '' }
            # GitHub distingue les majuscules, pas Windows.
            if ($known[$rel.ToLower()] -cne $rel -and -not (Test-Path $full -PathType Container)) { Write-Bad "$f : lien cassé vers $l" }
        }
    }
}

if (-not $SkipBuild -and -not $Dist) {
    Write-Host "`nTests, build et installateur" -ForegroundColor Cyan
    $Dist = 'dist'
    try {
        & (Join-Path $PSScriptRoot 'package.ps1') -Installer -TargetDir $TargetDir -Dist $Dist -TauriCli $TauriCli
        Write-Ok 'construits'
    } catch { Write-Bad "$_"; $Dist = '' }
}

if ($Dist) {
    Test-Group "Paquets de $Dist" {
        $sums = Join-Path $Dist 'SHA256SUMS.txt'
        if (-not (Test-Path $sums)) { Write-Bad 'SHA256SUMS.txt manque'; return }
        $lines = @(Get-Content $sums | Where-Object { $_ })
        if (-not ($lines -match '  LiveSetup-Setup\.exe$') -or -not ($lines -match '  LiveSetup-v.+-windows-x64\.zip$')) { Write-Bad "SHA256SUMS.txt doit couvrir l'installateur et le zip" }
        foreach ($l in $lines) {
            $hash, $name = $l -split '  ', 2
            $f = Join-Path $Dist $name
            if (-not (Test-Path $f)) { Write-Bad "$name manque" }
            elseif ((Get-FileHash $f -Algorithm SHA256).Hash -ne $hash) { Write-Bad "$name ne correspond pas à son empreinte" }
        }
        # L'installateur est compressé : ce sont les programmes qu'il contient qu'il faut lire.
        $exe = @(Get-ChildItem $Dist -Recurse -Filter *.exe | Where-Object Name -ne 'LiveSetup-Setup.exe')
        if ($exe.Count -ne 4) { Write-Bad "$($exe.Count) programmes au lieu de 4" }
        $names = @($me, $(Split-Path $env:USERPROFILE -Leaf)) | Where-Object { $_ -and $_.Length -ge 4 -and $_ -ne 'runneradmin' } | Sort-Object -Unique
        foreach ($f in $exe) {
            $bytes = [IO.File]::ReadAllBytes($f.FullName)
            $ansi = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
            foreach ($n in $names) {
                if ($ansi.IndexOf("Users\$n", [StringComparison]::OrdinalIgnoreCase) -ge 0 -or $ansi.IndexOf("Users/$n", [StringComparison]::OrdinalIgnoreCase) -ge 0 -or
                    [Text.Encoding]::Unicode.GetString($bytes).IndexOf("Users\$n", [StringComparison]::OrdinalIgnoreCase) -ge 0) { Write-Bad "$($f.Name) contient le chemin d'un compte Windows" }
            }
        }
        $states = @(@($exe.FullName) + (Join-Path $Dist 'LiveSetup-Setup.exe') | Where-Object { $_ -and (Test-Path $_) } | ForEach-Object {
            [pscustomobject]@{ Name = Split-Path $_ -Leaf; Status = (Get-AuthenticodeSignature $_).Status }
        })
        foreach ($s in $states) {
            if ($s.Status -eq 'HashMismatch' -or ($RequireSigned -and $s.Status -ne 'Valid')) { Write-Bad "$($s.Name) : signature $($s.Status)" }
        }
        if ($states.Status -contains 'NotSigned') { Write-Info 'programmes non signés : SmartScreen affichera un avertissement' }
    }
}

Write-Host ''
if ($script:bad) { Write-Host "$($script:bad) point(s) à corriger avant de publier." -ForegroundColor Red; exit 1 }
Write-Host 'Prêt à publier.' -ForegroundColor Green
exit 0
