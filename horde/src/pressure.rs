//! How hard to press the players, decided by Thalweg from what the last turns were like.

use serde::{Deserialize, Serialize};
use tw_core::Engine;
use tw_markers::{Config, MarkerDomain, Sample};

const DOMAIN: &str = include_str!("../content/pressure.domain");
const RULES: &str = include_str!("../content/pressure.rules");

/// One turn of the horde, in thousandths: whole numbers come back the same from the memory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub danger: u32,
    pub loss: u32,
    pub overrun: u32,
}

#[derive(Debug, Default, PartialEq)]
pub struct Pressure {
    /// Creatures more or less in the wave, for each player.
    pub creatures: i32,
    /// Cards of the library played with the wave.
    pub cards: u32,
    /// The stance then its reasons, such as "ease fast-loss low-life".
    pub words: String,
}

fn engine() -> Result<Engine<MarkerDomain>, String> {
    let spec = tw_lang::parse_domain(DOMAIN).map_err(|e| e.to_string())?;
    Ok(Engine::new(MarkerDomain::new(
        Config::from_domain(spec),
        RULES,
    )?))
}

/// Thalweg is given all the turns again each time: it always answers the same.
pub fn pressure(turns: &[Turn]) -> Result<Pressure, String> {
    let mut engine = engine()?;
    let mut last = None;
    for (ts, t) in (0..).zip(turns) {
        let raw = [t.danger, t.loss, t.overrun].map(|n| f64::from(n) / 1000.0);
        last = engine.ingest(Sample {
            subject: "players".into(),
            ts,
            raw: raw.to_vec(),
        });
    }
    let directives = last.map(|v| v.directives).unwrap_or_default();
    let of = |stance: &str| -> (i32, Vec<String>) {
        let found = directives
            .iter()
            .filter_map(|(name, n)| Some((name.strip_prefix(stance)?, *n as i32)));
        let (reasons, sizes): (Vec<_>, Vec<_>) = found
            .map(|(name, n)| (name.replacen('-', " ", 1), n))
            .unzip();
        (sizes.into_iter().max().unwrap_or(0), reasons)
    };
    let ((ease, eased), (push, pushed)) = (of("ease"), of("push"));
    // Mercy comes first.
    Ok(if ease > 0 {
        Pressure {
            creatures: -ease,
            cards: 0,
            words: format!("ease{}", eased.concat()),
        }
    } else if push > 0 {
        Pressure {
            creatures: push,
            cards: 2,
            words: format!("push{}", pushed.concat()),
        }
    } else {
        Pressure {
            creatures: 0,
            cards: 1,
            words: "steady".into(),
        }
    })
}
