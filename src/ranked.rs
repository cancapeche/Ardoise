//! Rang classé et estimation du temps de jeu jusqu'à la Légende.
//!
//! Le système classé (2020 →) : 5 ligues (Bronze, Argent, Or, Platine, Diamant) de 10 rangs
//! (10 → 1), 3 étoiles par rang, puis Légende. Paliers (on ne peut plus redescendre en dessous)
//! aux rangs 10 et 5 de chaque ligue ; la Légende est définitive pour la saison.
//!
//! Le rang est représenté par un indice d'étoiles `s` : 0 = Bronze 10 sans étoile,
//! 3 étoiles par rang, `LEGEND` = 150. Victoire : +1 étoile, défaite : −1 (sans passer sous le
//! palier atteint), égalité : rien. Séries : dès la 3e victoire d'affilée, +1 étoile bonus tant
//! qu'on est sous Diamant 5 (optionnel dans l'estimation).
//!
//! Bonus d'étoiles de début de saison (×2 à ×11 selon la saison précédente) : chaque victoire
//! rapporte `bonus` étoiles (le double pendant une série), et le bonus baisse de 1 à chaque
//! nouveau palier atteint, jusqu'à ×1.

use serde::{Deserialize, Serialize};

pub const STARS_PER_RANK: u32 = 3;
pub const RANKS_PER_LEAGUE: u32 = 10;
pub const LEAGUES: [&str; 5] = ["Bronze", "Argent", "Or", "Platine", "Diamant"];
/// Indice d'étoiles de la Légende.
pub const LEGEND: u32 = STARS_PER_RANK * RANKS_PER_LEAGUE * 5;
/// Un palier tous les 5 rangs.
const FLOOR_STEP: u32 = STARS_PER_RANK * 5;

/// Rang dans un format (Standard, Libre…).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Rank {
    /// Indice d'étoiles (0..=LEGEND).
    pub stars: u32,
    /// Plus haut palier atteint cette saison (indice d'étoiles).
    pub floor: u32,
}

impl Rank {
    pub fn new(league: usize, rank: u32, stars: u32) -> Self {
        let s = Self::index(league, rank, stars);
        Self {
            stars: s,
            floor: floor_of(s),
        }
    }

    pub fn legend() -> Self {
        Self {
            stars: LEGEND,
            floor: LEGEND,
        }
    }

    /// Indice d'étoiles pour (ligue 0..5, rang 10..1, étoiles 0..2).
    pub fn index(league: usize, rank: u32, stars: u32) -> u32 {
        let league = league.min(4) as u32;
        let rank = rank.clamp(1, 10);
        let steps = league * RANKS_PER_LEAGUE + (RANKS_PER_LEAGUE - rank);
        (steps * STARS_PER_RANK + stars.min(STARS_PER_RANK - 1)).min(LEGEND)
    }

    pub fn is_legend(&self) -> bool {
        self.stars >= LEGEND
    }

    /// (ligue, rang 10..1, étoiles 0..2)
    pub fn parts(&self) -> (usize, u32, u32) {
        let s = self.stars.min(LEGEND - 1);
        let steps = s / STARS_PER_RANK;
        let league = (steps / RANKS_PER_LEAGUE) as usize;
        let rank = RANKS_PER_LEAGUE - steps % RANKS_PER_LEAGUE;
        (league, rank, s % STARS_PER_RANK)
    }

    pub fn label(&self) -> String {
        if self.is_legend() {
            return "Légende".into();
        }
        let (l, r, s) = self.parts();
        format!("{} {} · {}★", LEAGUES[l], r, s)
    }

    /// Victoire (+ `bonus` étoiles supplémentaires, ex. série de victoires).
    pub fn win(&mut self, bonus: u32) {
        if self.is_legend() {
            return;
        }
        self.stars = (self.stars + 1 + bonus).min(LEGEND);
        self.floor = self.floor.max(floor_of(self.stars));
    }

    /// Victoire avec le bonus d'étoiles de saison `mult` (≥ 1) ; `streak` : série en cours
    /// (étoiles doublées). Renvoie le bonus restant : −1 par nouveau palier atteint.
    pub fn win_with_bonus(&mut self, mult: u32, streak: bool) -> u32 {
        let mult = mult.max(1);
        if self.is_legend() {
            return mult;
        }
        let before = self.floor;
        self.stars = (self.stars + mult * if streak { 2 } else { 1 }).min(LEGEND);
        self.floor = self.floor.max(floor_of(self.stars));
        bonus_at(mult, before, self.floor)
    }

    pub fn loss(&mut self) {
        if self.is_legend() {
            return;
        }
        if self.stars > self.floor {
            self.stars -= 1;
        }
    }

    /// Prochain palier (indice d'étoiles) au-dessus du rang actuel.
    pub fn next_floor(&self) -> u32 {
        next_floor(self.stars)
    }
}

/// Bonus d'étoiles une fois au palier `floor`, sachant qu'il valait `mult` au palier `from_floor`.
pub fn bonus_at(mult: u32, from_floor: u32, floor: u32) -> u32 {
    let passed = floor.saturating_sub(from_floor) / FLOOR_STEP;
    mult.max(1).saturating_sub(passed).max(1)
}

/// Palier sous un indice d'étoiles.
pub fn floor_of(s: u32) -> u32 {
    if s >= LEGEND {
        LEGEND
    } else {
        (s / FLOOR_STEP) * FLOOR_STEP
    }
}

/// Palier suivant (la Légende étant le dernier).
pub fn next_floor(s: u32) -> u32 {
    if s >= LEGEND {
        LEGEND
    } else {
        ((s / FLOOR_STEP) + 1) * FLOOR_STEP
    }
}

/// Libellé d'un palier.
pub fn floor_label(s: u32) -> String {
    Rank { stars: s, floor: s }.label().replace(" · 0★", "")
}

/// Nombre moyen de parties pour aller de `from` à `to` (indices d'étoiles), avec une probabilité
/// de victoire `p` par partie, en tenant compte des paliers (on ne descend jamais sous le palier
/// atteint). Marche aléatoire résolue exactement segment par segment.
pub fn expected_games(from: u32, to: u32, p: f64) -> Option<f64> {
    if from >= to {
        return Some(0.0);
    }
    if p <= 0.0 {
        return None;
    }
    let p = p.min(1.0);
    let q = 1.0 - p;
    let mut total = 0.0;
    let mut s = from;
    while s < to {
        let floor = floor_of(s);
        let end = next_floor(s).min(to);
        // Temps moyen pour aller de k à k+1 en partant d'un palier réfléchissant f :
        // t_f = 1/p ; t_k = (1 + q * t_{k-1}) / p.
        let mut t_prev = 0.0;
        let mut k = floor;
        let mut seg = 0.0;
        while k < end {
            let t = if k == floor {
                1.0 / p
            } else {
                (1.0 + q * t_prev) / p
            };
            if k >= s {
                seg += t;
            }
            t_prev = t;
            k += 1;
        }
        total += seg;
        s = end;
    }
    Some(total)
}

/// Indice d'étoiles de Diamant 5 : plus de bonus de série à partir de là.
pub const STREAK_LIMIT: u32 = STARS_PER_RANK * (RANKS_PER_LEAGUE * 4 + 5);

/// Comme [`expected_games`], mais avec les séries de victoires : à partir de la 3e victoire
/// d'affilée, chaque victoire rapporte une étoile bonus tant que le rang est sous Diamant 5.
/// `streak` = victoires d'affilée en cours.
///
/// Chaîne de Markov sur (étoiles, série 0/1/2+). Le palier ne dépend que des étoiles actuelles
/// (on ne passe jamais sous le palier atteint), donc l'état est complet. On résout exactement,
/// segment entre deux paliers par segment, du plus haut au plus bas : une défaite reste dans le
/// segment, une victoire y reste ou monte dans un segment déjà résolu.
pub fn expected_games_streaks(
    from: u32,
    streak: u32,
    to: u32,
    p: f64,
    streaks: bool,
) -> Option<f64> {
    expected_games_bonus(from, streak, to, p, streaks, 1)
}

/// Comme [`expected_games_streaks`], avec le bonus d'étoiles de saison `mult` (valeur actuelle) :
/// le bonus ne dépend que du palier atteint, donc l'état (étoiles, série) reste complet.
pub fn expected_games_bonus(
    from: u32,
    streak: u32,
    to: u32,
    p: f64,
    streaks: bool,
    mult: u32,
) -> Option<f64> {
    if from >= to {
        return Some(0.0);
    }
    if p.is_nan() || p <= 0.0 {
        return None;
    }
    if !streaks && mult <= 1 {
        return expected_games(from, to, p);
    }
    let from_floor = floor_of(from);
    let p = p.min(1.0);
    let q = 1.0 - p;
    const W: usize = 3;
    let n = to as usize;
    // e[s][w] : parties restantes depuis s étoiles avec w victoires d'affilée (w plafonné à 2).
    let mut e = vec![[0.0f64; W]; n];
    let mut f = floor_of(to - 1);
    loop {
        let end = next_floor(f).min(to);
        let len = (end - f) as usize;
        let m = len * W;
        let idx = |s: u32, w: usize| (s - f) as usize * W + w;
        // A x = b
        let mut a = vec![0.0f64; m * m];
        let mut b = vec![1.0f64; m];
        for s in f..end {
            for w in 0..W {
                let i = idx(s, w);
                a[i * m + i] += 1.0;
                // victoire
                let double = streaks && w >= 2 && s < STREAK_LIMIT;
                let ns = s + bonus_at(mult, from_floor, f) * if double { 2 } else { 1 };
                let nw = (w + 1).min(W - 1);
                if ns < to {
                    if ns < end {
                        a[i * m + idx(ns, nw)] -= p;
                    } else {
                        b[i] += p * e[ns as usize][nw];
                    }
                }
                // défaite : on ne descend pas sous le palier `f`
                let ls = if s > f { s - 1 } else { f };
                a[i * m + idx(ls, 0)] -= q;
            }
        }
        let x = solve(a, b, m)?;
        for s in f..end {
            for w in 0..W {
                e[s as usize][w] = x[idx(s, w)];
            }
        }
        if f <= floor_of(from) || f == 0 {
            break;
        }
        f -= FLOOR_STEP;
    }
    Some(e[from as usize][(streak as usize).min(W - 1)])
}

/// Élimination de Gauss avec pivot partiel (systèmes de 45 inconnues au plus).
fn solve(mut a: Vec<f64>, mut b: Vec<f64>, n: usize) -> Option<Vec<f64>> {
    for c in 0..n {
        let piv = (c..n).max_by(|&i, &j| a[i * n + c].abs().total_cmp(&a[j * n + c].abs()))?;
        if a[piv * n + c].abs() < 1e-12 {
            return None;
        }
        if piv != c {
            for k in 0..n {
                a.swap(piv * n + k, c * n + k);
            }
            b.swap(piv, c);
        }
        for r in c + 1..n {
            let fct = a[r * n + c] / a[c * n + c];
            if fct != 0.0 {
                for k in c..n {
                    a[r * n + k] -= fct * a[c * n + k];
                }
                b[r] -= fct * b[c];
            }
        }
    }
    let mut x = vec![0.0; n];
    for r in (0..n).rev() {
        let mut v = b[r];
        for k in r + 1..n {
            v -= a[r * n + k] * x[k];
        }
        x[r] = v / a[r * n + r];
    }
    Some(x)
}

/// Estimation affichée pour un objectif.
#[derive(Debug, Clone, PartialEq)]
pub struct Eta {
    pub target: u32,
    pub games: f64,
    /// Victoires nettes nécessaires (étoiles manquantes).
    pub stars_needed: u32,
    /// Secondes de jeu.
    pub seconds: f64,
}

/// Estimations vers la Légende et vers le prochain palier (`streak` : victoires d'affilée en
/// cours, `streaks` : compter le bonus de série).
pub fn estimate(
    rank: &Rank,
    winrate: f64,
    avg_game_secs: f64,
    streak: u32,
    streaks: bool,
    star_bonus: u32,
) -> (Option<Eta>, Option<Eta>) {
    if rank.is_legend() {
        return (None, None);
    }
    let mk = |target: u32| {
        expected_games_bonus(rank.stars, streak, target, winrate, streaks, star_bonus).map(|g| Eta {
            target,
            games: g,
            stars_needed: target.saturating_sub(rank.stars),
            seconds: g * avg_game_secs,
        })
    };
    (mk(LEGEND), mk(rank.next_floor()))
}

/// « 3 h 25 min », « 45 min », « 2 j 4 h ».
pub fn format_duration(secs: f64) -> String {
    if !secs.is_finite() {
        return "∞".into();
    }
    let m = (secs / 60.0).round() as u64;
    if m < 60 {
        return format!("{m} min");
    }
    let h = m / 60;
    if h < 48 {
        return format!("{h} h {:02} min", m % 60);
    }
    format!("{} j {} h", h / 24, h % 24)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_and_parts() {
        let r = Rank::new(0, 10, 0);
        assert_eq!(r.stars, 0);
        assert_eq!(r.parts(), (0, 10, 0));
        let r = Rank::new(4, 1, 2);
        assert_eq!(r.stars, LEGEND - 1);
        assert_eq!(r.label(), "Diamant 1 · 2★");
        let r = Rank::new(2, 5, 1); // Or 5
        assert_eq!(r.parts(), (2, 5, 1));
        assert_eq!(r.floor, floor_of(r.stars));
    }

    #[test]
    fn floors() {
        // Or 5 0★ est un palier : une défaite ne fait pas descendre.
        let mut r = Rank::new(2, 5, 0);
        r.loss();
        assert_eq!(r.parts(), (2, 5, 0));
        // Or 6 0★ -> défaite -> Or 7 2★ (le palier Or 10 tient)
        let mut r = Rank::new(2, 6, 0);
        r.loss();
        assert_eq!(r.parts(), (2, 7, 2));
        // Montée puis redescente bloquée au palier atteint
        let mut r = Rank::new(2, 6, 2);
        r.win(0);
        assert_eq!(r.parts(), (2, 5, 0));
        r.loss();
        assert_eq!(r.parts(), (2, 5, 0));
        assert_eq!(floor_label(next_floor(Rank::new(4, 3, 1).stars)), "Légende");
        assert_eq!(
            floor_label(next_floor(Rank::new(4, 7, 1).stars)),
            "Diamant 5"
        );
    }

    #[test]
    fn expected_games_sanity() {
        // Toujours gagner : autant de parties que d'étoiles.
        assert_eq!(expected_games(0, 15, 1.0), Some(15.0));
        // 50 % : depuis un palier, n pas demandent n(n+1) parties (marche réfléchie).
        let g = expected_games(0, 3, 0.5).unwrap();
        assert!((g - 12.0).abs() < 1e-9, "{g}");
        // Plus le winrate est haut, moins il faut de parties.
        let a = expected_games(0, LEGEND, 0.55).unwrap();
        let b = expected_games(0, LEGEND, 0.60).unwrap();
        assert!(b < a);
        // Comparaison avec une simulation simple
        let p = 0.53;
        let exact = expected_games(Rank::new(3, 8, 1).stars, LEGEND, p).unwrap();
        let mut seed = 12345u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 1_000_000) as f64 / 1_000_000.0
        };
        let n = 4000;
        let mut sum = 0u64;
        for _ in 0..n {
            let mut r = Rank::new(3, 8, 1);
            let mut games = 0;
            while !r.is_legend() {
                games += 1;
                if rnd() < p {
                    r.win(0)
                } else {
                    r.loss()
                }
            }
            sum += games;
        }
        let sim = sum as f64 / n as f64;
        assert!(
            (sim - exact).abs() / exact < 0.05,
            "sim {sim} exact {exact}"
        );
    }

    #[test]
    fn streaks_match_simulation() {
        // Sans séries : identique au calcul simple.
        for (a, b) in [(0, LEGEND), (37, 45), (Rank::new(4, 7, 2).stars, LEGEND)] {
            let x = expected_games(a, b, 0.52).unwrap();
            let y = expected_games_streaks(a, 2, b, 0.52, false).unwrap();
            assert!((x - y).abs() < 1e-9);
        }
        // Toujours gagner depuis Bronze 10 : 2 victoires puis +2 par victoire jusqu'à Diamant 5.
        let g = expected_games_streaks(0, 0, STREAK_LIMIT, 1.0, true).unwrap();
        assert_eq!(g, 2.0 + ((STREAK_LIMIT - 2) as f64 / 2.0).ceil());
        // Les séries raccourcissent la montée, et une série en cours aide.
        let p = 0.55;
        let start = Rank::new(2, 4, 1).stars;
        let plain = expected_games(start, LEGEND, p).unwrap();
        let s0 = expected_games_streaks(start, 0, LEGEND, p, true).unwrap();
        let s2 = expected_games_streaks(start, 2, LEGEND, p, true).unwrap();
        assert!(s0 < plain && s2 < s0, "{plain} {s0} {s2}");
        // Comparaison avec une simulation qui suit exactement les règles du suivi de rang.
        let mut seed = 987654321u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 1_000_000) as f64 / 1_000_000.0
        };
        let n = 6000;
        let mut sum = 0u64;
        for _ in 0..n {
            let mut r = Rank {
                stars: start,
                floor: floor_of(start),
            };
            let mut streak = 0;
            let mut games = 0u64;
            while !r.is_legend() {
                games += 1;
                if rnd() < p {
                    streak += 1;
                    let bonus = u32::from(streak >= 3 && r.stars < STREAK_LIMIT);
                    r.win(bonus);
                } else {
                    streak = 0;
                    r.loss();
                }
            }
            sum += games;
        }
        let sim = sum as f64 / n as f64;
        assert!((sim - s0).abs() / s0 < 0.04, "sim {sim} exact {s0}");
        // Prochain palier
        let nf = next_floor(start);
        assert!(expected_games_streaks(start, 0, nf, p, true).unwrap() > 0.0);
    }

    #[test]
    fn star_bonus_matches_simulation() {
        // ×8 depuis Bronze 10, toujours gagner, sans séries : 8+8 (palier Bronze 5 → ×7)…
        let g = expected_games_bonus(0, 0, 15, 1.0, false, 8).unwrap();
        assert_eq!(g, 2.0);
        // suivi : le bonus baisse à chaque palier
        let mut r = Rank::new(0, 10, 0);
        let m = r.win_with_bonus(8, false);
        assert_eq!((r.stars, m), (8, 8));
        let m = r.win_with_bonus(m, true);
        assert_eq!((r.stars, m), (24, 7));
        // simulation
        let p = 0.54;
        let start = Rank::new(1, 8, 1).stars;
        let exact = expected_games_bonus(start, 0, LEGEND, p, true, 6).unwrap();
        let plain = expected_games_streaks(start, 0, LEGEND, p, true).unwrap();
        assert!(exact < plain);
        let mut seed = 424242u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % 1_000_000) as f64 / 1_000_000.0
        };
        let n = 8000;
        let mut sum = 0u64;
        for _ in 0..n {
            let mut r = Rank { stars: start, floor: floor_of(start) };
            let (mut streak, mut m, mut games) = (0, 6, 0u64);
            while !r.is_legend() {
                games += 1;
                if rnd() < p {
                    streak += 1;
                    m = r.win_with_bonus(m, streak >= 3 && r.stars < STREAK_LIMIT);
                } else {
                    streak = 0;
                    r.loss();
                }
            }
            sum += games;
        }
        let sim = sum as f64 / n as f64;
        assert!((sim - exact).abs() / exact < 0.04, "sim {sim} exact {exact}");
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(45.0 * 60.0), "45 min");
        assert_eq!(format_duration(3.0 * 3600.0 + 25.0 * 60.0), "3 h 25 min");
        assert_eq!(format_duration(50.0 * 3600.0), "2 j 2 h");
    }
}
