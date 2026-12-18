<#
.SYNOPSIS
Fait les deux zips qui permettent à Aria Cockpit 0.30 (C#) d'installer seule la 0.31.0, la 0.31.1 ou la 0.31.2.

.DESCRIPTION
La mise à jour intégrée de la 0.30 ne prend qu'un zip nommé « Aria-Cockpit-<version>-autonome.zip » ou « -leger.zip »,
avec à sa racine Aria-Cockpit.exe et Aria-Bench.exe (exigés), LICENSE et THIRD-PARTY-NOTICES.txt. La 0.31 n'a plus de
second exe : Aria-Bench.exe est ici un petit fichier témoin, que la 0.31 retire à son premier démarrage
(appli\src\transition.rs, qui attend exactement le même texte).

Une seule fois : ce script ne fait rien hors de la 0.31.0, de la 0.31.1, de la 0.31.2 et de leurs versions d'essai (que la 0.30 ignore, elles servent
à vérifier les fichiers). Les versions suivantes s'installent par la mise à jour de l'appli.

    .\tools\transition-030.ps1                                 après tools\empaqueter.ps1
    .\tools\transition-030.ps1 -Sortie <dossier> -Release <dossier> -Version 0.31.0     pour un essai
#>
[CmdletBinding()]
param(
    # Le dossier où build.ps1 a posé l'exe.
    [string]$Sortie,
    # Le dossier des zips de la release.
    [string]$Release,
    # La version ; par défaut celle de tools\version.ps1.
    [string]$Version
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$racine = Split-Path -Parent $PSScriptRoot
if (-not $Sortie) { $Sortie = Join-Path $racine '.work\sortie' }
if (-not $Release) { $Release = Join-Path $racine '.work\release' }
if (-not $Version) { $Version = "$(& (Join-Path $PSScriptRoot 'version.ps1') | Select-Object -Last 1)".Trim() }

if ($Version -notmatch '\A0\.31\.[012](-essai\.[1-9]\d*)?\z') {
    Write-Host "Version $Version : pas de zip de transition (réservé aux 0.31.0, 0.31.1 et 0.31.2)."
    return
}

$exe = Join-Path $Sortie 'Aria-Cockpit.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw "Aria-Cockpit.exe manque dans $Sortie : lance d'abord .\build.ps1."
}
if (-not (Test-Path -LiteralPath $Release -PathType Container)) {
    New-Item -ItemType Directory -Path $Release -Force | Out-Null
}

# Le texte que la 0.31 reconnaît (appli\src\transition.rs, TEMOIN) : ne pas le changer sans changer les deux.
$temoin = 'Aria Cockpit : fichier de transition depuis la 0.30, retiré par la 0.31 à son premier démarrage.'

$travail = Join-Path $Release 'transition-030'
if (Test-Path -LiteralPath $travail) { Remove-Item -LiteralPath $travail -Recurse -Force }
New-Item -ItemType Directory -Path $travail | Out-Null
try {
    Copy-Item -LiteralPath $exe -Destination (Join-Path $travail 'Aria-Cockpit.exe')
    $utf8 = New-Object Text.UTF8Encoding($false)
    [IO.File]::WriteAllText((Join-Path $travail 'Aria-Bench.exe'), $temoin, $utf8)
    Copy-Item -LiteralPath (Join-Path $racine 'LICENSE') -Destination (Join-Path $travail 'LICENSE')
    Copy-Item -LiteralPath (Join-Path $racine 'LICENCES-TIERS.txt') -Destination (Join-Path $travail 'THIRD-PARTY-NOTICES.txt')

    $fichiers = @(Get-ChildItem -LiteralPath $travail -File | ForEach-Object FullName)
    # La 0.30 choisit selon la taille de son propre exe : les deux noms portent le même contenu.
    foreach ($variante in 'autonome', 'leger') {
        $nom = "Aria-Cockpit-$Version-$variante.zip"
        $zip = Join-Path $Release $nom
        if (Test-Path -LiteralPath $zip) { Remove-Item -LiteralPath $zip -Force }
        Compress-Archive -LiteralPath $fichiers -DestinationPath $zip
        $empreinte = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
        [IO.File]::WriteAllText("$zip.sha256", "$empreinte  $nom`n", $utf8)
        Write-Host "Transition : $zip"
    }
}
finally {
    Remove-Item -LiteralPath $travail -Recurse -Force
}
