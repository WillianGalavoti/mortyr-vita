//! Cor dos videos Indeo: um U e um V para cada 4x4 pontos de Y (YUV 4:1:0).

/// Um plano: pontos e distancia entre as linhas.
type Plane<'a> = (&'a [u8], usize);

/// BT.601, Y de 16 a 235. `shift` leva os pontos a 8 bits (1 no Indeo 3).
pub fn yuv410_to_rgb(rgb: &mut [u8], w: usize, h: usize, y: Plane, u: Plane, v: Plane, shift: u32) {
    let clip = |c: i32| (c >> 16).clamp(0, 255) as u8;
    for py in 0..h {
        let row = &mut rgb[py * w * 3..(py + 1) * w * 3];
        for (px, out) in row.chunks_exact_mut(3).enumerate() {
            let at = |p: Plane, x: usize, y: usize| ((p.0[y * p.1 + x] as i32) << shift & 0xFF) - 128;
            let luma = (at(y, px, py) + 128 - 16) * 76309 + 32768;
            let (cu, cv) = (at(u, px / 4, py / 4), at(v, px / 4, py / 4));
            out[0] = clip(luma + 104597 * cv);
            out[1] = clip(luma - 25675 * cu - 53279 * cv);
            out[2] = clip(luma + 132201 * cu);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_white_and_red() {
        let mut rgb = [0; 3];
        for ([y, u, v], want) in [([16, 128, 128], [0, 0, 0]), ([235, 128, 128], [255, 255, 255]), ([81, 90, 240], [254, 0, 0])] {
            yuv410_to_rgb(&mut rgb, 1, 1, (&[y], 1), (&[u], 1), (&[v], 1), 0);
            assert!(rgb.iter().zip(want).all(|(a, b): (&u8, i32)| (*a as i32 - b).abs() <= 1), "{rgb:?} {want:?}");
        }
    }
}
