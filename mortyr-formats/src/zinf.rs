//! `ZINF.STD`: tabela de animacoes e roteiro dos atores (docs/04-modelos.md).
//!
//! ```text
//! plik_anim = szczaw.obb  0  1         arquivo, numero da animacao, ator
//! aktor  1  20  1  1  1  2  szczaw_z_mauserem
//!   operacja 0                         // comentario com o nome da acao
//!     animacja_naprzod
//!       anim_nr 0  start 0  liczba_obr 48  add_x ..  szer_x ..  maska 5
//!     sternik
//!       szybkosc 6  utrata_energi 4 5 6  timeout 48 0  ...
//! ```
//!
//! `start` e `liczba_obr` estao em **meios quadros** do OBB: o jogo avanca um
//! por tique (0x450c00) e desenha o quadro `n / 2`, interpolado se `n` e impar.

use std::collections::BTreeMap;

/// Linha `plik_anim`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimFile {
    pub file: String,
    pub anim: i32,
    /// Ator que usa o modelo; -1 = nenhum, 0 = arma/efeito da primeira pessoa.
    pub actor: i32,
}

/// Um bloco `animacja_*` ou `krajobraz`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Animation {
    /// Palavra-chave que abriu o bloco (ex.: `animacja_naprzod`).
    pub kind: String,
    pub anim: i32,
    /// Primeiro meio quadro.
    pub start: i32,
    /// Duracao em meios quadros (= tiques).
    pub count: i32,
    /// Centro da caixa de colisao relativo ao objeto.
    pub add: [i32; 3],
    /// Metade da caixa de colisao.
    pub half: [i32; 3],
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Operation {
    pub number: i32,
    /// Comentario `//` da linha, em polones.
    pub comment: String,
    pub animations: Vec<Animation>,
    /// `szybkosc` do primeiro `sternik`/`ruch_obiektu`.
    pub speed: i32,
    /// `utrata_energi`: operacoes ao ser atingido (2) e ao morrer.
    pub on_damage: Option<[i32; 3]>,
    /// `timeout`: duracao e operacao seguinte.
    pub timeout: Option<[i32; 2]>,
    /// Tem `przedmiot` de 5 numeros: dispara/arremessa algo.
    pub shoots: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Actor {
    pub number: i32,
    pub energy: i32,
    /// Campos agressao, "podatnosc", cobertura, modo.
    pub fields: [i32; 4],
    pub name: String,
    pub operations: Vec<Operation>,
}

/// Nome de acao para mostrar na tela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionName {
    pub text: String,
    /// `true` quando o arquivo nao tem comentario e o nome foi deduzido.
    pub inferred: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Zinf {
    pub files: Vec<AnimFile>,
    pub actors: BTreeMap<i32, Actor>,
}

const ANIM_BLOCKS: [&str; 8] = [
    "animacja_naprzod",
    "animacja_bohatera",
    "animacja_ikony",
    "animacja_beczki",
    "animacja_kierunkowa",
    "animacja_szkielka",
    "animacja_wstecz",
    "krajobraz",
];

impl Zinf {
    pub fn parse(data: &[u8]) -> Zinf {
        let text: String = data.iter().map(|&b| if b < 128 { b as char } else { '?' }).collect();
        let mut z = Zinf::default();
        let mut cur: Option<Actor> = None;
        for line in text.lines() {
            let (code, comment) = line.split_once("//").unwrap_or((line, ""));
            let w: Vec<&str> = code.split(|c: char| c.is_whitespace() || c == '=').filter(|s| !s.is_empty()).collect();
            let Some(&first) = w.first() else { continue };
            if first == "rem" {
                continue;
            }
            if first == "eof" {
                break;
            }
            // `numer_animacji_ptak` e outras chaves globais nao interessam aqui.
            if first == "plik_anim" && w.len() >= 4 {
                if let (Ok(anim), Ok(actor)) = (w[2].parse(), w[3].parse()) {
                    z.files.push(AnimFile { file: w[1].to_ascii_uppercase(), anim, actor });
                }
                continue;
            }
            if first == "aktor" && w.len() >= 8 {
                if let Some(a) = cur.take() {
                    z.actors.insert(a.number, a);
                }
                let n = |i: usize| w[i].parse().unwrap_or(0);
                cur = Some(Actor {
                    number: n(1),
                    energy: n(2),
                    fields: [n(3), n(4), n(5), n(6)],
                    name: w[7].to_string(),
                    operations: Vec::new(),
                });
                continue;
            }
            let Some(actor) = cur.as_mut() else { continue };
            if first == "operacja" {
                actor.operations.push(Operation {
                    number: w.get(1).and_then(|s| s.parse().ok()).unwrap_or(0),
                    comment: comment.trim_matches(|c: char| c.is_whitespace() || c == '*').to_string(),
                    ..Default::default()
                });
                continue;
            }
            let Some(op) = actor.operations.last_mut() else { continue };
            op.line(&w);
        }
        if let Some(a) = cur {
            z.actors.insert(a.number, a);
        }
        z
    }

    pub fn file_of(&self, anim: i32) -> Option<&str> {
        self.files.iter().find(|f| f.anim == anim).map(|f| f.file.as_str())
    }

    /// Atores com alguma animacao do arquivo, e as operacoes que o usam.
    pub fn actions_of(&self, file: &str) -> Vec<(&Actor, &Operation, &Animation)> {
        let anims: Vec<i32> = self.files.iter().filter(|f| f.file.eq_ignore_ascii_case(file)).map(|f| f.anim).collect();
        let mut out = Vec::new();
        for a in self.actors.values() {
            for op in &a.operations {
                out.extend(op.animations.iter().filter(|x| anims.contains(&x.anim)).map(|x| (a, op, x)));
            }
        }
        out
    }
}

impl Operation {
    fn line(&mut self, w: &[&str]) {
        if ANIM_BLOCKS.contains(&w[0]) {
            self.animations.push(Animation { kind: w[0].to_string(), ..Default::default() });
            return;
        }
        let mut i = 0;
        while i < w.len() {
            let key = w[i];
            let vals: Vec<i32> = w[i + 1..].iter().map_while(|s| s.parse().ok()).collect();
            let v = vals.first().copied();
            if let (Some(v), Some(a)) = (v, self.animations.last_mut()) {
                match key {
                    "anim_nr" => a.anim = v,
                    "start" => a.start = v,
                    "liczba_obr" => a.count = v,
                    "add_x" => a.add[0] = v,
                    "add_y" => a.add[1] = v,
                    "add_z" => a.add[2] = v,
                    "szer_x" => a.half[0] = v,
                    "szer_y" => a.half[1] = v,
                    "szer_z" => a.half[2] = v,
                    _ => {}
                }
            }
            match (key, vals.as_slice()) {
                ("szybkosc", [v, ..]) if self.speed == 0 => self.speed = *v,
                ("utrata_energi", [a, b, c, ..]) if self.on_damage.is_none() => self.on_damage = Some([*a, *b, *c]),
                ("timeout", [t, n, ..]) if self.timeout.is_none() => self.timeout = Some([*t, *n]),
                ("przedmiot", [_, _, _, _, _, ..]) => self.shoots = true,
                _ => {}
            }
            i += 1 + vals.len();
        }
    }
}

impl Actor {
    pub fn operation(&self, n: i32) -> Option<&Operation> {
        self.operations.iter().find(|o| o.number == n)
    }

    /// Nome da acao em portugues: traduz o comentario do arquivo ou, sem ele,
    /// deduz pelo papel da operacao no roteiro.
    pub fn action_name(&self, op: &Operation) -> ActionName {
        if !op.comment.is_empty() {
            return ActionName { text: translate(&op.comment), inferred: false };
        }
        let deaths: Vec<i32> = self.operations.iter().filter_map(|o| o.on_damage).map(|d| d[2]).filter(|&n| n >= 0).collect();
        let hits: Vec<i32> =
            self.operations.iter().filter_map(|o| o.on_damage).flat_map(|d| [d[0], d[1]]).filter(|&n| n >= 0).collect();
        let corpse = |n: i32| {
            self.operations.iter().any(|o| deaths.contains(&o.number) && o.timeout.is_some_and(|t| t[1] == n && n != o.number))
        };
        let text = if op.shoots {
            "atira"
        } else if deaths.contains(&op.number) {
            "morre"
        } else if corpse(op.number) {
            "morto"
        } else if hits.contains(&op.number) {
            "atingido"
        } else if op.speed >= 12 {
            "corre"
        } else if op.speed > 0 {
            "anda"
        } else {
            "parado"
        };
        ActionName { text: text.to_string(), inferred: true }
    }
}

/// Frases e palavras dos comentarios (as frases vem antes).
const WORDS: &[(&str, &str)] = &[
    ("upewnij sie ze wieza ustawiona", "confere a torre"),
    ("z losowaniem, czy nuda", "pode entediar-se"),
    ("z losowaniem, czy boi", "pode ter medo"),
    ("kontakt branie broni", "pega a arma"),
    ("rece w gorze i kreci glowa", "maos ao alto, balanca a cabeca"),
    ("rece w gorze i oddycha", "maos ao alto, respira"),
    ("zaciagniecie sie petem", "traga o cigarro"),
    ("rzucenie peta", "joga o cigarro"),
    ("bierz papierosa", "pega cigarro"),
    ("bierze bron", "pega a arma"),
    ("przejscie do ataku", "passa ao ataque"),
    ("do sprawdzenia papierow", "vai conferir papeis"),
    ("sprawdzenie papierow", "confere papeis"),
    ("obroty wiezyczki", "gira a torre"),
    ("obroty po strzale", "gira apos o tiro"),
    ("strzal dziala", "tiro do canhao"),
    ("wskazywanie celu", "aponta o alvo"),
    ("zaladowanie broni", "carrega a arma"),
    ("podrzut broni", "joga a arma para cima"),
    ("poddanie sie", "rende-se"),
    ("rzut granatem", "lanca granada"),
    ("miedzy strzalami", "entre tiros"),
    ("po pierwszej nudzie", "depois do primeiro tedio"),
    ("do pierwszej nudy", "para o primeiro tedio"),
    ("do drugiej nudy", "para o segundo tedio"),
    ("pierwsza nuda", "primeiro tedio"),
    ("druga nuda", "segundo tedio"),
    ("wypad z baru", "avanca"),
    ("oddycha w boju", "respira em combate"),
    ("patrol okolicy", "patrulha a area"),
    ("od czujny do biegu", "de alerta para correr"),
    ("od stoi do biegu", "de parado para correr"),
    ("od biegu do stoi", "de correr para parado"),
    ("z papierosem", "com cigarro"),
    ("nie ma", "(nao existe)"),
    ("do ataku", "para atacar"),
    ("dostrzalu", "para atirar"),
    ("strzalu", "tiro"),
    ("strzal", "atira"),
    ("postrzal", "atingido"),
    ("bieg", "corre"),
    ("biega", "corre"),
    ("biegu", "correr"),
    ("zgon", "morre"),
    ("umiera", "morre"),
    ("zdycha", "morre"),
    ("pada", "cai"),
    ("lezy", "morto no chao"),
    ("patrolu", "patrulha"),
    ("patrol", "patrulha"),
    ("nudy", "tedio"),
    ("nuda", "tedio"),
    ("stoi", "parado"),
    ("oddycha", "respira"),
    ("idzie", "anda"),
    ("czujny", "alerta"),
    ("celuje", "mira"),
    ("zauwaza", "percebe"),
    ("przewrot", "rolamento"),
    ("skok", "salto"),
    ("rzutu", "arremesso"),
    ("atak", "ataca"),
    ("doboi", "para combate"),
    ("odboi", "sai do combate"),
    ("boi", "medo"),
    ("anim", "animacao"),
    ("end", "fim"),
    ("cd", "continuacao"),
    ("nr", "n."),
    ("do", "para"),
    ("od", "de"),
    ("i", "e"),
];

fn translate(comment: &str) -> String {
    let src = comment.trim().trim_end_matches('.').to_ascii_lowercase();
    let b = src.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        let boundary = i == 0 || !b[i - 1].is_ascii_alphabetic();
        let hit = boundary
            .then(|| {
                WORDS.iter().find(|(k, _)| {
                    src[i..].starts_with(k) && !b.get(i + k.len()).is_some_and(|c| c.is_ascii_alphabetic())
                })
            })
            .flatten();
        if let Some((k, v)) = hit {
            out.push_str(v);
            i += k.len();
        } else {
            out.push(b[i] as char);
            i += 1;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
rem comentario
 plik_anim = soldado.obb 7 1
 aktor  1    20     1     1     1    2   soldado
   operacja 0            // do strzalu nr 1
     animacja_naprzod
       anim_nr 7  start 10  liczba_obr 6
       add_x 0  add_y 0  add_z -32
     sternik
       szybkosc 6
       utrata_energi 1 1 2
   operacja 1
     animacja_naprzod
       anim_nr 7  start 16  liczba_obr 4
   operacja 2
     sternik
       timeout 5 3
   operacja 3
 eof
";

    #[test]
    fn parses_actor_and_names() {
        let z = Zinf::parse(SAMPLE.as_bytes());
        assert_eq!(z.file_of(7), Some("SOLDADO.OBB"));
        let a = &z.actors[&1];
        assert_eq!(a.operations.len(), 4);
        let an = &a.operations[0].animations[0];
        assert_eq!((an.start, an.count, an.add), (10, 6, [0, 0, -32]));
        let name = |n| a.action_name(a.operation(n).unwrap());
        assert_eq!(name(0), ActionName { text: "para tiro n. 1".into(), inferred: false });
        assert_eq!(name(1).text, "atingido");
        assert_eq!(name(2).text, "morre");
        assert_eq!(name(3).text, "morto");
        assert_eq!(z.actions_of("soldado.obb").len(), 2);
    }
}
