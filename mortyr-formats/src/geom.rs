//! Geometria auxiliar: triangulacao de poligonos planos (convexos ou nao).
//!
//! Os poligonos de render do LAM e algumas faces do MAPA nao sao convexos
//! (ex.: nivel 1, face 1926). Triangular em leque gera triangulos invertidos
//! e cobre area fora do poligono; por isso usamos recorte de orelhas.

/// Normal (nao normalizada) pelo metodo de Newell; o comprimento e 2x a area.
pub fn newell_normal(p: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0; 3];
    for i in 0..p.len() {
        let a = p[i];
        let b = p[(i + 1) % p.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// Se o poligono e convexo (com vertices colineares tolerados).
pub fn is_convex(p: &[[f64; 3]]) -> bool {
    let n = newell_normal(p);
    let m = p.len();
    if m < 4 {
        return true;
    }
    let scale = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
    (0..m).all(|k| {
        let a = p[k];
        let b = p[(k + 1) % m];
        let c = p[(k + 2) % m];
        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let e2 = [c[0] - b[0], c[1] - b[1], c[2] - b[2]];
        let x = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        (x[0] * n[0] + x[1] * n[1] + x[2] * n[2]) / scale > -1e-6 * scale
    })
}

/// Triangula um poligono plano simples, mantendo o sentido dos vertices.
/// Devolve indices no poligono de entrada. Triangulos degenerados (area ~0)
/// sao omitidos. Poligonos convexos saem em leque a partir do vertice 0.
pub fn triangulate(p: &[[f64; 3]]) -> Vec<[usize; 3]> {
    let m = p.len();
    if m < 3 {
        return Vec::new();
    }
    let n = newell_normal(p);
    let len2 = n[0] * n[0] + n[1] * n[1] + n[2] * n[2];
    if len2 <= 1e-18 {
        return Vec::new();
    }
    // Projeta no plano do eixo dominante, preservando o sentido.
    let ax = (0..3).max_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs())).unwrap();
    let (u, v) = match ax {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    };
    let sign = n[ax].signum();
    let q: Vec<[f64; 2]> = p.iter().map(|x| [x[u], x[v] * sign]).collect();
    let area2 = |a: usize, b: usize, c: usize| {
        (q[b][0] - q[a][0]) * (q[c][1] - q[a][1]) - (q[b][1] - q[a][1]) * (q[c][0] - q[a][0])
    };
    let eps = 1e-9 * len2.sqrt().max(1.0);

    let fan = |idx: &[usize], out: &mut Vec<[usize; 3]>| {
        for k in 1..idx.len().saturating_sub(1) {
            if area2(idx[0], idx[k], idx[k + 1]).abs() > eps {
                out.push([idx[0], idx[k], idx[k + 1]]);
            }
        }
    };
    let mut out = Vec::with_capacity(m - 2);
    if is_convex(p) {
        fan(&(0..m).collect::<Vec<_>>(), &mut out);
        return out;
    }

    let mut idx: Vec<usize> = (0..m).collect();
    let inside = |a: usize, b: usize, c: usize, x: usize| {
        // Estritamente dentro ou na borda (exceto nos cantos).
        let d1 = area2(a, b, x);
        let d2 = area2(b, c, x);
        let d3 = area2(c, a, x);
        d1 >= -eps && d2 >= -eps && d3 >= -eps && q[x] != q[a] && q[x] != q[b] && q[x] != q[c]
    };
    while idx.len() > 3 {
        let l = idx.len();
        let mut clipped = false;
        // 1) Remove vertices colineares/duplicados sem gerar triangulo.
        for i in 0..l {
            let (a, b, c) = (idx[(i + l - 1) % l], idx[i], idx[(i + 1) % l]);
            if area2(a, b, c).abs() <= eps
                && (q[a][0] - q[b][0]) * (q[c][0] - q[b][0]) + (q[a][1] - q[b][1]) * (q[c][1] - q[b][1]) <= eps
            {
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if clipped {
            continue;
        }
        // 2) Corta uma orelha convexa sem outro vertice dentro.
        for i in 0..l {
            let (a, b, c) = (idx[(i + l - 1) % l], idx[i], idx[(i + 1) % l]);
            if area2(a, b, c) <= eps {
                continue;
            }
            if idx.iter().any(|&x| x != a && x != b && x != c && inside(a, b, c, x)) {
                continue;
            }
            out.push([a, b, c]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped {
            // Poligono auto-intersectante ou numericamente ruim: leque no resto.
            fan(&idx, &mut out);
            return out;
        }
    }
    if idx.len() == 3 && area2(idx[0], idx[1], idx[2]) > eps {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(p: &[[f64; 3]], t: &[[usize; 3]]) -> f64 {
        t.iter()
            .map(|&[a, b, c]| {
                let e1 = [p[b][0] - p[a][0], p[b][1] - p[a][1]];
                let e2 = [p[c][0] - p[a][0], p[c][1] - p[a][1]];
                e1[0] * e2[1] - e1[1] * e2[0]
            })
            .sum()
    }

    #[test]
    fn convex_is_fan() {
        let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]];
        assert_eq!(triangulate(&p), vec![[0, 1, 2], [0, 2, 3]]);
    }

    #[test]
    fn concave_hexagon_from_level1() {
        // Poligono [2,8,5,4,9,10] da face 1926 do nivel 1, no plano (y, z).
        let yz = [(64.0, -44.5), (-30.0, -92.0), (-64.0, -92.0), (-64.0, -180.0), (-32.0, -180.0), (64.0, -84.0)];
        let p: Vec<[f64; 3]> = yz.iter().map(|&(y, z)| [y, z, 0.0]).collect();
        assert!(!is_convex(&p));
        let t = triangulate(&p);
        assert_eq!(t.len(), 4);
        let n = newell_normal(&p);
        for &[a, b, c] in &t {
            assert!(total(&p, &[[a, b, c]]) * n[2] > 0.0, "triangulo invertido");
        }
        assert!((total(&p, &t) - n[2]).abs() < 1e-6);
    }

    #[test]
    fn collinear_and_duplicates() {
        let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0], [2.0, 2.0, 0.0], [0.0, 2.0, 0.0]];
        let t = triangulate(&p);
        assert!((total(&p, &t) - 8.0).abs() < 1e-9); // 2x a area 2x2
    }
}
