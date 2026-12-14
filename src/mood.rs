#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Idle,
    Working,
    Sleep,
    Tired,
    Fire,
    Exhausted,
    Agents,
}

impl Mood {
    pub const ALL: [Mood; 7] = [Mood::Idle, Mood::Working, Mood::Sleep, Mood::Tired, Mood::Fire, Mood::Exhausted, Mood::Agents];
}

pub fn from_session_pct(pct: f64) -> Option<Mood> {
    if pct >= 100.0 {
        Some(Mood::Exhausted)
    } else if pct >= 90.0 {
        Some(Mood::Fire)
    } else if pct >= 75.0 {
        Some(Mood::Tired)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_thresholds() {
        assert_eq!(from_session_pct(0.0), None);
        assert_eq!(from_session_pct(74.9), None);
        assert_eq!(from_session_pct(75.0), Some(Mood::Tired));
        assert_eq!(from_session_pct(89.9), Some(Mood::Tired));
        assert_eq!(from_session_pct(90.0), Some(Mood::Fire));
        assert_eq!(from_session_pct(99.9), Some(Mood::Fire));
        assert_eq!(from_session_pct(100.0), Some(Mood::Exhausted));
        assert_eq!(from_session_pct(140.0), Some(Mood::Exhausted));
    }
}
