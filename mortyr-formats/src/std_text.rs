//! Leitura dos scripts `.STD` de configuracao usados pelos mapas:
//! `TXTAB.STD` (texturas por bloco) e `ICE.STD` (arquivos de cada etapa).
//!
//! Os `.STD` sao texto (cp1250 nos comentarios) com um comando por linha e
//! comentarios `//`. Aqui so interpretamos os comandos necessarios para montar
//! um nivel; o resto e ignorado.

use std::collections::BTreeMap;

/// Tokens de cada linha nao vazia, sem comentarios.
fn lines(data: &[u8]) -> impl Iterator<Item = Vec<String>> + '_ {
    data.split(|&b| b == b'\n').filter_map(|raw| {
        let line: String = raw.iter().map(|&b| b as char).collect();
        let line = match line.find("//") {
            Some(i) => &line[..i],
            None => &line[..],
        };
        // "comando = valor" e "comando valor" sao equivalentes.
        let toks: Vec<String> = line.split_whitespace().filter(|s| *s != "=").map(|s| s.to_string()).collect();
        (!toks.is_empty()).then_some(toks)
    })
}

fn int(s: &str) -> Option<i32> {
    s.parse().ok()
}

/// Um atlas declarado por `mipmapa` (4 nomes) ou `tekstura` (1 nome).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasDecl {
    /// Nomes como no arquivo: [nivel B (128), nivel A (256), C, D].
    pub files: Vec<String>,
    /// Material de cada quadrante (`material q nome`).
    pub materials: [Option<String>; 4],
}

impl AtlasDecl {
    /// Arquivo de 256x256 que o exe carrega (segundo nome do `mipmapa`).
    pub fn main_file(&self) -> &str {
        self.files.get(1).or_else(|| self.files.first()).map(|s| s.as_str()).unwrap_or("")
    }
}

/// Primeiro codigo de textura especial: a face com codigo `1000 + slot` usa a
/// textura que o `set_*_data` do bloco gravou no slot.
pub const SPECIAL_BASE: i32 = 1000;

/// Efeito de um slot especial, pelo comando `set_*_data` que o preenche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpecialKind {
    Szyba,       // vidro
    Film,        // tela com animacao (8 quadros 128x64)
    Klaws,       // painel eletronico
    Podloga,     // piso de objetos moveis
    Swiatlo,     // luz
    Rusztowanie, // andaime / grade
    Woda,        // agua
    Niebo,       // ceu
    Wentyl,      // ventilador
    Plakat,      // cartaz
    Okno,        // janela
    Kwas,        // acido
    Lawa,        // lava
    Lustro,      // espelho
    SzybaPanc,   // vidro blindado
}

impl SpecialKind {
    pub const ALL: [SpecialKind; 15] = [
        SpecialKind::Szyba,
        SpecialKind::Film,
        SpecialKind::Klaws,
        SpecialKind::Podloga,
        SpecialKind::Swiatlo,
        SpecialKind::Rusztowanie,
        SpecialKind::Woda,
        SpecialKind::Niebo,
        SpecialKind::Wentyl,
        SpecialKind::Plakat,
        SpecialKind::Okno,
        SpecialKind::Kwas,
        SpecialKind::Lawa,
        SpecialKind::Lustro,
        SpecialKind::SzybaPanc,
    ];

    /// Comando que preenche o slot `k` (codigo de face 1000 + k).
    pub fn for_slot(k: u8) -> Option<SpecialKind> {
        Self::ALL.into_iter().find(|kind| kind.slots().iter().any(|&(s, _)| s == k))
    }

    pub fn command(self) -> &'static str {
        use SpecialKind::*;
        match self {
            Szyba => "set_szyba_data",
            Film => "set_film_data",
            Klaws => "set_klaws_data",
            Podloga => "set_podloga_data",
            Swiatlo => "set_swiatlo_data",
            Rusztowanie => "set_rusztowanie_data",
            Woda => "set_woda_data",
            Niebo => "set_niebo_data",
            Wentyl => "set_wentyl_data",
            Plakat => "set_plakat_data",
            Okno => "set_okno_data",
            Kwas => "set_kwas_data",
            Lawa => "set_lawa_data",
            Lustro => "set_lustro_data",
            SzybaPanc => "set_szyba_panc_data",
        }
    }

    /// Slots preenchidos pelo comando e se o slot usa o argumento `N`
    /// (codigo = 4*atlas + N) ou o inicio do atlas (+1 em alguns slots), como em 0x4879a0.
    fn slots(self) -> &'static [(u8, SlotBase)] {
        use SlotBase::*;
        use SpecialKind::*;
        match self {
            Szyba => &[(2, Arg)],
            Film => &[(3, Atlas0), (20, Atlas0)],
            Klaws => &[(4, Atlas0), (5, Atlas1), (6, Atlas0), (7, Atlas1)],
            Podloga => &[(8, Arg), (16, Arg), (17, Arg), (18, Arg)],
            Swiatlo => &[(9, Atlas0)],
            Rusztowanie => &[(10, Atlas0)],
            Woda => &[(11, Arg), (21, Arg), (22, Arg), (23, Arg), (24, Arg)],
            Niebo => &[(12, Atlas0), (19, Atlas0), (37, Atlas0)],
            Wentyl => &[(13, Arg), (14, Arg)],
            Plakat => &[(15, Arg)],
            Okno => &[(25, Arg)],
            Kwas => &[(26, Arg), (27, Arg), (28, Arg), (29, Arg), (30, Arg)],
            Lawa => &[(31, Arg), (32, Arg), (33, Arg), (34, Arg), (35, Arg)],
            Lustro => &[(36, Arg)],
            SzybaPanc => &[(38, Arg)],
        }
    }

    fn from_command(c: &str) -> Option<SpecialKind> {
        use SpecialKind::*;
        [Szyba, Film, Klaws, Podloga, Swiatlo, Rusztowanie, Woda, Niebo, Wentyl, Plakat, Okno, Kwas, Lawa, Lustro, SzybaPanc]
            .into_iter()
            .find(|k| k.command() == c)
    }
}

#[derive(Debug, Clone, Copy)]
enum SlotBase {
    /// 4 * atlas + argumento do comando.
    Arg,
    /// 4 * atlas (quadrante 0).
    Atlas0,
    /// 4 * atlas + 1.
    Atlas1,
}

/// Slot especial resolvido: qual textura normal e qual efeito.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecialSlot {
    pub kind: SpecialKind,
    /// Codigo normal (4*atlas + quadrante) da textura usada.
    pub texture: i32,
}

#[derive(Debug, Clone, Default)]
pub struct TxTab {
    pub blocks: BTreeMap<i32, Vec<AtlasDecl>>,
    /// Slots especiais por bloco (indice = codigo - 1000).
    pub specials: BTreeMap<i32, BTreeMap<u8, SpecialSlot>>,
}

impl TxTab {
    pub fn parse(data: &[u8]) -> TxTab {
        let mut tab = TxTab::default();
        let mut current: Option<i32> = None;
        for t in lines(data) {
            match t[0].as_str() {
                "blok" => {
                    current = t.get(1).and_then(|s| int(s));
                    if let Some(b) = current {
                        tab.blocks.entry(b).or_default();
                    }
                }
                "mipmapa" | "tekstura" => {
                    if let Some(b) = current {
                        let n = if t[0] == "mipmapa" { 4 } else { 1 };
                        let files = t.iter().skip(1).take(n).cloned().collect();
                        tab.blocks.get_mut(&b).unwrap().push(AtlasDecl { files, materials: Default::default() });
                    }
                }
                "material" => {
                    if let (Some(b), Some(q)) = (current, t.get(1).and_then(|s| int(s))) {
                        if let Some(a) = tab.blocks.get_mut(&b).and_then(|v| v.last_mut()) {
                            if (0..4).contains(&q) {
                                a.materials[q as usize] = t.get(2).cloned();
                            }
                        }
                    }
                }
                "end" | "eof" => break,
                cmd => {
                    if let (Some(b), Some(kind)) = (current, SpecialKind::from_command(cmd)) {
                        let n_atlas = tab.blocks.get(&b).map_or(0, |v| v.len()) as i32;
                        if n_atlas > 0 {
                            let base = 4 * (n_atlas - 1);
                            let arg = t.get(1).and_then(|s| int(s)).unwrap_or(0);
                            let slots = tab.specials.entry(b).or_default();
                            for &(slot, how) in kind.slots() {
                                let texture = match how {
                                    SlotBase::Arg => base + arg,
                                    SlotBase::Atlas0 => base,
                                    SlotBase::Atlas1 => base + 1,
                                };
                                slots.insert(slot, SpecialSlot { kind, texture });
                            }
                        }
                    }
                }
            }
        }
        tab
    }

    /// Resolve um codigo especial (>= 1000) do bloco `block`.
    pub fn special(&self, block: i32, code: i32) -> Option<SpecialSlot> {
        let slot = u8::try_from(code - SPECIAL_BASE).ok()?;
        self.specials.get(&block)?.get(&slot).copied()
    }

    /// Valor que o jogo usa de fato: a tabela de slots (0x4f0c54) comeca zerada
    /// e nao e limpa entre niveis; um slot que o bloco nao define fica com o
    /// valor 0 (textura 0 = atlas 0, quadrante 0) numa partida que nao passou
    /// por outro bloco que o defina. Ex.: codigo 1038 no nivel 4. [DERIVADO]
    pub fn special_or_default(&self, block: i32, code: i32) -> Option<SpecialSlot> {
        self.special(block, code).or_else(|| {
            let slot = u8::try_from(code - SPECIAL_BASE).ok()?;
            Some(SpecialSlot { kind: SpecialKind::for_slot(slot)?, texture: 0 })
        })
    }

    pub fn block(&self, n: i32) -> Option<&[AtlasDecl]> {
        self.blocks.get(&n).map(|v| v.as_slice())
    }
}

/// Um material do `TXMAT.STD`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Material {
    /// `boh_krok_tarcie`: aceleracao do jogador no piso.
    pub friction: i32,
    /// `kruchosc`: quebra com um tiro.
    pub fragile: bool,
    /// `glos_stopa_lewa` e `glos_stopa_prawa`; -1 = som padrao.
    pub steps: [i32; 2],
    /// `kolizja_mur tipo som`: som de cada tipo de tiro na parede.
    pub impact: [i32; 8],
}

impl Default for Material {
    fn default() -> Self {
        Material { friction: 2, fragile: false, steps: [-1; 2], impact: [-1; 8] }
    }
}

/// `TXMAT.STD`: propriedades de cada material de parede e piso.
#[derive(Debug, Clone, Default)]
pub struct TxMat {
    /// Na ordem do arquivo; o primeiro vale para quem nao declara material.
    pub materials: Vec<Material>,
    names: BTreeMap<String, usize>,
}

impl TxMat {
    pub fn parse(data: &[u8]) -> TxMat {
        let mut out = TxMat::default();
        for t in lines(data) {
            let n = |i: usize| t.get(i).and_then(|s| int(s));
            if t[0] == "material" {
                if let Some(name) = t.get(2) {
                    out.names.insert(name.to_ascii_lowercase(), out.materials.len());
                    out.materials.push(Material::default());
                }
                continue;
            }
            let (Some(m), Some(v)) = (out.materials.last_mut(), n(1)) else { continue };
            match t[0].as_str() {
                "boh_krok_tarcie" => m.friction = v,
                "kruchosc" => m.fragile = v != 0,
                "glos_stopa_lewa" => m.steps[0] = v,
                "glos_stopa_prawa" => m.steps[1] = v,
                "kolizja_mur" => {
                    if let (Some(slot), Some(sound)) = (m.impact.get_mut(v.max(0) as usize), n(2)) {
                        *slot = sound;
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Indice em [`TxMat::materials`]; 0 se o nome nao existe.
    pub fn index(&self, material: Option<&str>) -> usize {
        material.and_then(|m| self.names.get(&m.to_ascii_lowercase()).copied()).unwrap_or(0)
    }
}

/// Uma etapa (`etap N`) do `ICE.STD`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stage {
    pub number: i32,
    /// `sciany`: arquivos MAPA e VOXA.
    pub map_file: String,
    pub vox_file: String,
    /// `tekstury`: numero do `blok` no TXTAB.
    pub texture_block: i32,
    /// `pozycje`: arquivo POZ.
    pub poz_file: String,
    /// `model_nieba`: tipo de ceu (ultimo valor declarado).
    pub sky_model: Option<i32>,
    /// `kolory_nieba`: as duas pontas do gradiente, em R, G, B (no arquivo B, G, R).
    pub sky_colors: Option<[[u8; 3]; 2]>,
    /// `info_data`: ZINF proprio da etapa (padrao ZINF.STD).
    pub info_file: Option<String>,
    /// `warunek ator item mensagem`: sem cumprir, a etapa nao termina.
    pub condition: Option<(i32, i32, String)>,
    /// `usun_zawartosc_kieszeni`: o jogador comeca sem nada.
    pub empty_pockets: bool,
    /// `gatunek_gry`: tipo (0 = um jogador) e titulo.
    pub kind: i32,
    pub title: String,
    /// `opad`: 0 nada, 1 neve, 2 chuva.
    pub weather: i32,
    /// `mgla_liniowa_dozwolona`: neblina que cresce com a distancia.
    pub linear_fog: bool,
    /// `zamglenie_powietrze`, em R, G, B (no arquivo B, G, R).
    pub air_fog: Option<[u8; 3]>,
    /// `glos N arquivo`: sons de ambiente da etapa.
    pub ambient: BTreeMap<i32, String>,
}

fn numbers(t: &[String]) -> Option<[u8; 3]> {
    let n = |i: usize| t.get(i).and_then(|s| int(s)).map(|v| v.clamp(0, 255) as u8);
    Some([n(1)?, n(2)?, n(3)?])
}

pub fn parse_stages(data: &[u8]) -> BTreeMap<i32, Stage> {
    let mut out = BTreeMap::new();
    let mut cur: Option<Stage> = None;
    for t in lines(data) {
        match t[0].as_str() {
            "etap" => {
                if let Some(s) = cur.take() {
                    out.insert(s.number, s);
                }
                if let Some(n) = t.get(1).and_then(|s| int(s)) {
                    cur = Some(Stage { number: n, ..Default::default() });
                }
            }
            "sciany" => {
                if let Some(s) = cur.as_mut() {
                    s.map_file = t.get(1).cloned().unwrap_or_default();
                    s.vox_file = t.get(2).cloned().unwrap_or_default();
                }
            }
            "tekstury" => {
                if let (Some(s), Some(n)) = (cur.as_mut(), t.get(1).and_then(|s| int(s))) {
                    s.texture_block = n;
                }
            }
            "pozycje" => {
                if let Some(s) = cur.as_mut() {
                    s.poz_file = t.get(1).cloned().unwrap_or_default();
                }
            }
            "model_nieba" => {
                if let (Some(s), Some(n)) = (cur.as_mut(), t.get(1).and_then(|s| int(s))) {
                    s.sky_model = Some(n);
                }
            }
            "kolory_nieba" => {
                if let (Some(s), Some([b, g, r]), Some([b2, g2, r2])) = (cur.as_mut(), numbers(&t), t.get(3..).and_then(numbers)) {
                    s.sky_colors = Some([[r, g, b], [r2, g2, b2]]);
                }
            }
            "opad" => {
                if let (Some(s), Some(n)) = (cur.as_mut(), t.get(1).and_then(|s| int(s))) {
                    s.weather = n;
                }
            }
            "mgla_liniowa_dozwolona" => {
                if let Some(s) = cur.as_mut() {
                    s.linear_fog = t.get(1).is_some_and(|v| v.eq_ignore_ascii_case("true") || int(v).is_some_and(|n| n != 0));
                }
            }
            "zamglenie_powietrze" => {
                if let (Some(s), Some([b, g, r])) = (cur.as_mut(), numbers(&t)) {
                    s.air_fog = Some([r, g, b]);
                }
            }
            "info_data" => {
                if let Some(s) = cur.as_mut() {
                    s.info_file = t.get(1).cloned();
                }
            }
            "usun_zawartosc_kieszeni" => {
                if let Some(s) = cur.as_mut() {
                    s.empty_pockets = true;
                }
            }
            "gatunek_gry" => {
                if let Some(s) = cur.as_mut() {
                    s.kind = t.get(1).and_then(|s| int(s)).unwrap_or(0);
                    s.title = t.get(2..).unwrap_or_default().join(" ");
                }
            }
            "warunek" => {
                if let (Some(s), Some(a), Some(b)) = (cur.as_mut(), t.get(1).and_then(|s| int(s)), t.get(2).and_then(|s| int(s))) {
                    s.condition = Some((a, b, t[3..].join(" ")));
                }
            }
            "glos" => {
                if let (Some(s), Some(n), Some(f)) = (cur.as_mut(), t.get(1).and_then(|s| int(s)), t.get(2)) {
                    s.ambient.insert(n, f.clone());
                }
            }
            "end" | "eof" => break,
            _ => {}
        }
    }
    if let Some(s) = cur {
        out.insert(s.number, s);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn txtab_blocks_atlases_materials() {
        let src = b" blok 0 // x\r\n mipmapa b1.bmp a1.bmp c1.bmp d1.bmp\r\n material 2 pedra\r\n tekstura t.bmp\r\nblok 03\r\n mipmapa b a c d\r\n";
        let t = TxTab::parse(src);
        let b0 = t.block(0).unwrap();
        assert_eq!(b0.len(), 2);
        assert_eq!(b0[0].main_file(), "a1.bmp");
        assert_eq!(b0[0].materials[2].as_deref(), Some("pedra"));
        assert_eq!(b0[1].main_file(), "t.bmp");
        assert_eq!(t.block(3).unwrap().len(), 1);
    }

    #[test]
    fn special_slots() {
        let src = b"blok 0\n mipmapa a b c d\n set_niebo_data\n mipmapa a b c d\n set_woda_data 2\n set_klaws_data\n";
        let t = TxTab::parse(src);
        assert_eq!(t.special(0, 1012), Some(SpecialSlot { kind: SpecialKind::Niebo, texture: 0 }));
        assert_eq!(t.special(0, 1011).unwrap().texture, 6);
        assert_eq!(t.special(0, 1023).unwrap().kind, SpecialKind::Woda);
        assert_eq!(t.special(0, 1005).unwrap().texture, 5);
        assert_eq!(t.special(0, 1038), None);
        assert_eq!(
            t.special_or_default(0, 1038),
            Some(SpecialSlot { kind: SpecialKind::SzybaPanc, texture: 0 })
        );
        assert_eq!(t.special(0, 1001), None);
    }

    #[test]
    fn stages() {
        let src = b"etap 1\n sciany = m1.ant v1.ant\n tekstury = 5\n pozycje = p1.ant 0\netap 2 // c\n sciany m2 v2\n opad = 2\n mgla_liniowa_dozwolona = TRUE\n zamglenie_powietrze 60 45 40\n kolory_nieba = 10 20 30 40 50 60\n";
        // Aceita com ou sem '=': o ICE.STD real usa '='.
        let s = parse_stages(src);
        assert_eq!(s.len(), 2);
        assert_eq!(s[&1].map_file, "m1.ant");
        assert_eq!(s[&1].vox_file, "v1.ant");
        assert_eq!(s[&1].texture_block, 5);
        assert_eq!(s[&1].poz_file, "p1.ant");
        assert_eq!(s[&2].map_file, "m2");
        assert_eq!((s[&1].weather, s[&1].linear_fog, s[&1].air_fog), (0, false, None));
        assert_eq!((s[&2].weather, s[&2].linear_fog, s[&2].air_fog), (2, true, Some([40, 45, 60])));
        assert_eq!((s[&1].sky_colors, s[&2].sky_colors), (None, Some([[30, 20, 10], [60, 50, 40]])));
    }
}
