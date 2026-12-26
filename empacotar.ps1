# Monta release\mortyr-pc-v<versao>.zip: mortyr.exe, SDL2.dll, LEIA-ME.txt e licencas.
# Nenhum dado do jogo entra no pacote: o jogador copia o MAIN.HAL do proprio CD.
# Uso: powershell -ExecutionPolicy Bypass -File empacotar.ps1
$ErrorActionPreference = 'Stop'
$raiz = $PSScriptRoot
. (Join-Path $raiz 'empacotar-comum.ps1')
$sdl = Get-ChildItem (Join-Path $raiz 'third_party') -Directory -Filter 'SDL2-*' -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -Last 1
if (-not $sdl) { throw 'SDL2 nao encontrado em third_party (docs\03-mapas.md, 9.2)' }
$env:CARGO_TARGET_DIR = Join-Path $raiz 'target\pacote'
$env:RUSTFLAGS = Get-RemapFlags
cargo build --release --locked -p mortyr-pc --manifest-path (Join-Path $raiz 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'build falhou' }
$rel = Join-Path $env:CARGO_TARGET_DIR 'release'
$itens = [ordered]@{
    'mortyr.exe'  = Join-Path $rel 'mortyr-pc.exe'
    'SDL2.dll'    = Join-Path $sdl.FullName 'lib\x64\SDL2.dll'
    'LEIA-ME.txt' = Join-Path $raiz 'LEIA-ME.txt'
}
$lic = Get-LicenseFiles 'stable'
foreach ($k in $lic.Keys) { $itens[$k] = $lic[$k] }
$out = New-Item -ItemType Directory -Force (Join-Path $raiz 'release')
$zipPath = Join-Path $out.FullName "mortyr-pc-v$(Get-ShortVersion).zip"
if (Test-Path $zipPath) { Remove-Item $zipPath }
# Uma entrada por vez, com "/" nos nomes: o Compress-Archive do PowerShell 5.1 usa "\".
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open($zipPath, 'Create')
try {
    foreach ($k in $itens.Keys) {
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $itens[$k], $k, 'Optimal')
    }
} finally { $zip.Dispose() }
$itens.Keys
Get-Item $zipPath | Format-Table Name, Length
