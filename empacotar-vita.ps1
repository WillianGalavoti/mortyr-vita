# Monta release\mortyr.vpk (docs\12-vita.md). Nenhum dado nem arte do jogo entra no pacote.
# Precisa de VITASDK apontando para o VitaSDK (padrao: a pasta vitasdk\ daqui) e do cargo-vita no PATH.
# Uso: powershell -ExecutionPolicy Bypass -File empacotar-vita.ps1
$ErrorActionPreference = 'Stop'
$raiz = $PSScriptRoot
. (Join-Path $raiz 'empacotar-comum.ps1')
if (-not $env:VITASDK) { $env:VITASDK = Join-Path $raiz 'vitasdk' }
if (-not (Test-Path (Join-Path $env:VITASDK 'bin'))) { throw "VitaSDK nao encontrado em $env:VITASDK (docs\12-vita.md)" }
$env:VITASDK = $env:VITASDK -replace '\\', '/'
$env:PATH = "$env:VITASDK/bin;$env:PATH"
# O cargo-vita monta o PATH ao jeito do Linux: o caminho completo do ligador dispensa isso.
$env:CARGO_TARGET_ARMV7_SONY_VITA_NEWLIBEABIHF_LINKER = "$env:VITASDK/bin/arm-vita-eabi-gcc.exe"
$env:CARGO_TARGET_DIR = Join-Path $raiz 'target\vita'
$env:RUSTFLAGS = Get-RemapFlags
Push-Location (Join-Path $raiz 'mortyr-pc')
try {
    cargo +nightly vita build vpk --release
    if ($LASTEXITCODE -ne 0) { throw 'build do Vita falhou' }
} finally { Pop-Location }
$out = (New-Item -ItemType Directory -Force (Join-Path $raiz 'release')).FullName
# O .vpk do cargo-vita sai com "\" nos nomes quando feito no Windows, e o Vita so entende "/".
# Por isso o pacote e montado aqui, com o destino de cada arquivo escrito com "/".
$rel = Join-Path $env:CARGO_TARGET_DIR 'armv7-sony-vita-newlibeabihf\release'
$assets = Join-Path $raiz 'mortyr-pc\vita'
$itens = [ordered]@{}
foreach ($f in Get-ChildItem $assets -Recurse -File) {
    $itens[($f.FullName.Substring($assets.Length + 1) -replace '\\', '/')] = $f.FullName
}
$lic = Get-LicenseFiles 'nightly'
foreach ($k in $lic.Keys) { $itens[$k] = $lic[$k] }
$itens['LEIA-ME.txt'] = Join-Path $raiz 'mortyr-pc\vita-LEIA-ME.txt'
$vpk = Join-Path $out 'mortyr.vpk'
$packArgs = @('-s', (Join-Path $rel 'mortyr-pc.sfo'), '-b', (Join-Path $rel 'mortyr-pc.self'))
foreach ($k in $itens.Keys) { $packArgs += @('-a', "$($itens[$k])=$k") }
if (Test-Path $vpk) { Remove-Item $vpk }
& "$env:VITASDK/bin/vita-pack-vpk.exe" @packArgs $vpk
if ($LASTEXITCODE -ne 0) { throw 'vita-pack-vpk falhou' }
# Confere os nomes dentro do pacote.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($vpk)
try { $nomes = @($zip.Entries | ForEach-Object { $_.FullName }) } finally { $zip.Dispose() }
$esperado = @('sce_sys/param.sfo', 'eboot.bin') + @($itens.Keys)
if (Compare-Object $esperado $nomes) { throw "lista de arquivos errada no vpk: $($nomes -join ', ')" }
$nomes
Get-Item $vpk | Format-Table Name, Length
