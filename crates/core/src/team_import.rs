//! Strict, versioned JSON import for one team and its roster.
//!
//! This module owns the import schema and every field-level rule. It has no
//! filesystem or network access: callers parse a JSON string into a
//! [`TeamImportPlan`], download the listed image URLs, then apply the plan in
//! one state mutation. That split keeps invalid data from touching the project.

use std::fmt;

use serde_json::{Map, Value};

use crate::{
    AssetCategory, MAX_PLAYER_NAME_CHARS, MAX_TEAM_NAME_CHARS, Player, PlayerId, Position, Role,
    Team, TeamId,
};

/// Version of the team import JSON schema.
///
/// This is independent of the persisted application `SCHEMA_VERSION`.
pub const TEAM_IMPORT_SCHEMA_VERSION: u32 = 1;

const DEFAULT_TEAM_NAME: &str = "New Team";
const DEFAULT_TEAM_TAG: &str = "TAG";
const DEFAULT_TEAM_COLOR: &str = "#7C3AED";
const DEFAULT_TEXT_COLOR: &str = "#FFFFFF";
const DEFAULT_AUX_COLOR: &str = "#1A1A24";

const TEAM_KEYS: [&str; 12] = [
    "id",
    "name",
    "tag",
    "color",
    "textColor",
    "colorFromLogo",
    "textColorFromLogo",
    "computedContrast",
    "auxColor",
    "logoUrl",
    "logoBackground",
    "players",
];
const PLAYER_KEYS: [&str; 7] = [
    "id",
    "name",
    "role",
    "position",
    "portraitUrl",
    "featuredHeroUrl",
    "pronouns",
];

/// Whether the imported team is created fresh or matched by its stable `id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamImportMode {
    /// Always create a new team. Any `id` in the file is ignored.
    Create,
    /// Update the team with the file's `id`, or create it if absent.
    Upsert,
}

impl TeamImportMode {
    /// Short label shown in the import dialog.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Create => "Create new team",
            Self::Upsert => "Update or create by ID",
        }
    }
}

/// One field-level problem found while validating an import file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamImportIssue {
    /// JSON path, for example `team.players[0].role`.
    pub path: String,
    /// What is wrong and, where useful, what is expected.
    pub message: String,
}

impl fmt::Display for TeamImportIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            write!(formatter, "{}", self.message)
        } else {
            write!(formatter, "{}: {}", self.path, self.message)
        }
    }
}

/// Why a team import file could not be turned into a plan.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum TeamImportError {
    /// The file is not valid JSON.
    #[error("That file is not valid JSON: {0}")]
    Json(String),
    /// One or more fields are missing, mistyped or out of range.
    #[error("The team file has problems:\n{}", format_issues(.0))]
    Issues(Vec<TeamImportIssue>),
}

fn format_issues(issues: &[TeamImportIssue]) -> String {
    issues
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Which team or player image an imported URL belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamImportImageTarget {
    /// The team logo.
    TeamLogo,
    /// A player portrait, by roster index.
    PlayerPortrait(usize),
    /// A player's featured hero art, by roster index.
    PlayerFeaturedHero(usize),
}

/// One HTTPS image that must be downloaded before the team is applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamImportImage {
    /// JSON path used in error messages.
    pub path: String,
    /// Validated HTTPS URL.
    pub url: String,
    /// Display name for the imported asset.
    pub name: String,
    /// Asset library category.
    pub category: AssetCategory,
    /// Where the resulting asset belongs.
    pub target: TeamImportImageTarget,
}

/// A validated team ready to import, plus its images.
#[derive(Clone, Debug, PartialEq)]
pub struct TeamImportPlan {
    /// Team identity, colours and roster with image fields left empty.
    pub team: Team,
    /// Images to fetch and attach before applying `team`.
    pub images: Vec<TeamImportImage>,
}

struct ParsedPlayer {
    id: Option<String>,
    name: String,
    role: Role,
    position: Position,
    portrait_url: Option<String>,
    featured_hero_url: Option<String>,
    pronouns: Option<String>,
}

/// Parses and validates a version 1 team import file.
///
/// Every field error is returned together so an exporter can be fixed in one
/// pass. No image is fetched and no team is created here.
pub fn build_team_import_plan(
    input: &str,
    mode: TeamImportMode,
) -> Result<TeamImportPlan, TeamImportError> {
    let root: Value =
        serde_json::from_str(input).map_err(|error| TeamImportError::Json(error.to_string()))?;
    let mut issues = Vec::new();

    let Some(root_object) = object_at(&root, "", &mut issues) else {
        return Err(TeamImportError::Issues(issues));
    };
    check_keys(root_object, &["schemaVersion", "team"], "", &mut issues);

    match root_object.get("schemaVersion") {
        None => issues.push(issue("", "schemaVersion is required.")),
        Some(Value::Number(number))
            if number.as_u64() == Some(u64::from(TEAM_IMPORT_SCHEMA_VERSION)) => {}
        Some(_) => issues.push(issue(
            "schemaVersion",
            format!("must be {TEAM_IMPORT_SCHEMA_VERSION}."),
        )),
    }

    let mut team_id = None;
    let mut team_name = DEFAULT_TEAM_NAME.to_owned();
    let mut team_tag = DEFAULT_TEAM_TAG.to_owned();
    let mut color = DEFAULT_TEAM_COLOR.to_owned();
    let mut text_color = DEFAULT_TEXT_COLOR.to_owned();
    let mut color_from_logo = false;
    let mut text_color_from_logo = false;
    let mut computed_contrast = false;
    let mut aux_color = DEFAULT_AUX_COLOR.to_owned();
    let mut logo_url = None;
    let mut logo_background = false;
    let mut parsed_players = Vec::new();

    if let Some(value) = root_object.get("team") {
        if let Some(team_object) = object_at(value, "team", &mut issues) {
            check_keys(team_object, &TEAM_KEYS, "team", &mut issues);
            team_id = optional_id(team_object, "id", "team", &mut issues);
            if let Some(name) = required_string(team_object, "name", "team", &mut issues) {
                check_chars(
                    &format!("{}.name", "team"),
                    &name,
                    MAX_TEAM_NAME_CHARS,
                    &mut issues,
                );
                team_name = name;
            }
            if let Some(tag) = optional_string(team_object, "tag", "team", &mut issues) {
                check_tag("team.tag", &tag, &mut issues);
                team_tag = tag;
            }
            color = color_field(
                team_object,
                "color",
                "team",
                DEFAULT_TEAM_COLOR,
                &mut issues,
            );
            text_color = color_field(
                team_object,
                "textColor",
                "team",
                DEFAULT_TEXT_COLOR,
                &mut issues,
            );
            aux_color = color_field(
                team_object,
                "auxColor",
                "team",
                DEFAULT_AUX_COLOR,
                &mut issues,
            );
            color_from_logo = bool_field(team_object, "colorFromLogo", "team", false, &mut issues);
            text_color_from_logo =
                bool_field(team_object, "textColorFromLogo", "team", false, &mut issues);
            computed_contrast =
                bool_field(team_object, "computedContrast", "team", false, &mut issues);
            logo_background = bool_field(team_object, "logoBackground", "team", false, &mut issues);
            logo_url = url_field(team_object, "logoUrl", "team", &mut issues);

            if let Some(value) = team_object.get("players") {
                match value {
                    Value::Array(values) => {
                        for (index, value) in values.iter().enumerate() {
                            let path = format!("team.players[{index}]");
                            let Some(player_object) = object_at(value, &path, &mut issues) else {
                                continue;
                            };
                            check_keys(player_object, &PLAYER_KEYS, &path, &mut issues);
                            let id = optional_id(player_object, "id", &path, &mut issues);
                            let name = required_string(player_object, "name", &path, &mut issues)
                                .unwrap_or_else(|| "New Player".to_owned());
                            check_chars(
                                &format!("{path}.name"),
                                &name,
                                MAX_PLAYER_NAME_CHARS,
                                &mut issues,
                            );
                            let role = enum_field(
                                player_object,
                                "role",
                                &path,
                                Role::from_slug,
                                Role::Damage,
                                "tank, damage or support",
                                &mut issues,
                            );
                            let position = enum_field(
                                player_object,
                                "position",
                                &path,
                                Position::from_slug,
                                Position::Core,
                                "core, sub, manager or coach",
                                &mut issues,
                            );
                            let portrait_url =
                                url_field(player_object, "portraitUrl", &path, &mut issues);
                            let featured_hero_url =
                                url_field(player_object, "featuredHeroUrl", &path, &mut issues);
                            let pronouns =
                                optional_string(player_object, "pronouns", &path, &mut issues);
                            if let Some(pronouns) = pronouns.as_deref() {
                                check_chars(&format!("{path}.pronouns"), pronouns, 24, &mut issues);
                            }
                            parsed_players.push(ParsedPlayer {
                                id,
                                name,
                                role,
                                position,
                                portrait_url,
                                featured_hero_url,
                                pronouns,
                            });
                        }
                    }
                    Value::Null => {}
                    _ => issues.push(issue("team.players", "must be an array.")),
                }
            }
        }
    } else {
        issues.push(issue("team", "is required."));
    }

    let team_id = match (mode, team_id) {
        (TeamImportMode::Create, _) => TeamId::new(),
        (TeamImportMode::Upsert, Some(id)) => TeamId::from_raw(id),
        (TeamImportMode::Upsert, None) => {
            issues.push(issue(
                "team.id",
                "is required when updating or creating by ID.",
            ));
            TeamId::new()
        }
    };

    let mut player_ids = std::collections::HashSet::new();
    let mut players = Vec::with_capacity(parsed_players.len());
    let mut images = Vec::new();

    if logo_url.is_some() {
        images.push(TeamImportImage {
            path: "team.logoUrl".to_owned(),
            url: logo_url.clone().unwrap_or_default(),
            name: format!("{} logo", team_name),
            category: AssetCategory::Logo,
            target: TeamImportImageTarget::TeamLogo,
        });
    }

    for (index, parsed) in parsed_players.iter().enumerate() {
        let player_id = match &parsed.id {
            Some(id) => PlayerId::from_raw(id.clone()),
            None => PlayerId::from_raw(format!("{}:player:{index}", team_id.as_str())),
        };
        if !player_ids.insert(player_id.clone()) {
            issues.push(issue(
                format!("team.players[{index}].id"),
                "duplicates another player ID.",
            ));
        }
        if let Some(url) = &parsed.portrait_url {
            images.push(TeamImportImage {
                path: format!("team.players[{index}].portraitUrl"),
                url: url.clone(),
                name: format!("{} portrait", parsed.name),
                category: AssetCategory::Portrait,
                target: TeamImportImageTarget::PlayerPortrait(index),
            });
        }
        if let Some(url) = &parsed.featured_hero_url {
            images.push(TeamImportImage {
                path: format!("team.players[{index}].featuredHeroUrl"),
                url: url.clone(),
                name: format!("{} hero", parsed.name),
                category: AssetCategory::Hero,
                target: TeamImportImageTarget::PlayerFeaturedHero(index),
            });
        }
        players.push(Player {
            id: player_id,
            name: parsed.name.clone(),
            role: parsed.role,
            position: parsed.position,
            portrait: None,
            featured_hero: None,
            pronouns: parsed.pronouns.clone(),
        });
    }

    if !issues.is_empty() {
        return Err(TeamImportError::Issues(issues));
    }

    Ok(TeamImportPlan {
        team: Team {
            id: team_id,
            name: team_name,
            tag: team_tag,
            color,
            text_color,
            color_from_logo,
            text_color_from_logo,
            computed_contrast,
            aux_color,
            logo: None,
            logo_background,
            players,
        },
        images,
    })
}

fn issue(path: impl Into<String>, message: impl Into<String>) -> TeamImportIssue {
    TeamImportIssue {
        path: path.into(),
        message: message.into(),
    }
}

fn child(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn object_at<'a>(
    value: &'a Value,
    path: &str,
    issues: &mut Vec<TeamImportIssue>,
) -> Option<&'a Map<String, Value>> {
    match value {
        Value::Object(map) => Some(map),
        Value::Null => None,
        _ => {
            issues.push(issue(path, "must be an object."));
            None
        }
    }
}

fn check_keys(
    map: &Map<String, Value>,
    allowed: &[&str],
    path: &str,
    issues: &mut Vec<TeamImportIssue>,
) {
    let mut keys = map.keys().collect::<Vec<_>>();
    keys.sort_unstable();
    for key in keys {
        if !allowed.contains(&key.as_str()) {
            issues.push(issue(
                child(path, key),
                format!("unknown field; expected one of {}.", allowed.join(", ")),
            ));
        }
    }
}

fn required_string(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    issues: &mut Vec<TeamImportIssue>,
) -> Option<String> {
    let value = map.get(key)?;
    let Value::String(raw) = value else {
        issues.push(issue(child(path, key), "must be a string."));
        return None;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        issues.push(issue(child(path, key), "cannot be empty."));
        return None;
    }
    Some(trimmed.to_owned())
}

fn optional_string(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    issues: &mut Vec<TeamImportIssue>,
) -> Option<String> {
    let value = map.get(key)?;
    if value.is_null() {
        return None;
    }
    let Value::String(raw) = value else {
        issues.push(issue(child(path, key), "must be a string."));
        return None;
    };
    Some(raw.trim().to_owned())
}

fn optional_id(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    issues: &mut Vec<TeamImportIssue>,
) -> Option<String> {
    let path = child(path, key);
    let value = map.get(key)?;
    if value.is_null() {
        return None;
    }
    let Value::String(raw) = value else {
        issues.push(issue(path, "must be a string."));
        return None;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        issues.push(issue(path, "cannot be empty."));
        return None;
    }
    if trimmed.chars().any(char::is_whitespace) {
        issues.push(issue(path, "cannot contain whitespace."));
        return None;
    }
    Some(trimmed.to_owned())
}

fn bool_field(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    default: bool,
    issues: &mut Vec<TeamImportIssue>,
) -> bool {
    let Some(value) = map.get(key) else {
        return default;
    };
    match value {
        Value::Bool(value) => *value,
        Value::Null => default,
        _ => {
            issues.push(issue(child(path, key), "must be true or false."));
            default
        }
    }
}

fn color_field(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    default: &str,
    issues: &mut Vec<TeamImportIssue>,
) -> String {
    let Some(value) = map.get(key) else {
        return default.to_owned();
    };
    let Value::String(raw) = value else {
        issues.push(issue(child(path, key), "must be a #RRGGBB colour."));
        return default.to_owned();
    };
    if !is_hex_color(raw) {
        issues.push(issue(child(path, key), "must be a #RRGGBB colour."));
        return default.to_owned();
    }
    raw.to_uppercase()
}

fn url_field(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    issues: &mut Vec<TeamImportIssue>,
) -> Option<String> {
    let value = map.get(key)?;
    if value.is_null() {
        return None;
    }
    let Value::String(raw) = value else {
        issues.push(issue(child(path, key), "must be an HTTPS URL."));
        return None;
    };
    if !is_https_url(raw) {
        issues.push(issue(child(path, key), "must be an absolute HTTPS URL."));
        return None;
    }
    Some(raw.clone())
}

fn enum_field<T>(
    map: &Map<String, Value>,
    key: &str,
    path: &str,
    parse: fn(&str) -> Option<T>,
    default: T,
    expected: &str,
    issues: &mut Vec<TeamImportIssue>,
) -> T {
    let Some(value) = map.get(key) else {
        return default;
    };
    let Value::String(raw) = value else {
        issues.push(issue(child(path, key), format!("must be {expected}.")));
        return default;
    };
    match parse(raw) {
        Some(parsed) => parsed,
        None => {
            issues.push(issue(child(path, key), format!("must be {expected}.")));
            default
        }
    }
}

fn check_chars(path: &str, value: &str, max: usize, issues: &mut Vec<TeamImportIssue>) {
    if value.chars().count() > max {
        issues.push(issue(path, format!("must be at most {max} characters.")));
    }
}

fn check_tag(path: &str, value: &str, issues: &mut Vec<TeamImportIssue>) {
    let length = value.chars().count();
    if !(3..=4).contains(&length) || !value.chars().all(|c| c.is_ascii_alphanumeric()) {
        issues.push(issue(path, "must be 3–4 letters or digits."));
    }
}

fn is_hex_color(value: &str) -> bool {
    let Some(hex) = value.strip_prefix('#') else {
        return false;
    };
    hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_https_url(value: &str) -> bool {
    if value.trim() != value {
        return false;
    }
    let Some(rest) = value.strip_prefix("https://") else {
        return false;
    };
    let Some(host) = rest.split(['/', '?', '#']).next() else {
        return false;
    };
    !host.is_empty()
        && !host.contains('@')
        && !host.contains(char::is_whitespace)
        && host.chars().all(|c| !c.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = r##"{
        "schemaVersion": 1,
        "team": {
            "id": "team-1",
            "name": "Fruit Snakes",
            "tag": "FRU",
            "color": "#123abc",
            "textColor": "#ffffff",
            "colorFromLogo": true,
            "textColorFromLogo": false,
            "computedContrast": true,
            "auxColor": "#101014",
            "logoUrl": "https://example.com/logo.png",
            "logoBackground": true,
            "players": [
                {
                    "id": "player-1",
                    "name": "Cameron",
                    "role": "support",
                    "position": "core",
                    "portraitUrl": "https://example.com/cam.png",
                    "featuredHeroUrl": "https://example.com/hero.png",
                    "pronouns": "they/them"
                }
            ]
        }
    }"##;

    #[test]
    fn parses_every_field_and_collects_images() {
        let plan = build_team_import_plan(VALID, TeamImportMode::Upsert).expect("valid import");
        assert_eq!(plan.team.id.as_str(), "team-1");
        assert_eq!(plan.team.name, "Fruit Snakes");
        assert_eq!(plan.team.tag, "FRU");
        assert_eq!(plan.team.color, "#123ABC");
        assert_eq!(plan.team.text_color, "#FFFFFF");
        assert_eq!(plan.team.aux_color, "#101014");
        assert!(plan.team.color_from_logo);
        assert!(plan.team.computed_contrast);
        assert!(plan.team.logo_background);
        assert_eq!(plan.team.players.len(), 1);
        assert_eq!(plan.team.players[0].role, Role::Support);
        assert_eq!(plan.team.players[0].position, Position::Core);
        assert_eq!(plan.team.players[0].pronouns.as_deref(), Some("they/them"));
        assert_eq!(plan.images.len(), 3);
        assert_eq!(plan.images[0].target, TeamImportImageTarget::TeamLogo);
        assert_eq!(
            plan.images[1].target,
            TeamImportImageTarget::PlayerPortrait(0)
        );
        assert_eq!(
            plan.images[2].target,
            TeamImportImageTarget::PlayerFeaturedHero(0)
        );
    }

    #[test]
    fn create_mode_ignores_the_file_id() {
        let plan = build_team_import_plan(VALID, TeamImportMode::Create).expect("valid import");
        assert_ne!(plan.team.id.as_str(), "team-1");
        assert_eq!(plan.team.players[0].id.as_str(), "player-1");
    }

    #[test]
    fn upsert_requires_a_team_id() {
        let input = VALID.replace("\"id\": \"team-1\",", "");
        let error = build_team_import_plan(&input, TeamImportMode::Upsert)
            .expect_err("upsert without an id must fail");
        assert!(format!("{error}").contains("team.id"));
    }

    #[test]
    fn rejects_unknown_fields() {
        let input = VALID.replace("\"tag\": \"FRU\",", "\"tag\": \"FRU\", \"coach\": \"x\",");
        let error = build_team_import_plan(&input, TeamImportMode::Upsert)
            .expect_err("unknown fields must fail");
        assert!(format!("{error}").contains("team.coach"));
    }

    #[test]
    fn rejects_bad_field_values_together() {
        let input = VALID
            .replace("\"tag\": \"FRU\",", "\"tag\": \"F\",")
            .replace("\"role\": \"support\",", "\"role\": \"captain\",")
            .replace("\"color\": \"#123abc\",", "\"color\": \"red\",");
        let error = build_team_import_plan(&input, TeamImportMode::Upsert)
            .expect_err("invalid fields must fail");
        let message = format!("{error}");
        assert!(message.contains("team.tag"));
        assert!(message.contains("team.players[0].role"));
        assert!(message.contains("team.color"));
    }

    #[test]
    fn rejects_plain_http_image_urls() {
        let input = VALID.replace(
            "https://example.com/logo.png",
            "http://example.com/logo.png",
        );
        let error = build_team_import_plan(&input, TeamImportMode::Upsert)
            .expect_err("http URLs must fail");
        assert!(format!("{error}").contains("team.logoUrl"));
    }

    #[test]
    fn rejects_the_wrong_schema_version() {
        let input = VALID.replace("\"schemaVersion\": 1", "\"schemaVersion\": 2");
        let error = build_team_import_plan(&input, TeamImportMode::Create)
            .expect_err("wrong version must fail");
        assert!(format!("{error}").contains("schemaVersion"));
    }

    #[test]
    fn rejects_duplicate_player_ids() {
        let input = VALID.replace(
            "\"pronouns\": \"they/them\"",
            "\"pronouns\": \"they/them\" }, { \"id\": \"player-1\", \"name\": \"Second\"",
        );
        let error = build_team_import_plan(&input, TeamImportMode::Upsert)
            .expect_err("duplicate player ids must fail");
        assert!(format!("{error}").contains("duplicates"));
    }
}
