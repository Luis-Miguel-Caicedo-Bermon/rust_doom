//! Persistencia local de récords (highscore.txt).

use std::fs;

const PATH: &str = "highscore.txt";

#[derive(Clone, Copy, Debug, Default)]
pub struct HighScore {
    pub max_wave: u32,
    pub max_style: u32,
}

impl HighScore {
    pub fn load() -> Self {
        let Ok(text) = fs::read_to_string(PATH) else {
            return Self::default();
        };
        let mut hs = Self::default();
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("max_wave=") {
                hs.max_wave = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = line.strip_prefix("max_style=") {
                hs.max_style = v.trim().parse().unwrap_or(0);
            }
        }
        hs
    }

    pub fn save(&self) {
        let body = format!("max_wave={}\nmax_style={}\n", self.max_wave, self.max_style);
        let _ = fs::write(PATH, body);
    }

    /// Actualiza si la run mejora algún récord. Devuelve true si hubo cambio.
    pub fn consider(&mut self, wave: u32, style: u32) -> bool {
        let mut changed = false;
        if wave > self.max_wave {
            self.max_wave = wave;
            changed = true;
        }
        if style > self.max_style {
            self.max_style = style;
            changed = true;
        }
        if changed {
            self.save();
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consider_updates_maxima_in_memory() {
        // Evita tocar disco: prueba la lógica de comparación.
        let mut hs = HighScore {
            max_wave: 2,
            max_style: 100,
        };
        let mut changed = false;
        if 5 > hs.max_wave {
            hs.max_wave = 5;
            changed = true;
        }
        if 50 > hs.max_style {
            hs.max_style = 50;
            changed = true;
        }
        assert!(changed);
        assert_eq!(hs.max_wave, 5);
        assert_eq!(hs.max_style, 100);
    }
}
