use std::fmt;

pub const TAU: f64 = std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum Pocket {
    Num(u8),
    DoubleZero,
}

impl Pocket {
    pub fn label(self) -> &'static str {
        match self {
            Pocket::Num(n) => match n {
                0 => "0",
                1 => "1",
                2 => "2",
                3 => "3",
                4 => "4",
                5 => "5",
                6 => "6",
                7 => "7",
                8 => "8",
                9 => "9",
                10 => "10",
                11 => "11",
                12 => "12",
                13 => "13",
                14 => "14",
                15 => "15",
                16 => "16",
                17 => "17",
                18 => "18",
                19 => "19",
                20 => "20",
                21 => "21",
                22 => "22",
                23 => "23",
                24 => "24",
                25 => "25",
                26 => "26",
                27 => "27",
                28 => "28",
                29 => "29",
                30 => "30",
                31 => "31",
                32 => "32",
                33 => "33",
                34 => "34",
                35 => "35",
                36 => "36",
                _ => "??",
            },
            Pocket::DoubleZero => "00",
        }
    }

    pub fn color(self) -> PocketColor {
        match self {
            Pocket::DoubleZero | Pocket::Num(0) => PocketColor::Green,
            Pocket::Num(n) if is_red(n) => PocketColor::Red,
            Pocket::Num(_) => PocketColor::Black,
        }
    }

    pub fn json_number(self) -> serde_json::Value {
        match self {
            Pocket::Num(n) => serde_json::Value::from(n),
            Pocket::DoubleZero => serde_json::Value::from("00"),
        }
    }
}

impl fmt::Display for Pocket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PocketColor {
    Red,
    Black,
    Green,
}

impl PocketColor {
    pub fn name(self) -> &'static str {
        match self {
            PocketColor::Red => "red",
            PocketColor::Black => "black",
            PocketColor::Green => "green",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Layout {
    European,
    American,
}

impl Layout {
    pub fn name(self) -> &'static str {
        match self {
            Layout::European => "european",
            Layout::American => "american",
        }
    }

    pub fn pockets(self) -> &'static [Pocket] {
        use Pocket::*;
        match self {
            Layout::European => &[
                Num(0),
                Num(32),
                Num(15),
                Num(19),
                Num(4),
                Num(21),
                Num(2),
                Num(25),
                Num(17),
                Num(34),
                Num(6),
                Num(27),
                Num(13),
                Num(36),
                Num(11),
                Num(30),
                Num(8),
                Num(23),
                Num(10),
                Num(5),
                Num(24),
                Num(16),
                Num(33),
                Num(1),
                Num(20),
                Num(14),
                Num(31),
                Num(9),
                Num(22),
                Num(18),
                Num(29),
                Num(7),
                Num(28),
                Num(12),
                Num(35),
                Num(3),
                Num(26),
            ],
            Layout::American => &[
                Num(0),
                Num(28),
                Num(9),
                Num(26),
                Num(30),
                Num(11),
                Num(7),
                Num(20),
                Num(32),
                Num(17),
                Num(5),
                Num(22),
                Num(34),
                Num(15),
                Num(3),
                Num(24),
                Num(36),
                Num(13),
                Num(1),
                DoubleZero,
                Num(27),
                Num(10),
                Num(25),
                Num(29),
                Num(12),
                Num(8),
                Num(19),
                Num(31),
                Num(18),
                Num(6),
                Num(21),
                Num(33),
                Num(16),
                Num(4),
                Num(23),
                Num(35),
                Num(14),
                Num(2),
            ],
        }
    }

    pub fn index_of(self, pocket: Pocket) -> Option<usize> {
        self.pockets().iter().position(|&p| p == pocket)
    }

    /// Wheel-frame angle of the centre of a pocket.
    /// Pocket 0 is at the top when the wheel rotation is zero; increasing
    /// angles go clockwise on screen (screen y grows downward).
    pub fn pocket_angle(self, pocket: Pocket) -> f64 {
        let idx = self.index_of(pocket).expect("pocket not in layout");
        -std::f64::consts::FRAC_PI_2 + idx as f64 * TAU / self.pockets().len() as f64
    }
}

pub fn is_red(n: u8) -> bool {
    matches!(
        n,
        1 | 3 | 5 | 7 | 9 | 12 | 14 | 16 | 18 | 19 | 21 | 23 | 25 | 27 | 30 | 32 | 34 | 36
    )
}

pub fn parse_pocket(s: &str, layout: Layout) -> Result<Pocket, String> {
    if s == "00" {
        if layout == Layout::American {
            return Ok(Pocket::DoubleZero);
        }
        return Err("00 is only valid with --layout american".into());
    }
    let n: u32 = s.parse().map_err(|_| {
        format!(
            "invalid number {s:?}: expected 0-36{}",
            if layout == Layout::American {
                " or 00"
            } else {
                ""
            }
        )
    })?;
    if n > 36 {
        return Err(format!(
            "number out of range: {n} (expected 0-36{})",
            if layout == Layout::American {
                " or 00"
            } else {
                ""
            }
        ));
    }
    Ok(Pocket::Num(n as u8))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn european_data_is_complete() {
        let p = Layout::European.pockets();
        assert_eq!(p.len(), 37);
        let set: HashSet<_> = p.iter().copied().collect();
        for n in 0..=36 {
            assert!(set.contains(&Pocket::Num(n)), "missing {n}");
        }
        assert!(!set.contains(&Pocket::DoubleZero));
    }

    #[test]
    fn american_data_is_complete() {
        let p = Layout::American.pockets();
        assert_eq!(p.len(), 38);
        let set: HashSet<_> = p.iter().copied().collect();
        for n in 0..=36 {
            assert!(set.contains(&Pocket::Num(n)), "missing {n}");
        }
        assert!(set.contains(&Pocket::DoubleZero));
    }

    #[test]
    fn colour_counts() {
        let (mut r, mut b, mut g) = (0, 0, 0);
        for p in Layout::European.pockets() {
            match p.color() {
                PocketColor::Red => r += 1,
                PocketColor::Black => b += 1,
                PocketColor::Green => g += 1,
            }
        }
        assert_eq!((r, b, g), (18, 18, 1));
        let (mut r, mut b, mut g) = (0, 0, 0);
        for p in Layout::American.pockets() {
            match p.color() {
                PocketColor::Red => r += 1,
                PocketColor::Black => b += 1,
                PocketColor::Green => g += 1,
            }
        }
        assert_eq!((r, b, g), (18, 18, 2));
    }

    #[test]
    fn parse_rules() {
        assert_eq!(parse_pocket("17", Layout::European), Ok(Pocket::Num(17)));
        assert_eq!(
            parse_pocket("00", Layout::European),
            Err("00 is only valid with --layout american".into())
        );
        assert_eq!(parse_pocket("00", Layout::American), Ok(Pocket::DoubleZero));
        assert!(parse_pocket("37", Layout::European).is_err());
        assert!(parse_pocket("-1", Layout::European).is_err());
        assert!(parse_pocket("0x10", Layout::European).is_err());
    }
}
