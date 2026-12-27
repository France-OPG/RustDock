# Construit RustDock et le setup auto-extractible dist\RustDock-Setup-<version>.exe.
#
# Le setup est compose de :
#   - target\release\rustdock-setup.exe (stub : interface + logique d'installation/mise a jour)
#   - target\release\rustdock.exe        (payload : l'application RustDock)
#   - une remorque de 20 octets : "RDSETUP2" + longueur u64 LE + FNV-1a u32 LE du payload.
#
# Le meme fichier setup sert a l'installation (RustDock absent), a la mise a jour
# (RustDock deja installe) et, copie en RustDock-Uninstall.exe, a la desinstallation.
param([switch]$SkipTests)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = ([regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version\s*=\s*"([^"]+)"')).Groups[1].Value
if (-not $version) { throw 'Version introuvable dans Cargo.toml' }
Write-Host "RustDock $version : construction du setup..."

if (-not $SkipTests) {
    cargo test --quiet
    if ($LASTEXITCODE -ne 0) { throw 'Tests unitaires en echec' }
}
cargo build --release --bin rustdock
if ($LASTEXITCODE -ne 0) { throw 'Build de rustdock en echec' }
cargo build --release --bin rustdock-setup
if ($LASTEXITCODE -ne 0) { throw 'Build de rustdock-setup en echec' }

$stub = Join-Path $root 'target\release\rustdock-setup.exe'
$app = Join-Path $root 'target\release\rustdock.exe'
foreach ($f in @($stub, $app)) { if (-not (Test-Path $f)) { throw "Fichier manquant : $f" } }
$outDir = Join-Path $root 'dist'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$setupOut = Join-Path $outDir "RustDock-Setup-$version.exe"

Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Text;
public static class RustDockSetupPack {
    public static uint Fnv1a(byte[] data) {
        uint h = 0x811c9dc5;
        for (int i = 0; i < data.Length; i++) {
            h ^= data[i];
            h = unchecked(h * 0x01000193);
        }
        return h;
    }
    public static void Pack(string stubPath, string payloadPath, string outPath) {
        byte[] stub = File.ReadAllBytes(stubPath);
        byte[] payload = File.ReadAllBytes(payloadPath);
        uint sum = Fnv1a(payload);
        using (var fs = new FileStream(outPath, FileMode.Create, FileAccess.Write)) {
            fs.Write(stub, 0, stub.Length);
            fs.Write(payload, 0, payload.Length);
            fs.Write(Encoding.ASCII.GetBytes("RDSETUP2"), 0, 8);
            fs.Write(BitConverter.GetBytes((ulong)payload.Length), 0, 8);
            fs.Write(BitConverter.GetBytes(sum), 0, 4);
        }
    }
}
'@
[RustDockSetupPack]::Pack($stub, $app, $setupOut)
Copy-Item $app (Join-Path $outDir 'RustDock.exe') -Force

$fi = Get-Item $setupOut
Write-Host ("Setup genere  : {0} ({1:N0} octets)" -f $fi.FullName, $fi.Length)
Write-Host ("Portable      : {0}" -f (Join-Path $outDir 'RustDock.exe'))
