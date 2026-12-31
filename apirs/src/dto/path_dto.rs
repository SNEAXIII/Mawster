//! The URL segments of the routes that have several, matched by name.

use serde::de::{Error, Visitor};
use serde::{Deserialize, Deserializer};
use utoipa::IntoParams;
use uuid::Uuid;

/// An integer segment, already known to sit between `MIN` and `MAX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounded<const MIN: i32, const MAX: i32>(i32);

pub type Battlegroup = Bounded<1, 3>;
/// Within the largest map; the season format can still refuse it (`assert_node_on_map`).
pub type NodeNumber = Bounded<1, 50>;

impl<const MIN: i32, const MAX: i32> Bounded<MIN, MAX> {
    pub const fn get(self) -> i32 {
        self.0
    }
}

struct BoundedVisitor<const MIN: i32, const MAX: i32>;

impl<const MIN: i32, const MAX: i32> Visitor<'_> for BoundedVisitor<MIN, MAX> {
    type Value = Bounded<MIN, MAX>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "an integer between {MIN} and {MAX}")
    }

    fn visit_str<E: Error>(self, raw: &str) -> Result<Self::Value, E> {
        let value: i32 = raw.parse().map_err(E::custom)?;
        if value < MIN {
            return Err(E::custom(format!(
                "Input should be greater than or equal to {MIN}"
            )));
        }
        if value > MAX {
            return Err(E::custom(format!(
                "Input should be less than or equal to {MAX}"
            )));
        }
        Ok(Bounded(value))
    }
}

/// Written by hand: refused inside a visitor, the value keeps its segment name in axum's error.
/// `#[serde(try_from = "i32")]` loses it.
impl<'de, const MIN: i32, const MAX: i32> Deserialize<'de> for Bounded<MIN, MAX> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(BoundedVisitor)
    }
}

// ─── Wars ──────────────────────────────────────────────────────

/// `WarDep` reads it on the longer routes too: the segments it does not name are ignored.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct WarPath {
    pub alliance_id: Uuid,
    pub war_id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct WarBattlegroupPath {
    pub alliance_id: Uuid,
    pub war_id: Uuid,
    /// 1 to 3
    #[param(value_type = i32)]
    pub battlegroup: Battlegroup,
}

/// ponytail: `node_number` has no range here, as in Python; only the service checks the map.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct WarNodePath {
    pub alliance_id: Uuid,
    pub war_id: Uuid,
    /// 1 to 3
    #[param(value_type = i32)]
    pub battlegroup: Battlegroup,
    /// 1 to 50 in a regular season, 1 to 10 in a big thing season
    pub node_number: i32,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct WarSynergyPath {
    pub alliance_id: Uuid,
    pub war_id: Uuid,
    /// 1 to 3
    #[param(value_type = i32)]
    pub battlegroup: Battlegroup,
    pub synergy_id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct WarPrefightPath {
    pub alliance_id: Uuid,
    pub war_id: Uuid,
    /// 1 to 3
    #[param(value_type = i32)]
    pub battlegroup: Battlegroup,
    pub prefight_id: Uuid,
}

// ─── Defense plans and templates ───────────────────────────────

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct DefenseBattlegroupPath {
    pub alliance_id: Uuid,
    /// 1 to 3
    #[param(value_type = i32)]
    pub battlegroup: Battlegroup,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct PlanPath {
    pub alliance_id: Uuid,
    pub plan_id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct PlanNodePath {
    pub alliance_id: Uuid,
    pub plan_id: Uuid,
    /// Within the format's map
    #[param(value_type = i32)]
    pub node_number: NodeNumber,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct TemplatePath {
    pub alliance_id: Uuid,
    pub template_id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct TemplateNodePath {
    pub alliance_id: Uuid,
    pub template_id: Uuid,
    /// Within the format's map
    #[param(value_type = i32)]
    pub node_number: NodeNumber,
}

// ─── Others ────────────────────────────────────────────────────

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct InvitationPath {
    pub alliance_id: Uuid,
    pub invitation_id: Uuid,
}

/// A member or a visitor of the alliance.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct AlliancePlayerPath {
    pub alliance_id: Uuid,
    pub game_account_id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct SagaRolePath {
    pub season_id: Uuid,
    pub champion_id: Uuid,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Path)]
pub struct ImportScreenPath {
    pub import_id: Uuid,
    pub job_id: Uuid,
}
