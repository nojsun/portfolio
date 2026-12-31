//! Arranges pictures of any proportion in full rows, without cropping them.
//!
//! In a row, widths go with proportions, so all its pictures are equally high.
//! Which pictures share a row is chosen for each screen size to keep the rows
//! near a good height. It is all worked out here, so the browser only applies
//! the widths.

/// Each picture's part of its row's width, and how many share that row.
/// `ideal` is the sum of proportions (width / height) a row should have: more
/// makes lower rows.
pub fn rows(ratios: &[f64], ideal: f64) -> Vec<(f64, usize)> {
    // best[i]: the least cost of arranging the first i, and where its last row starts.
    let mut best = vec![(0.0, 0)];
    for i in 1..=ratios.len() {
        let row = |j: usize| {
            let off = (ratios[j..i].iter().sum::<f64>() / ideal).ln();
            (best[j].0 + off * off, j)
        };
        let found = (0..i).map(row).fold((f64::MAX, 0), |a, b| if b.0 < a.0 { b } else { a });
        best.push(found);
    }
    let mut out = vec![(0.0, 0); ratios.len()];
    let mut end = ratios.len();
    while end > 0 {
        let start = best[end].1;
        let sum: f64 = ratios[start..end].iter().sum();
        for k in start..end {
            out[k] = (ratios[k] / sum, end - start);
        }
        end = start;
    }
    out
}

/// The widths on a wide screen, a tablet and a phone, as inline CSS variables
/// for `.gallery` in `static/style.css`.
pub fn styles(ratios: &[f64], ideals: [f64; 3]) -> Vec<String> {
    let all = ideals.map(|i| rows(ratios, i));
    (0..ratios.len())
        .map(|k| ["w", "m", "s"].iter().zip(&all).map(|(v, r)| format!("--{v}:{:.4};--{v}n:{};", r[k].0, r[k].1 - 1)).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_full_and_even() {
        let ratios = [1.0, 0.667, 1.0, 1.0, 1.78, 0.5, 1.33, 1.0, 2.4];
        for n in 1..=ratios.len() {
            for ideal in [1.0, 1.8, 2.4] {
                let r = rows(&ratios[..n], ideal);
                let mut k = 0;
                while k < n {
                    let row = &r[k..k + r[k].1];
                    assert!((row.iter().map(|p| p.0).sum::<f64>() - 1.0).abs() < 1e-9);
                    k += r[k].1;
                }
                assert_eq!(k, n);
            }
        }
    }

    #[test]
    fn four_pieces_make_two_rows_not_three_and_one() {
        let counts: Vec<usize> = rows(&[1.0, 0.667, 1.0, 1.0], 2.0).iter().map(|r| r.1).collect();
        assert_eq!(counts, [2, 2, 2, 2]);
    }
}
