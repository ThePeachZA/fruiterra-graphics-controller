//! Match-controller helpers shared by the UI and the projection tests.
//!
//! The original Electron controller kept the current match in React state and
//! recalculated loser picks on every edit. These functions move that logic into
//! the domain crate so the same rules are exercised without a UI: a default map
//! count derived from first-to, the first map picked by team A, and every later
//! map picked by the loser of the most recent map (or the previous picker after
//! a draw).

use crate::{
    MapHeroBans, MapSlot, Match, MatchId, MatchTalent, TalentAssignment, TalentId, TalentRef,
    TalentType, TeamSide,
};

/// First-to target used by a new match.
pub const DEFAULT_FIRST_TO: u8 = 3;

/// Returns the default map count for a first-to target.
///
/// A first-to target of `N` needs at most `2N - 1` maps to decide a winner.
#[must_use]
pub fn default_map_slots(first_to: u8) -> usize {
    usize::from(first_to.clamp(1, 4).saturating_mul(2).saturating_sub(1))
}

/// Creates an empty map slot.
#[must_use]
pub fn empty_map_slot() -> MapSlot {
    MapSlot {
        name: String::new(),
        game_mode_name: String::new(),
        game_mode_manual: false,
        user_added: false,
        completed: false,
        score_a: 0,
        score_b: 0,
        chosen_by: None,
    }
}

/// Creates empty hero bans for one map.
#[must_use]
pub fn empty_hero_bans() -> MapHeroBans {
    MapHeroBans {
        first_ban_team: None,
        team_a: Vec::new(),
        team_b: Vec::new(),
    }
}

/// Creates the match used by the original "new match" workflow.
#[must_use]
pub fn new_match() -> Match {
    Match {
        id: MatchId::new(),
        title: String::new(),
        subtitle: String::new(),
        scheduled_at: None,
        team_a: None,
        team_b: None,
        tournament_id: None,
        team_a_record: None,
        team_b_record: None,
        maps: (0..default_map_slots(DEFAULT_FIRST_TO))
            .map(|_| empty_map_slot())
            .collect(),
        hero_bans: (0..default_map_slots(DEFAULT_FIRST_TO))
            .map(|_| empty_hero_bans())
            .collect(),
        map_pool: Vec::new(),
        first_to: DEFAULT_FIRST_TO,
        status: crate::MatchStatus::Pre,
        current_map: None,
        swap_sides: false,
        scoring: crate::Scoring::Derived,
        side: crate::Side::Neutral,
        talent: MatchTalent::default(),
        loser_picks: true,
        show_player_portraits: true,
    }
}

/// Returns the losing side of a completed map, or `None` for a draw.
#[must_use]
pub fn losing_side(map: &MapSlot) -> Option<TeamSide> {
    match map.score_a.cmp(&map.score_b) {
        std::cmp::Ordering::Greater => Some(TeamSide::B),
        std::cmp::Ordering::Less => Some(TeamSide::A),
        std::cmp::Ordering::Equal => None,
    }
}

/// Returns the team that picks the map at `index`.
///
/// The first map is always picked by team A. Later maps are picked by the loser
/// of the closest preceding named map, or by that map's original picker when it
/// was a draw. Empty slots before the first named map fall back to team A.
#[must_use]
pub fn next_chooser(maps: &[MapSlot], index: usize) -> TeamSide {
    if index == 0 {
        return TeamSide::A;
    }

    let previous = maps[..index.min(maps.len())]
        .iter()
        .rev()
        .find(|map| !map.name.trim().is_empty());

    previous
        .and_then(|map| losing_side(map).or(map.chosen_by))
        .unwrap_or(TeamSide::A)
}

/// Recalculates `chosen_by` for every slot after loser picks is enabled.
///
/// Empty slots keep no picker; named slots follow [`next_chooser`].
pub fn recalculate_loser_picks(maps: &mut [MapSlot]) {
    for index in 0..maps.len() {
        let chosen_by = if maps[index].name.trim().is_empty() {
            None
        } else {
            Some(next_chooser(maps, index))
        };
        maps[index].chosen_by = chosen_by;
    }
}

/// Updates only the next map's picker after a score edit.
///
/// The original controller behaved this way so editing an earlier result does
/// not rewrite every later map.
pub fn update_next_chooser(maps: &mut [MapSlot], index: usize) {
    let Some(current) = maps.get(index) else {
        return;
    };
    let Some(loser) = losing_side(current).or(current.chosen_by) else {
        return;
    };
    if let Some(next) = maps.get_mut(index + 1)
        && !next.name.trim().is_empty()
    {
        next.chosen_by = Some(loser);
    }
}

/// Updates a map name and its mode, recalculating the picker when loser picks
/// is enabled.
pub fn set_map_name(match_state: &mut Match, index: usize, name: &str, mode: &str) {
    let empty = name.trim().is_empty();
    let chosen_by = if empty {
        None
    } else if match_state.loser_picks {
        Some(next_chooser(&match_state.maps, index))
    } else {
        match_state.maps.get(index).and_then(|map| map.chosen_by)
    };

    let Some(map) = match_state.maps.get_mut(index) else {
        return;
    };
    map.name = name.to_owned();
    map.game_mode_name = if empty {
        String::new()
    } else {
        mode.to_owned()
    };
    map.game_mode_manual = false;
    map.chosen_by = chosen_by;
}

/// Sets a hand-typed game mode, marking it as a manual override.
pub fn set_map_mode(match_state: &mut Match, index: usize, mode: &str) {
    if let Some(map) = match_state.maps.get_mut(index) {
        map.game_mode_name = mode.to_owned();
        map.game_mode_manual = true;
    }
}

/// Updates one map's score and, with loser picks enabled, the next map's picker.
pub fn set_map_scores(match_state: &mut Match, index: usize, score_a: u16, score_b: u16) {
    let Some(map) = match_state.maps.get_mut(index) else {
        return;
    };
    map.score_a = score_a;
    map.score_b = score_b;
    if match_state.loser_picks {
        update_next_chooser(&mut match_state.maps, index);
    }
}

/// Replaces every map slot and hero-ban row with empty defaults for the current format.
pub fn reset_maps(match_state: &mut Match) {
    let slots = default_map_slots(match_state.first_to);
    match_state.maps = (0..slots).map(|_| empty_map_slot()).collect();
    match_state.hero_bans = (0..slots).map(|_| empty_hero_bans()).collect();
    match_state.current_map = None;
}

/// Adjusts the map list when the first-to target changes.
///
/// User-added slots are kept. Trailing slots are removed only when both the map
/// and its hero-ban row are empty, so an entered tiebreaker is never discarded.
/// A map with no name, no manually entered mode and no **+ Add map** marker is
/// empty even when a derived game mode is present; derived modes are not user
/// data.
pub fn resize_maps_for_first_to(match_state: &mut Match) {
    let desired = default_map_slots(match_state.first_to);
    while match_state.maps.len() < desired {
        match_state.maps.push(empty_map_slot());
    }
    pop_trailing_empty_maps(match_state, desired);
    ensure_hero_bans(match_state);
    clear_current_map_if_out_of_range(match_state);
}

/// Removes trailing empty map slots beyond the first-to format on load.
///
/// Unlike [`resize_maps_for_first_to`], this never adds slots back: a saved
/// project may intentionally have fewer maps than the format default. Slots
/// added with **+ Add map** are marked as user data and survive even when empty.
pub fn trim_trailing_empty_maps_for_first_to(match_state: &mut Match) {
    let desired = default_map_slots(match_state.first_to);
    pop_trailing_empty_maps(match_state, desired);
    ensure_hero_bans(match_state);
    clear_current_map_if_out_of_range(match_state);
}

fn pop_trailing_empty_maps(match_state: &mut Match, desired: usize) {
    while match_state.maps.len() > desired
        && map_slot_is_empty(match_state.maps.last())
        && match_state.hero_bans.last().is_none_or(hero_bans_are_empty)
    {
        match_state.maps.pop();
        match_state.hero_bans.pop();
    }
}

fn clear_current_map_if_out_of_range(match_state: &mut Match) {
    if match_state
        .current_map
        .is_some_and(|index| index >= match_state.maps.len())
    {
        match_state.current_map = None;
    }
}

fn map_slot_is_empty(map: Option<&MapSlot>) -> bool {
    map.is_some_and(|map| {
        map.name.trim().is_empty()
            && !map.user_added
            && !map.game_mode_manual
            && !map.completed
            && map.score_a == 0
            && map.score_b == 0
            && map.chosen_by.is_none()
    })
}

fn hero_bans_are_empty(bans: &MapHeroBans) -> bool {
    bans.first_ban_team.is_none() && bans.team_a.is_empty() && bans.team_b.is_empty()
}

/// Clears hero bans for every map slot.
pub fn reset_hero_bans(match_state: &mut Match) {
    match_state.hero_bans = match_state.maps.iter().map(|_| empty_hero_bans()).collect();
}

/// Grows or shrinks the hero-ban list to match the map slots.
pub fn ensure_hero_bans(match_state: &mut Match) {
    match_state
        .hero_bans
        .resize_with(match_state.maps.len(), empty_hero_bans);
}

/// Inserts an empty map and its hero-ban row at `index`.
///
/// The new slot is marked as user-added so load-time normalisation keeps it
/// even before a name or mode is chosen.
pub fn insert_map(match_state: &mut Match, index: usize) {
    let index = index.min(match_state.maps.len());
    let previous_len = match_state.maps.len();
    let mut added = empty_map_slot();
    added.user_added = true;
    match_state.maps.insert(index, added);
    match_state
        .hero_bans
        .resize_with(previous_len, empty_hero_bans);
    match_state.hero_bans.insert(index, empty_hero_bans());
    match_state.hero_bans.truncate(match_state.maps.len());

    if let Some(current) = match_state.current_map
        && current >= index
    {
        match_state.current_map = Some(current + 1);
    }
}

/// Removes one map and its hero-ban row.
pub fn remove_map(match_state: &mut Match, index: usize) {
    if index >= match_state.maps.len() {
        return;
    }
    let previous_len = match_state.maps.len();
    match_state.maps.remove(index);
    match_state
        .hero_bans
        .resize_with(previous_len, empty_hero_bans);
    match_state.hero_bans.remove(index);
    match_state.hero_bans.truncate(match_state.maps.len());

    match_state.current_map = match_state.current_map.and_then(|current| {
        if current == index {
            None
        } else if current > index {
            Some(current - 1)
        } else {
            Some(current)
        }
    });
}

/// Moves a map by `delta` positions, keeping hero bans aligned.
///
/// Returns the new index, or `None` when the move would leave the list.
pub fn move_map(match_state: &mut Match, index: usize, delta: isize) -> Option<usize> {
    let target = index.checked_add_signed(delta)?;
    if index >= match_state.maps.len() || target >= match_state.maps.len() {
        return None;
    }
    if index == target {
        return Some(index);
    }

    match_state.maps.swap(index, target);
    ensure_hero_bans(match_state);
    if index < match_state.hero_bans.len() && target < match_state.hero_bans.len() {
        match_state.hero_bans.swap(index, target);
    }

    match_state.current_map = match_state.current_map.map(|current| {
        if current == index {
            target
        } else if current == target {
            index
        } else {
            current
        }
    });

    Some(target)
}

/// Adds or removes a map name from the pool, keeping the list alphabetical.
pub fn toggle_map_pool(match_state: &mut Match, name: &str, included: bool) {
    if included {
        if !match_state.map_pool.iter().any(|item| item == name) {
            match_state.map_pool.push(name.to_owned());
        }
    } else {
        match_state.map_pool.retain(|item| item != name);
    }
    match_state.map_pool.sort();
    match_state.map_pool.dedup();
}

/// Moves a map-pool entry by `delta` positions.
pub fn move_map_pool(match_state: &mut Match, index: usize, delta: isize) -> Option<usize> {
    let target = index.checked_add_signed(delta)?;
    if index >= match_state.map_pool.len() || target >= match_state.map_pool.len() {
        return None;
    }
    match_state.map_pool.swap(index, target);
    Some(target)
}

/// Sets the team that placed the first ban for one map.
pub fn set_first_ban_team(match_state: &mut Match, index: usize, team: Option<TeamSide>) {
    ensure_hero_bans(match_state);
    if let Some(bans) = match_state.hero_bans.get_mut(index) {
        bans.first_ban_team = team;
    }
}

/// Replaces one team's hero ban for one map.
///
/// The overlays show one ban per team, so a new value replaces the previous
/// one and an empty value clears it.
pub fn set_hero_ban(match_state: &mut Match, index: usize, side: TeamSide, hero: &str) {
    ensure_hero_bans(match_state);
    let Some(bans) = match_state.hero_bans.get_mut(index) else {
        return;
    };
    let value = if hero.trim().is_empty() {
        Vec::new()
    } else {
        vec![hero.to_owned()]
    };
    match side {
        TeamSide::A => bans.team_a = value,
        TeamSide::B => bans.team_b = value,
    }
}

/// Derived match score: completed map wins, ignoring draws.
#[must_use]
pub fn derived_scores(match_state: &Match) -> (u16, u16) {
    let wins_a = match_state
        .maps
        .iter()
        .filter(|slot| slot.completed && slot.score_a > slot.score_b)
        .count();
    let wins_b = match_state
        .maps
        .iter()
        .filter(|slot| slot.completed && slot.score_b > slot.score_a)
        .count();
    let cap = usize::from(u16::MAX);
    (wins_a.min(cap) as u16, wins_b.min(cap) as u16)
}

/// The six talent slots that hold a [`TalentRef`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TalentSlot {
    /// First caster.
    Caster1,
    /// Second caster.
    Caster2,
    /// First panel member.
    Panel1,
    /// Second panel member.
    Panel2,
    /// Third panel member.
    Panel3,
    /// Interviewer.
    Interviewer,
}

impl TalentSlot {
    /// Every slot in display order.
    pub const ALL: [Self; 6] = [
        Self::Caster1,
        Self::Caster2,
        Self::Panel1,
        Self::Panel2,
        Self::Panel3,
        Self::Interviewer,
    ];

    /// Label used by the match controller.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Caster1 => "Caster 1",
            Self::Caster2 => "Caster 2",
            Self::Panel1 => "Analyst 1",
            Self::Panel2 => "Analyst 2",
            Self::Panel3 => "Analyst 3",
            Self::Interviewer => "Interviewer",
        }
    }

    /// Role used when an assignment is first created.
    #[must_use]
    pub const fn default_role(self) -> TalentType {
        match self {
            Self::Caster1 | Self::Caster2 => TalentType::Caster,
            Self::Panel1 | Self::Panel2 | Self::Panel3 => TalentType::Analyst,
            Self::Interviewer => TalentType::Interviewer,
        }
    }
}

impl MatchTalent {
    /// Returns the editable assignment rows.
    ///
    /// Older saves store up to six named assignments. Those become rows the
    /// first time the list is edited; until then they are returned as a
    /// read-only fallback so old projects keep their on-air talent.
    #[must_use]
    pub fn assignment_rows(&self) -> Vec<TalentAssignment> {
        if !self.assignments.is_empty() {
            return self.assignments.clone();
        }

        TalentSlot::ALL
            .into_iter()
            .filter_map(|slot| {
                self.slot(slot).map(|reference| TalentAssignment {
                    talent_id: Some(reference.talent_id.clone()),
                    role: reference.role,
                })
            })
            .collect()
    }

    /// Returns the assignment for a legacy named slot.
    #[must_use]
    pub fn slot(&self, slot: TalentSlot) -> Option<&TalentRef> {
        match slot {
            TalentSlot::Caster1 => self.caster1.as_ref(),
            TalentSlot::Caster2 => self.caster2.as_ref(),
            TalentSlot::Panel1 => self.panel1.as_ref(),
            TalentSlot::Panel2 => self.panel2.as_ref(),
            TalentSlot::Panel3 => self.panel3.as_ref(),
            TalentSlot::Interviewer => self.interviewer.as_ref(),
        }
    }

    /// Replaces one editable assignment row's talent and role.
    pub fn set_assignment(&mut self, index: usize, talent: Option<TalentId>, role: TalentType) {
        self.materialize_assignments();
        if let Some(row) = self.assignments.get_mut(index) {
            row.talent_id = talent;
            row.role = role;
        }
    }

    /// Appends a blank assignment row.
    pub fn add_assignment(&mut self) {
        self.materialize_assignments();
        self.assignments.push(TalentAssignment::default());
    }

    /// Removes one assignment row.
    pub fn remove_assignment(&mut self, index: usize) {
        self.materialize_assignments();
        if index < self.assignments.len() {
            self.assignments.remove(index);
        }
    }

    /// Moves legacy named assignments into the editable list and clears them so
    /// later edits are authoritative.
    fn materialize_assignments(&mut self) {
        if !self.assignments.is_empty() {
            return;
        }
        self.assignments = self.assignment_rows();
        self.caster1 = None;
        self.caster2 = None;
        self.panel1 = None;
        self.panel2 = None;
        self.panel3 = None;
        self.interviewer = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MatchStatus, Scoring};

    fn named(name: &str, a: u16, b: u16, completed: bool, chosen_by: Option<TeamSide>) -> MapSlot {
        MapSlot {
            name: name.to_owned(),
            game_mode_name: "Control".to_owned(),
            game_mode_manual: false,
            user_added: false,
            completed,
            score_a: a,
            score_b: b,
            chosen_by,
        }
    }

    #[test]
    fn a_new_match_has_format_sized_empty_maps_and_bans() {
        let match_state = new_match();
        assert_eq!(default_map_slots(1), 1);
        assert_eq!(default_map_slots(2), 3);
        assert_eq!(default_map_slots(3), 5);
        assert_eq!(default_map_slots(4), 7);
        assert_eq!(match_state.maps.len(), default_map_slots(3));
        assert_eq!(match_state.hero_bans.len(), default_map_slots(3));
        assert!(match_state.maps.iter().all(|map| map.name.is_empty()));
        assert!(
            match_state
                .hero_bans
                .iter()
                .all(|bans| bans.team_a.is_empty())
        );
        assert_eq!(match_state.first_to, 3);
        assert_eq!(match_state.status, MatchStatus::Pre);
        assert!(match_state.loser_picks);
        assert!(match_state.show_player_portraits);
        assert_eq!(match_state.scoring, Scoring::Derived);
        assert!(match_state.current_map.is_none());
    }

    #[test]
    fn derived_scores_count_completed_wins_and_ignore_draws() {
        let mut match_state = new_match();
        match_state.maps[0] = named("Ilios", 3, 1, true, Some(TeamSide::A));
        match_state.maps[1] = named("Nepal", 1, 3, true, Some(TeamSide::B));
        match_state.maps[2] = named("Lijiang", 2, 2, true, Some(TeamSide::A));
        match_state.maps[3] = named("Oasis", 3, 0, false, Some(TeamSide::A));
        assert_eq!(derived_scores(&match_state), (1, 1));
    }

    #[test]
    fn the_first_map_is_picked_by_a() {
        let match_state = new_match();
        assert_eq!(next_chooser(&match_state.maps, 0), TeamSide::A);
    }

    #[test]
    fn later_maps_are_picked_by_the_previous_loser() {
        let mut maps = new_match().maps;
        maps[0] = named("Ilios", 3, 1, true, Some(TeamSide::A));
        assert_eq!(next_chooser(&maps, 1), TeamSide::B);

        maps[1] = named("Nepal", 0, 3, true, Some(TeamSide::B));
        assert_eq!(next_chooser(&maps, 2), TeamSide::A);
    }

    #[test]
    fn draws_keep_the_previous_picker() {
        let mut maps = new_match().maps;
        maps[0] = named("Ilios", 2, 2, true, Some(TeamSide::B));
        assert_eq!(next_chooser(&maps, 1), TeamSide::B);
    }

    #[test]
    fn chooser_lookups_skip_empty_slots_and_default_to_a() {
        let mut maps = new_match().maps;
        maps[3] = named("Nepal", 0, 3, true, Some(TeamSide::A));
        assert_eq!(next_chooser(&maps, 4), TeamSide::A);
        assert_eq!(next_chooser(&maps, 2), TeamSide::A);
    }

    #[test]
    fn recalculating_loser_picks_clears_empty_slots() {
        let mut maps = new_match().maps;
        maps[0] = named("Ilios", 3, 1, true, None);
        maps[1] = named("Nepal", 1, 3, true, None);
        maps[2].name = "Lijiang".to_owned();
        recalculate_loser_picks(&mut maps);
        assert_eq!(maps[0].chosen_by, Some(TeamSide::A));
        assert_eq!(maps[1].chosen_by, Some(TeamSide::B));
        assert_eq!(maps[2].chosen_by, Some(TeamSide::A));
        assert!(maps[3..].iter().all(|map| map.chosen_by.is_none()));
    }

    #[test]
    fn naming_a_map_updates_its_mode_and_picker() {
        let mut match_state = new_match();
        match_state.maps[0] = named("Ilios", 3, 1, true, None);
        set_map_name(&mut match_state, 1, "Nepal", "Control");
        assert_eq!(match_state.maps[1].name, "Nepal");
        assert_eq!(match_state.maps[1].game_mode_name, "Control");
        assert_eq!(match_state.maps[1].chosen_by, Some(TeamSide::B));

        set_map_name(&mut match_state, 1, "", "Control");
        assert_eq!(match_state.maps[1].game_mode_name, "");
        assert_eq!(match_state.maps[1].chosen_by, None);
    }

    #[test]
    fn manual_picker_survives_when_loser_picks_is_off() {
        let mut match_state = new_match();
        match_state.loser_picks = false;
        match_state.maps[0] = named("Ilios", 3, 1, true, Some(TeamSide::B));
        set_map_name(&mut match_state, 1, "Nepal", "Control");
        assert_eq!(match_state.maps[1].chosen_by, None);
    }

    #[test]
    fn score_edits_only_update_the_next_picker() {
        let mut match_state = new_match();
        match_state.maps[0] = named("Ilios", 3, 1, true, Some(TeamSide::A));
        match_state.maps[1] = named("Nepal", 0, 0, false, Some(TeamSide::B));
        match_state.maps[2] = named("Lijiang", 0, 0, false, Some(TeamSide::A));

        set_map_scores(&mut match_state, 0, 1, 3);
        assert_eq!(match_state.maps[1].chosen_by, Some(TeamSide::A));
        assert_eq!(match_state.maps[2].chosen_by, Some(TeamSide::A));
    }

    #[test]
    fn insert_remove_and_move_keep_bans_aligned() {
        let mut match_state = new_match();
        match_state.maps[0] = named("Ilios", 0, 0, false, None);
        match_state.hero_bans[0].team_a = vec!["Tracer".to_owned()];
        match_state.current_map = Some(0);

        insert_map(&mut match_state, 1);
        assert_eq!(match_state.maps.len(), 6);
        assert_eq!(match_state.hero_bans.len(), 6);
        assert_eq!(match_state.current_map, Some(0));
        assert_eq!(match_state.hero_bans[0].team_a, vec!["Tracer".to_owned()]);

        assert_eq!(move_map(&mut match_state, 0, 1), Some(1));
        assert_eq!(match_state.maps[1].name, "Ilios");
        assert_eq!(match_state.hero_bans[1].team_a, vec!["Tracer".to_owned()]);
        assert_eq!(match_state.current_map, Some(1));

        remove_map(&mut match_state, 1);
        assert_eq!(match_state.maps.len(), 5);
        assert_eq!(match_state.hero_bans.len(), 5);
        assert_eq!(match_state.current_map, None);
        assert!(match_state.hero_bans[1].team_a.is_empty());
    }

    #[test]
    fn resetting_maps_and_bans_restores_empty_defaults() {
        let mut match_state = new_match();
        match_state.maps.truncate(2);
        match_state.hero_bans[0].team_a = vec!["Tracer".to_owned()];
        match_state.current_map = Some(0);

        reset_hero_bans(&mut match_state);
        assert_eq!(match_state.hero_bans.len(), 2);
        assert!(match_state.hero_bans[0].team_a.is_empty());

        reset_maps(&mut match_state);
        assert_eq!(match_state.maps.len(), default_map_slots(3));
        assert_eq!(match_state.hero_bans.len(), default_map_slots(3));
        assert!(match_state.current_map.is_none());
    }

    #[test]
    fn changing_first_to_adjusts_empty_maps_but_keeps_entered_tiebreakers() {
        let mut match_state = new_match();
        assert_eq!(match_state.maps.len(), 5);

        match_state.first_to = 4;
        resize_maps_for_first_to(&mut match_state);
        assert_eq!(match_state.maps.len(), 7);
        assert_eq!(match_state.hero_bans.len(), 7);

        match_state.first_to = 1;
        resize_maps_for_first_to(&mut match_state);
        assert_eq!(match_state.maps.len(), 1);
        assert_eq!(match_state.hero_bans.len(), 1);

        insert_map(&mut match_state, 1);
        match_state.maps[1].name = "Tiebreaker".to_owned();
        resize_maps_for_first_to(&mut match_state);
        assert_eq!(match_state.maps.len(), 2);
        assert_eq!(match_state.maps[1].name, "Tiebreaker");
    }

    #[test]
    fn trailing_derived_modes_do_not_create_tiebreakers() {
        let mut match_state = new_match();
        match_state.first_to = 1;
        match_state.maps.truncate(2);
        match_state.hero_bans.truncate(2);
        match_state.maps[0].name = "Ilios".to_owned();
        match_state.maps[1].game_mode_name = "Escort".to_owned();

        resize_maps_for_first_to(&mut match_state);

        assert_eq!(match_state.maps.len(), 1);
        assert_eq!(match_state.maps[0].name, "Ilios");
        assert_eq!(match_state.hero_bans.len(), 1);
    }

    #[test]
    fn a_manual_mode_only_slot_is_user_data() {
        let mut match_state = new_match();
        match_state.first_to = 1;
        match_state.maps.truncate(3);
        match_state.hero_bans.truncate(3);
        match_state.maps[0].name = "Ilios".to_owned();
        match_state.maps[1].game_mode_name = "Escort".to_owned();
        match_state.maps[2].game_mode_name = "Push".to_owned();
        match_state.maps[2].game_mode_manual = true;

        resize_maps_for_first_to(&mut match_state);

        // The trailing manual slot survives. The earlier derived-only slot is
        // kept too because removing it would shift the manual slot's position.
        assert_eq!(match_state.maps.len(), 3);
        assert_eq!(match_state.maps[2].game_mode_name, "Push");
        assert!(match_state.maps[2].game_mode_manual);
        assert_eq!(match_state.hero_bans.len(), 3);
    }

    #[test]
    fn hero_bans_replace_and_clear_per_team() {
        let mut match_state = new_match();
        set_first_ban_team(&mut match_state, 0, Some(TeamSide::B));
        set_hero_ban(&mut match_state, 0, TeamSide::A, "Tracer");
        set_hero_ban(&mut match_state, 0, TeamSide::B, "Winston");
        assert_eq!(match_state.hero_bans[0].first_ban_team, Some(TeamSide::B));
        assert_eq!(match_state.hero_bans[0].team_a, vec!["Tracer".to_owned()]);
        assert_eq!(match_state.hero_bans[0].team_b, vec!["Winston".to_owned()]);

        set_hero_ban(&mut match_state, 0, TeamSide::A, "");
        assert!(match_state.hero_bans[0].team_a.is_empty());
    }

    #[test]
    fn map_pool_is_alphabetical_and_deduped() {
        let mut match_state = new_match();
        toggle_map_pool(&mut match_state, "Nepal", true);
        toggle_map_pool(&mut match_state, "Ilios", true);
        toggle_map_pool(&mut match_state, "Nepal", true);
        assert_eq!(match_state.map_pool, vec!["Ilios", "Nepal"]);

        toggle_map_pool(&mut match_state, "Ilios", false);
        assert_eq!(match_state.map_pool, vec!["Nepal"]);
    }

    #[test]
    fn talent_assignments_support_dynamic_rows() {
        let mut talent = MatchTalent::default();
        talent.add_assignment();
        talent.set_assignment(
            0,
            Some(crate::TalentId::from_raw("talent-1")),
            TalentType::Caster,
        );
        assert_eq!(talent.assignment_rows().len(), 1);
        assert_eq!(
            talent.assignment_rows()[0]
                .talent_id
                .as_ref()
                .map(|id| id.as_str()),
            Some("talent-1")
        );

        talent.remove_assignment(0);
        assert!(talent.assignment_rows().is_empty());
    }
}
