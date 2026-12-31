//! The Postgres enums of the Python schema: labels are the Python names (`NOT_DONE`), the wire
//! carries the Python values (`not_done`).

macro_rules! db_enum {
    ($name:ident, $db:literal, [$($variant:ident = $wire:literal),+ $(,)?]) => {
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord,
            serde::Serialize, serde::Deserialize, sqlx::Type, utoipa::ToSchema,
        )]
        #[sqlx(type_name = $db, rename_all = "SCREAMING_SNAKE_CASE")]
        pub enum $name {
            $(#[serde(rename = $wire)] $variant),+
        }

        impl $name {
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $wire),+
                }
            }
        }
    };
}

db_enum!(
    AttackPreference,
    "attackpreference",
    [
        Preferred = "preferred",
        Neutral = "neutral",
        Detested = "detested"
    ]
);
db_enum!(
    FightStatus,
    "fightstatus",
    [
        Pending = "pending",
        Completed = "completed",
        NotDone = "not_done"
    ]
);
db_enum!(
    InvitationStatus,
    "invitationstatus",
    [
        Pending = "pending",
        Accepted = "accepted",
        Declined = "declined"
    ]
);
db_enum!(
    InvitationType,
    "invitationtype",
    [Member = "member", Visitor = "visitor"]
);
db_enum!(
    LoginEventKind,
    "logineventkind",
    [Login = "login", Refresh = "refresh"]
);
db_enum!(
    NoteReportStatus,
    "notereportstatus",
    [
        Pending = "pending",
        Resolved = "resolved",
        Dismissed = "dismissed"
    ]
);
db_enum!(
    SeasonFormat,
    "seasonformat",
    [Regular = "regular", BigThing = "big_thing"]
);
db_enum!(
    SeasonStatus,
    "seasonstatus",
    [Upcoming = "upcoming", Active = "active", Ended = "ended"]
);
db_enum!(
    VisionImportStatus,
    "visionimportstatus",
    [
        AwaitingUpload = "awaiting_upload",
        Pending = "pending",
        Running = "running",
        Done = "done",
        Failed = "failed",
        Confirmed = "confirmed",
        Cancelled = "cancelled"
    ]
);
db_enum!(
    VisionJobStatus,
    "visionjobstatus",
    [
        AwaitingUpload = "awaiting_upload",
        Pending = "pending",
        Running = "running",
        Done = "done",
        Failed = "failed"
    ]
);
db_enum!(
    WarBoost,
    "warboost",
    [
        PowerStart = "power_start",
        Invulnerability = "invulnerability",
        Regeneration = "regeneration"
    ]
);
db_enum!(WarStatus, "warstatus", [Active = "active", Ended = "ended"]);

#[allow(
    clippy::derivable_impls,
    reason = "db_enum! cannot put #[default] on a variant"
)]
impl Default for AttackPreference {
    fn default() -> Self {
        Self::Neutral
    }
}

/// Rarity codes, ascending: `(stars, rank)` order is the list order.
pub const RARITIES: [&str; 8] = ["6r4", "6r5", "7r1", "7r2", "7r3", "7r4", "7r5", "7r6"];
pub const MAX_ASCENSION: i32 = 4;

/// `"7r3"` → `(7, 3)`, for a code of the list only.
pub fn parse_rarity(code: &str) -> Option<(i32, i32)> {
    if !RARITIES.contains(&code) {
        return None;
    }
    let (stars, rank) = code.split_once('r')?;
    Some((stars.parse().ok()?, rank.parse().ok()?))
}

pub fn rarity(stars: i32, rank: i32) -> String {
    format!("{stars}r{rank}")
}
