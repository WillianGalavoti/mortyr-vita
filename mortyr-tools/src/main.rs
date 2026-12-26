//! mortyr-tools: listar, extrair e converter recursos do MAIN.HAL.
//!
//! Nunca escreve dentro de `CD-original` nem na pasta do pacote aberto.

mod obj;

use mortyr_formats::{Bmp8, HalArchive, HalDir, HalEntry, Level, LevelIndex, ObbKind, ObbModel, Palette};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

const DEFAULT_HAL: &str = "MAIN.HAL";
const DEFAULT_OUT: &str = "extraido";
const PROTECTED_DIR: &str = "CD-original";

const USAGE: &str = "\
mortyr-tools <comando> [opcoes]

Comandos:
  list     [FILTRO...]          lista indice, nome, tamanho, dir (tipo) e offset
  extract  NOME... | --all      extrai arquivos (bytes originais)
  png      NOME... | --all      converte BMP 8 bpp em PNG
  check                         confere o layout do pacote
  obj      ETAPA... | --all     exporta niveis (etapas do ICE.STD) para OBJ+MTL+PNG
  modelo   NOME... | --all      exporta um quadro de modelos .OBB para OBJ+MTL+PNG
  nivel    ETAPA                resumo de um nivel (faces, voxels, texturas)

Opcoes:
  --hal CAMINHO     pacote (padrao: $MORTYR_MAIN_HAL ou MAIN.HAL na pasta atual)
  --out PASTA       saida (padrao: extraido)
  --dir N           so entradas do diretorio virtual N (0..8)
  --flat            sem subpastas por diretorio virtual
  --pal NOME.PAL    (png) usa esta paleta do pacote em vez da paleta do BMP
  --escala F        (obj, modelo) unidades OBJ por unidade do motor (padrao 1/128)
  --quadro N        (modelo) quadro exportado; aceita fracao (padrao 0)
  --skin N          (modelo) skin usada no material (padrao 0)
  --sem-especiais   (obj) omite faces com codigo de textura especial (>= 1000)
  --sem-espelhar    (obj, modelo) exporta x,y,z sem espelhar (o jogo mostra o mundo espelhado; ver docs/03-mapas.md)

FILTRO/NOME aceitam * e ? e nao distinguem maiusculas (ex.: \"obra01*.bmp\").
";

struct Opts {
    cmd: String,
    names: Vec<String>,
    all: bool,
    hal: PathBuf,
    out: PathBuf,
    dir: Option<u32>,
    flat: bool,
    pal: Option<String>,
    scale: f32,
    skip_special: bool,
    mirror: bool,
    frame: f32,
    skin: usize,
}

fn parse_args() -> Result<Opts, String> {
    let mut args = std::env::args().skip(1);
    let cmd = args.next().ok_or_else(|| USAGE.to_string())?;
    if cmd == "-h" || cmd == "--help" || cmd == "help" {
        return Err(USAGE.to_string());
    }
    let mut o = Opts {
        cmd,
        names: Vec::new(),
        all: false,
        hal: std::env::var_os("MORTYR_MAIN_HAL").map(PathBuf::from).unwrap_or_else(|| DEFAULT_HAL.into()),
        out: DEFAULT_OUT.into(),
        dir: None,
        flat: false,
        pal: None,
        scale: 1.0 / 128.0,
        skip_special: false,
        mirror: true,
        frame: 0.0,
        skin: 0,
    };
    while let Some(a) = args.next() {
        let mut val = |name: &str| args.next().ok_or_else(|| format!("{name} precisa de um valor"));
        match a.as_str() {
            "--all" => o.all = true,
            "--flat" => o.flat = true,
            "--sem-especiais" => o.skip_special = true,
            "--sem-espelhar" => o.mirror = false,
            "--escala" => {
                let v = val("--escala")?;
                o.scale = parse_scale(&v).ok_or_else(|| format!("--escala invalida: {v}"))?;
            }
            "--quadro" => {
                let v = val("--quadro")?;
                o.frame = v.parse().ok().filter(|f: &f32| f.is_finite() && *f >= 0.0).ok_or_else(|| format!("--quadro invalido: {v}"))?;
            }
            "--skin" => o.skin = val("--skin")?.parse().map_err(|_| "--skin espera um numero".to_string())?,
            "--hal" => o.hal = val("--hal")?.into(),
            "--out" => o.out = val("--out")?.into(),
            "--pal" => o.pal = Some(val("--pal")?),
            "--dir" => o.dir = Some(val("--dir")?.parse().map_err(|_| "--dir espera um numero".to_string())?),
            s if s.starts_with("--") => return Err(format!("opcao desconhecida: {s}\n\n{USAGE}")),
            _ => o.names.push(a),
        }
    }
    Ok(o)
}

fn main() -> ExitCode {
    let o = match parse_args() {
        Ok(o) => o,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    match run(&o) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}

type Res<T> = Result<T, Box<dyn std::error::Error>>;

fn run(o: &Opts) -> Res<()> {
    let mut hal = HalArchive::open(&o.hal).map_err(|e| format!("{}: {e}", o.hal.display()))?;
    match o.cmd.as_str() {
        "list" => cmd_list(&hal, o),
        "check" => cmd_check(&hal),
        "extract" => cmd_extract(&mut hal, o),
        "png" => cmd_png(&mut hal, o),
        "obj" => cmd_obj(&mut hal, o),
        "modelo" => cmd_model(&mut hal, o),
        "nivel" => cmd_level_info(&mut hal, o),
        c => Err(format!("comando desconhecido: {c}\n\n{USAGE}").into()),
    }
}

/// Entradas escolhidas por nome/padrao, --all e --dir.
fn select<'a>(hal: &'a HalArchive<impl io::Read + io::Seek>, o: &Opts, require: bool) -> Res<Vec<&'a HalEntry>> {
    if require && !o.all && o.names.is_empty() {
        return Err("informe NOME... ou --all".into());
    }
    let mut out = Vec::new();
    for e in hal.entries() {
        if let Some(d) = o.dir {
            if e.dir.as_u32() != d {
                continue;
            }
        }
        if o.names.is_empty() || o.names.iter().any(|p| glob_match(p, &e.name)) {
            out.push(e);
        }
    }
    // Avisa sobre nomes literais que nao existem.
    for p in &o.names {
        if !p.contains(['*', '?']) && !out.iter().any(|e| e.name.eq_ignore_ascii_case(p)) {
            eprintln!("aviso: {p} nao encontrado");
        }
    }
    Ok(out)
}

fn cmd_list(hal: &HalArchive<impl io::Read + io::Seek>, o: &Opts) -> Res<()> {
    let sel = select(hal, o, false)?;
    let stdout = io::stdout();
    let mut w = BufWriter::new(stdout.lock());
    writeln!(w, "{:>5}  {:<16} {:>11}  {:<18} {:>10}", "idx", "nome", "bytes", "dir (tipo)", "offset")?;
    let mut total = 0u64;
    for e in &sel {
        writeln!(w, "{:>5}  {:<16} {:>11}  {:<18} {:>10}", e.index, e.name, e.size, e.dir.to_string(), e.offset)?;
        total += e.size as u64;
    }
    writeln!(w, "{} entradas, {} bytes", sel.len(), total)?;
    Ok(())
}

fn cmd_check(hal: &HalArchive<impl io::Read + io::Seek>) -> Res<()> {
    let r = hal.validate();
    println!("entradas:            {}", hal.len());
    println!("tamanho do arquivo:  {}", r.file_len);
    println!("inicio dos dados:    {}", r.data_start);
    println!("fim dos dados:       {}", r.data_end);
    println!("lacunas:             {}", r.gaps.len());
    println!("sobreposicoes:       {}", r.overlaps.len());
    println!("nomes repetidos:     {:?}", r.duplicate_names);
    println!("campo +0x0C != 0:    {}", r.nonzero_reserved.len());
    let mut per_dir = std::collections::BTreeMap::<u32, (usize, u64)>::new();
    for e in hal.entries() {
        let s = per_dir.entry(e.dir.as_u32()).or_default();
        s.0 += 1;
        s.1 += e.size as u64;
    }
    for (d, (n, b)) in per_dir {
        println!("  dir {:<18} {:>5} arquivos {:>11} bytes", HalDir::from_u32(d).to_string(), n, b);
    }
    println!("contiguo: {}", if r.is_contiguous() { "SIM" } else { "NAO" });
    if r.is_contiguous() && r.duplicate_names.is_empty() {
        Ok(())
    } else {
        Err("layout inesperado".into())
    }
}

fn cmd_extract(hal: &mut HalArchive<impl io::Read + io::Seek>, o: &Opts) -> Res<()> {
    guard_output(&o.out, &o.hal)?;
    let sel: Vec<HalEntry> = select(hal, o, true)?.into_iter().cloned().collect();
    let mut bytes = 0u64;
    for e in &sel {
        let dest = dest_path(&o.out, e, o.flat, None)?;
        fs::create_dir_all(dest.parent().unwrap())?;
        let mut src = hal.open_entry(e)?;
        let mut f = BufWriter::new(File::create(&dest)?);
        let n = io::copy(&mut src, &mut f)?;
        f.flush()?;
        if n != e.size as u64 {
            return Err(format!("{}: copiados {n} de {} bytes", e.name, e.size).into());
        }
        bytes += n;
    }
    println!("{} arquivos, {} bytes extraidos em {}", sel.len(), bytes, o.out.display());
    Ok(())
}

fn cmd_png(hal: &mut HalArchive<impl io::Read + io::Seek>, o: &Opts) -> Res<()> {
    guard_output(&o.out, &o.hal)?;
    let pal = match &o.pal {
        Some(n) => {
            let e = hal.find(n).ok_or_else(|| format!("paleta {n} nao encontrada"))?.clone();
            Some(Palette::from_pal(&hal.read(&e)?).ok_or_else(|| format!("{n} nao tem 768 bytes"))?)
        }
        None => None,
    };
    let sel: Vec<HalEntry> = select(hal, o, true)?
        .into_iter()
        .filter(|e| e.extension().eq_ignore_ascii_case("BMP"))
        .cloned()
        .collect();
    let base = o.out.join("png");
    let mut ok = 0;
    let mut failed = 0;
    for e in &sel {
        let data = hal.read(e)?;
        let bmp = match Bmp8::parse(&data) {
            Ok(b) => b,
            Err(err) => {
                eprintln!("{}: {err}", e.name);
                failed += 1;
                continue;
            }
        };
        let dest = dest_path(&base, e, o.flat, Some("png"))?;
        fs::create_dir_all(dest.parent().unwrap())?;
        write_png(&dest, bmp.width, bmp.height, &bmp.to_rgb(pal.as_ref()))?;
        ok += 1;
    }
    println!("{ok} PNG gravados em {} ({failed} falhas)", base.display());
    if failed > 0 {
        Err("algumas imagens falharam".into())
    } else {
        Ok(())
    }
}

/// Etapas pedidas: numeros explicitos ou --all (1..=42).
fn stage_list(o: &Opts) -> Res<Vec<i32>> {
    if o.all {
        return Ok((1..=42).collect());
    }
    if o.names.is_empty() {
        return Err("informe ETAPA... ou --all".into());
    }
    o.names
        .iter()
        .map(|s| s.parse::<i32>().map_err(|_| format!("etapa invalida: {s}").into()))
        .collect()
}

fn cmd_obj(hal: &mut HalArchive<impl io::Read + io::Seek>, o: &Opts) -> Res<()> {
    guard_output(&o.out, &o.hal)?;
    let index = LevelIndex::load(hal)?;
    let opt = obj::ObjOptions { scale: o.scale, skip_special: o.skip_special, mirror: o.mirror };
    for n in stage_list(o)? {
        let lvl = Level::load(hal, &index, n)?;
        let dir = o.out.join("obj").join(format!("nivel{n:02}"));
        let r = obj::export_level(hal, &lvl, &dir, &opt)?;
        println!(
            "etapa {n:>2}: {} faces, {} texturas -> {} (orfas {}, degeneradas {})",
            r.faces,
            r.textures,
            r.obj_path.display(),
            r.skipped_orphans,
            r.skipped_degenerate
        );
    }
    Ok(())
}

fn cmd_model(hal: &mut HalArchive<impl io::Read + io::Seek>, o: &Opts) -> Res<()> {
    guard_output(&o.out, &o.hal)?;
    let sel: Vec<HalEntry> = select(hal, o, true)?
        .into_iter()
        .filter(|e| e.extension().eq_ignore_ascii_case("OBB"))
        .cloned()
        .collect();
    let opt = obj::ObjOptions { scale: o.scale, skip_special: false, mirror: o.mirror };
    for e in &sel {
        let data = hal.read(e)?;
        if ObbKind::of(&data) != Some(ObbKind::Mors) {
            eprintln!("{}: nao e MORS, ignorado", e.name);
            continue;
        }
        let m = ObbModel::parse(&data).map_err(|err| format!("{}: {err}", e.name))?;
        if o.frame as usize >= m.frame_count() {
            eprintln!("{}: so tem {} quadros, ignorado", e.name, m.frame_count());
            continue;
        }
        let stem = dest_path(&o.out.join("obj").join("modelos"), e, true, None)?.with_extension("");
        let path = obj::export_model(&e.name, &m, o.frame, o.skin, &stem, &opt)?;
        println!(
            "{}: {} vertices, {} faces, {} quadros, {} skins -> {}",
            e.name,
            m.verts_per_frame,
            m.faces.len(),
            m.frame_count(),
            m.skins,
            path.display()
        );
    }
    Ok(())
}

fn cmd_level_info(hal: &mut HalArchive<impl io::Read + io::Seek>, o: &Opts) -> Res<()> {
    let index = LevelIndex::load(hal)?;
    for n in stage_list(o)? {
        let l = Level::load(hal, &index, n)?;
        let top = l.vox.voxels.iter().filter(|v| v.is_top_level()).count();
        println!("etapa {n}: {} / {} / {}", l.stage.map_file, l.stage.vox_file, l.stage.poz_file);
        println!("  MAPA v{}: {} faces, {} extras", l.map.version, l.map.faces.len(), l.map.extras.len());
        println!(
            "  VOXA v{}: {} voxels ({} de primeiro nivel), {} registros16, sobra {} bytes",
            l.vox.version,
            l.vox.voxels.len(),
            top,
            l.vox.records16.len(),
            l.vox.trailing
        );
        println!(
            "  POZ {}: {} registros, {} objetos, inicio {:?}",
            l.poz.header.tag_str(),
            l.poz.entries.len(),
            l.poz.objects.len(),
            l.poz.player_start()
        );
        match &l.lam {
            Some(lam) => println!("  LAM: {} faces, {} palavras, {} blocos de chuva", lam.face_count(), lam.words.len(), lam.rain_blocks),
            None => println!("  LAM: ausente"),
        }
        println!("  texturas: blok {} ({} atlas)", l.stage.texture_block, l.atlases.len());
    }
    Ok(())
}

fn parse_scale(s: &str) -> Option<f32> {
    let v = match s.split_once('/') {
        Some((a, b)) => a.trim().parse::<f32>().ok()? / b.trim().parse::<f32>().ok()?,
        None => s.parse().ok()?,
    };
    (v.is_finite() && v > 0.0).then_some(v)
}

fn write_png(path: &Path, w: u32, h: u32, rgb: &[u8]) -> Res<()> {
    let f = BufWriter::new(File::create(path)?);
    let mut enc = png::Encoder::new(f, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(rgb)?;
    Ok(())
}

/// out/<dir virtual>/NOME (ou out/NOME com --flat), com extensao trocada se pedido.
fn dest_path(out: &Path, e: &HalEntry, flat: bool, new_ext: Option<&str>) -> Res<PathBuf> {
    // Nomes vem do pacote: so aceita um nome de arquivo simples.
    let name = Path::new(&e.name);
    if name.components().count() != 1 || !matches!(name.components().next(), Some(Component::Normal(_))) {
        return Err(format!("nome de arquivo inseguro no pacote: {:?}", e.name).into());
    }
    let mut p = out.to_path_buf();
    if !flat {
        match e.dir.path() {
            Some(d) => p.push(d),
            None => p.push(format!("dir{}", e.dir.as_u32())),
        }
    }
    p.push(name);
    if let Some(x) = new_ext {
        let mut s = p.into_os_string();
        s.push(".");
        s.push(x);
        p = s.into();
    }
    Ok(p)
}

/// Recusa saida dentro de qualquer pasta CD-original ou na pasta do pacote.
fn guard_output(out: &Path, hal: &Path) -> Res<()> {
    let abs_out = absolute(out)?;
    if abs_out
        .components()
        .any(|c| matches!(c, Component::Normal(s) if s.to_string_lossy().eq_ignore_ascii_case(PROTECTED_DIR)))
    {
        return Err(format!("recusado: {} esta dentro de {PROTECTED_DIR}", abs_out.display()).into());
    }
    if let Some(hal_dir) = absolute(hal)?.parent() {
        let a = abs_out.to_string_lossy().to_ascii_lowercase();
        let h = hal_dir.to_string_lossy().to_ascii_lowercase();
        if a == h || a.starts_with(&(h.clone() + "\\")) || a.starts_with(&(h + "/")) {
            return Err(format!("recusado: {} esta na pasta do pacote", abs_out.display()).into());
        }
    }
    Ok(())
}

fn absolute(p: &Path) -> io::Result<PathBuf> {
    // Resolve links se o caminho ja existir; senao usa o caminho absoluto lexico.
    match fs::canonicalize(p) {
        Ok(c) => Ok(strip_verbatim(c)),
        Err(_) => std::path::absolute(p),
    }
}

fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p,
    }
}

/// Glob simples (* e ?), sem distinguir maiusculas.
fn glob_match(pat: &str, name: &str) -> bool {
    let p: Vec<u8> = pat.bytes().map(|b| b.to_ascii_uppercase()).collect();
    let n: Vec<u8> = name.bytes().map(|b| b.to_ascii_uppercase()).collect();
    let (mut pi, mut ni) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ni < n.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globbing() {
        assert!(glob_match("obra01*.bmp", "OBRA0123.BMP"));
        assert!(glob_match("*.WAV", "x.wav"));
        assert!(glob_match("ZMAP0?.ANT", "zmap07.ant"));
        assert!(!glob_match("ZMAP0?.ANT", "zmap17.ant"));
        assert!(glob_match("*", "A"));
    }

    #[test]
    fn guard_blocks_cd_original() {
        let hal = Path::new(r"G:\x\CD-original\Data\MAIN.HAL");
        assert!(guard_output(Path::new(r"G:\x\CD-original\out"), hal).is_err());
        assert!(guard_output(Path::new(r"G:\x\cd-ORIGINAL"), hal).is_err());
        assert!(guard_output(Path::new(r"G:\y\Data"), Path::new(r"G:\y\Data\MAIN.HAL")).is_err());
        assert!(guard_output(Path::new(r"G:\x\extraido"), hal).is_ok());
    }
}
