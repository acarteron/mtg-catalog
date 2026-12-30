//! What a wave is made of, composed by Estran from the roster. Its scalar of progress is the number of
//! the wave: there is no route, and time is counted in turns.

use estran_core::compose::{Candidate, by_weight};
use estran_core::roster::{RosterLimits, resolve};
use mtg_proto::game::CreateToken;
use serde::Deserialize;

const ROSTER: &str = include_str!("../content/zombies.json");
/// Creatures in one wave, for each player.
const MOST: i32 = 8;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kind {
    name: String,
    type_line: String,
    power: u32,
    toughness: u32,
    weight: f32,
    unlock: f32,
}

/// The wave number `wave`, from 1, against so many players.
pub fn wave(wave: u32, more: i32, players: u32) -> Result<Vec<CreateToken>, String> {
    let species = resolve(ROSTER, &RosterLimits { max_species: 50 }).map_err(|e| e.to_string())?;
    let kinds = species
        .iter()
        .map(|s| {
            serde_json::from_value::<Kind>(s.fields.clone().into())
                .map_err(|e| format!("{}: {e}", s.id))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let candidates: Vec<Candidate> = species
        .iter()
        .zip(&kinds)
        .map(|(s, k)| Candidate {
            type_id: s.type_id,
            unlock: k.unlock,
            weight: k.weight,
        })
        .collect();
    let each = (1 + wave as i32 / 2 + more).clamp(1, MOST) as u32;
    Ok(
        by_weight(&candidates, wave as f32, (each * players) as usize)
            .into_iter()
            .map(|p| {
                let k = &kinds[p.type_id as usize];
                CreateToken {
                    name: k.name.clone(),
                    type_line: k.type_line.clone(),
                    power: k.power.to_string(),
                    toughness: k.toughness.to_string(),
                    count: p.count as u32,
                    ..Default::default()
                }
            })
            .collect(),
    )
}
