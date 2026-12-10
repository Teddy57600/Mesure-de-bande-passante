//! Lissage des deux débits affichés. Les mesures et le graphique ne passent jamais par ce filtre.

use crate::monitor::Sample;

/// Au-dessus de 1 Mo/s (décimal), le filtre devient réactif.
pub const RESPONSIVE_THRESHOLD: f64 = 1_000_000.0;

#[derive(Default)]
pub struct RateSmoother {
    initialized: bool,
    previous_level: Option<i32>,
    pub down: f64,
    pub up: f64,
}

impl RateSmoother {
    /// Niveau du dernier relevé ; servira à réappliquer le lissage quand les réglages changent.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn level(&self) -> Option<i32> {
        self.previous_level
    }

    pub fn reset(&mut self) {
        self.initialized = false;
        self.down = 0.0;
        self.up = 0.0;
    }

    pub fn update(&mut self, sample: &Sample, level: i32, connected: bool) {
        let level = level.clamp(0, 3);
        if !connected || !sample.elapsed.is_finite() || sample.elapsed <= 0.0 {
            self.reset();
            self.previous_level = Some(level);
            return;
        }
        let (down, up) = (clean(sample.down), clean(sample.up));
        if !self.initialized || level == 0 || self.previous_level != Some(level) {
            self.down = down;
            self.up = up;
            self.initialized = true;
        } else {
            self.down = smooth(self.down, down, level, sample.elapsed);
            self.up = smooth(self.up, up, level, sample.elapsed);
        }
        self.previous_level = Some(level);
    }
}

fn clean(value: f64) -> f64 {
    if value.is_finite() { value.max(0.0) } else { 0.0 }
}

fn smooth(previous: f64, measured: f64, level: i32, elapsed: f64) -> f64 {
    // Tenir compte de l'affichage précédent rend aussi la fin d'un gros transfert réactive.
    let high = previous.max(measured) >= RESPONSIVE_THRESHOLD;
    let seconds = match (high, level) {
        (true, 1) => 0.35,
        (true, 2) => 0.5,
        (true, _) => 0.75,
        (false, 1) => 5.0,
        (false, 2) => 8.0,
        (false, _) => 12.0,
    };
    let alpha = 1.0 - (-elapsed / seconds).exp();
    let value = previous + alpha * (measured - previous);
    if measured == 0.0 && value < 0.5 { 0.0 } else { value }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(down: f64, up: f64, elapsed: f64) -> Sample {
        Sample { down, up, elapsed, ..Sample::default() }
    }

    #[test]
    fn premiere_valeur_sans_depart_a_zero() {
        let mut smooth = RateSmoother::default();
        smooth.update(&sample(100.0, 50.0, 1.0), 1, true);
        assert_eq!((smooth.down, smooth.up), (100.0, 50.0));
        smooth.update(&sample(150.0, 75.0, 1.0), 1, true);
        assert!(smooth.down > 100.0 && smooth.down < 110.0 && smooth.up > 50.0 && smooth.up < 55.0);
    }

    #[test]
    fn independant_de_la_frequence_des_mesures() {
        let mut slow = RateSmoother::default();
        slow.update(&sample(100.0, 50.0, 1.0), 1, true);
        slow.update(&sample(150.0, 75.0, 1.0), 1, true);
        let mut fast = RateSmoother::default();
        fast.update(&sample(100.0, 50.0, 1.0), 1, true);
        for _ in 0..4 {
            fast.update(&sample(150.0, 75.0, 0.25), 1, true);
        }
        assert!((fast.down - slow.down).abs() < 1e-6);
    }

    #[test]
    fn niveaux() {
        let run = |level| {
            let mut smoother = RateSmoother::default();
            smoother.update(&sample(100.0, 50.0, 1.0), level, true);
            smoother.update(&sample(150.0, 75.0, 1.0), level, true);
            smoother.down
        };
        assert_eq!(run(0), 150.0);
        assert!(run(3) < run(2) && run(2) < run(1) && run(1) < 150.0);
    }

    #[test]
    fn reactif_au_dessus_du_seuil_et_au_retour() {
        let mut smoother = RateSmoother::default();
        smoother.update(&sample(10_000.0, 0.0, 1.0), 1, true);
        smoother.update(&sample(50_000_000.0, 0.0, 1.0), 1, true);
        assert!(smoother.down > 45_000_000.0, "montée rapide vers un débit élevé");
        smoother.update(&sample(10_000.0, 0.0, 1.0), 1, true);
        assert!(smoother.down < 5_000_000.0, "retour rapide depuis un débit élevé");
    }

    #[test]
    fn remises_a_zero() {
        let mut smoother = RateSmoother::default();
        smoother.update(&sample(100.0, 50.0, 1.0), 2, true);
        smoother.update(&sample(100.0, 50.0, 1.0), 2, false);
        assert_eq!((smoother.down, smoother.up), (0.0, 0.0));
        smoother.update(&sample(80.0, 40.0, 1.0), 2, true);
        assert_eq!(smoother.down, 80.0, "repart sans ancienne valeur résiduelle");
        smoother.update(&sample(200.0, 40.0, 1.0), 3, true);
        assert_eq!(smoother.down, 200.0, "un changement de niveau repart de la mesure");
        smoother.update(&sample(f64::NAN, -4.0, 1.0), 0, true);
        assert_eq!((smoother.down, smoother.up), (0.0, 0.0));
        smoother.update(&sample(1.0, 0.0, 0.0), 1, true);
        assert_eq!(smoother.level(), Some(1));
        assert_eq!(smoother.down, 0.0);
    }

    #[test]
    fn petit_debit_qui_s_eteint() {
        let mut smoother = RateSmoother::default();
        smoother.update(&sample(3.0, 0.0, 1.0), 1, true);
        for _ in 0..12 {
            smoother.update(&sample(0.0, 0.0, 1.0), 1, true);
        }
        assert_eq!(smoother.down, 0.0);
    }
}
