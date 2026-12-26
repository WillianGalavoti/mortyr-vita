# Funcoes usadas por empacotar.ps1 e empacotar-vita.ps1.

# "1.1.0" -> "1.1"
function Get-ShortVersion {
    $m = Select-String -Path (Join-Path $PSScriptRoot 'Cargo.toml') -Pattern '^version = "(\d+\.\d+)' | Select-Object -First 1
    $m.Matches[0].Groups[1].Value
}

# Tira do executavel os caminhos da maquina que compila (mensagens de panico).
function Get-RemapFlags {
    $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
    $rustup = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE '.rustup' }
    "--remap-path-prefix=$PSScriptRoot=mortyr --remap-path-prefix=$cargo=cargo --remap-path-prefix=$rustup=rustup"
}

# Licencas que acompanham os pacotes: nome no pacote -> arquivo.
function Get-LicenseFiles([string]$toolchain) {
    $l = [ordered]@{
        'LICENSE.txt' = Join-Path $PSScriptRoot 'LICENSE'
        'THIRD-PARTY-LICENSES.md' = Join-Path $PSScriptRoot 'THIRD-PARTY-LICENSES.md'
    }
    foreach ($f in Get-ChildItem (Join-Path $PSScriptRoot 'licenses') -File) { $l["licenses/$($f.Name)"] = $f.FullName }
    # Avisos da biblioteca padrao do Rust, como vem no toolchain.
    $std = Join-Path (rustc "+$toolchain" --print sysroot) 'share\doc\rust\COPYRIGHT-library.html'
    if (-not (Test-Path $std)) { throw "falta $std (rustup component add rust-docs)" }
    $l['licenses/rust-std.html'] = $std
    $l
}
