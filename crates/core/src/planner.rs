use crate::fsrs::{retrievability, CardState, FsrsWeights};
use crate::models::{
    CefrBand, ClipItemLink, ErrorLogEntry, Item, LearnerProfile, MediaClip, MediaSource, Modality,
    Register, TurnLog, UserProgress,
};
use crate::taxonomy::ErrorCategory;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const MAX_SESSION_ITEMS: usize = 12;
pub const MAX_BACKLOG_DRIP_PER_SESSION: usize = 2;
pub const SOFT_GATE_READINESS_THRESHOLD: f64 = 0.80;

#[derive(Debug, Clone)]
pub struct PlannerInput {
    pub profile: LearnerProfile,
    pub items: Vec<Item>,
    pub progress: Vec<UserProgress>,
    pub recent_turn_logs: Vec<TurnLog>,
    pub recent_error_logs: Vec<ErrorLogEntry>,
    pub clips: Vec<MediaClip>,
    pub clip_items: Vec<ClipItemLink>,
    pub sources: Vec<MediaSource>,
    pub now: DateTime<Utc>,
    pub minutes_override: Option<u32>,
    pub focus_override: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedReviewItem {
    pub item_id: String,
    pub modality: Modality,
    pub french: String,
    pub spoken_form: Option<String>,
    pub english: String,
    pub register: Register,
    pub cefr_band: CefrBand,
    pub state: CardState,
    pub stability: f64,
    pub retrievability: f64,
    pub recent_context_snippets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeakSpotExample {
    pub prompt: String,
    pub user_answer: String,
    pub correction: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedWeakSpot {
    pub category: ErrorCategory,
    pub count_30d: usize,
    pub recent_examples: Vec<WeakSpotExample>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedFrontierItem {
    pub item_id: String,
    pub french: String,
    pub spoken_form: Option<String>,
    pub english: String,
    pub register: Register,
    pub cefr_band: CefrBand,
    pub grammar_cluster: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlannedClip {
    pub clip_id: String,
    pub source_title: String,
    pub dialect: String,
    pub transcript: String,
    pub wpm: f64,
    pub known_ratio: f64,
    pub target_item_ids: Vec<String>,
    pub score: f64,
    pub audio_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStats {
    pub total_due_available: usize,
    pub selected_due: usize,
    pub selected_weak_spots: usize,
    pub selected_frontier: usize,
    pub selected_clips: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyPlan {
    pub plan_date: String,
    pub target_minutes: u32,
    pub focus: Option<String>,
    pub target_dialect: String,
    pub cefr_estimate: CefrBand,
    pub due_reviews: Vec<PlannedReviewItem>,
    pub weak_spots: Vec<PlannedWeakSpot>,
    pub frontier_items: Vec<PlannedFrontierItem>,
    pub recommended_clips: Vec<PlannedClip>,
    pub tutor_instructions: String,
    pub stats: PlanStats,
}

pub fn build_daily_plan(input: &PlannerInput) -> DailyPlan {
    let weights = FsrsWeights::from_json_opt(input.profile.fsrs_weights_json.as_deref());
    let minutes = input
        .minutes_override
        .unwrap_or(input.profile.daily_minutes)
        .clamp(5, 120);
    let total_budget = ((minutes / 2) as usize).clamp(2, MAX_SESSION_ITEMS);
    let focus_lower = input
        .focus_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let item_map: HashMap<&str, &Item> = input.items.iter().map(|i| (i.id.as_str(), i)).collect();

    // Collect up to last 2 non-empty context snippets per item_id (newest first)
    let mut snippets_by_item: HashMap<&str, Vec<String>> = HashMap::new();
    let mut sorted_turns: Vec<&TurnLog> = input.recent_turn_logs.iter().collect();
    sorted_turns.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    for t in sorted_turns {
        if let Some(snippet) = t.context_snippet.as_deref().map(str::trim) {
            if !snippet.is_empty() {
                let entry = snippets_by_item.entry(t.item_id.as_str()).or_default();
                if entry.len() < 2 && !entry.iter().any(|s| s == snippet) {
                    entry.push(snippet.to_string());
                }
            }
        }
    }

    // 1. Chronic weak spots (~20%): top 1-2 error categories in last 30 days
    let cutoff_30d = input.now - Duration::days(30);
    let mut errors_by_cat: HashMap<ErrorCategory, Vec<&ErrorLogEntry>> = HashMap::new();
    for err in &input.recent_error_logs {
        if err.created_at >= cutoff_30d {
            errors_by_cat.entry(err.category).or_default().push(err);
        }
    }
    let mut weak_spots: Vec<PlannedWeakSpot> = errors_by_cat
        .into_iter()
        .map(|(cat, mut entries)| {
            entries.sort_by_key(|a| std::cmp::Reverse(a.created_at));
            let count_30d = entries.len();
            let recent_examples = entries
                .into_iter()
                .take(2)
                .map(|e| WeakSpotExample {
                    prompt: e.prompt.clone(),
                    user_answer: e.user_answer.clone(),
                    correction: e.correction.clone(),
                    created_at: e.created_at,
                })
                .collect();
            PlannedWeakSpot {
                category: cat,
                count_30d,
                recent_examples,
            }
        })
        .collect();
    weak_spots.sort_by(|a, b| {
        b.count_30d
            .cmp(&a.count_30d)
            .then_with(|| {
                let a_latest = a.recent_examples.first().map(|e| e.created_at);
                let b_latest = b.recent_examples.first().map(|e| e.created_at);
                b_latest.cmp(&a_latest)
            })
            .then_with(|| a.category.cmp(&b.category))
    });
    weak_spots.truncate(2);

    // 2. Budget split: ~60% due reviews, ~20% frontier (1-2 items), never exceeding total_budget
    let weak_slot_reserve = weak_spots.len().min(2);
    let frontier_quota = ((total_budget as f64) * 0.20).round().clamp(1.0, 2.0) as usize;
    let due_quota = ((total_budget as f64) * 0.60)
        .round()
        .max(1.0)
        .min(total_budget.saturating_sub(frontier_quota) as f64) as usize;

    // Gather due progress items
    struct DueCandidate<'a> {
        progress: &'a UserProgress,
        item: &'a Item,
        r: f64,
        tier: u8,
        focus_match: bool,
    }

    let mut due_candidates: Vec<DueCandidate<'_>> = Vec::new();
    let mut all_due_item_ids: HashSet<&str> = HashSet::new();
    let mut progress_by_item: HashMap<&str, Vec<&UserProgress>> = HashMap::new();

    for p in &input.progress {
        progress_by_item
            .entry(p.item_id.as_str())
            .or_default()
            .push(p);
        let is_due = p.next_review_at.is_some_and(|due_at| due_at <= input.now);
        if !is_due {
            continue;
        }
        let Some(item) = item_map.get(p.item_id.as_str()).copied() else {
            continue;
        };
        all_due_item_ids.insert(item.id.as_str());
        let elapsed_days = p
            .last_review_at
            .map(|lr| (input.now - lr).num_seconds().max(0) as f64 / 86_400.0)
            .unwrap_or(0.0);
        let r = retrievability(elapsed_days, p.stability, &weights);
        // Tier 0: optimal forgetting zone [0.75, 0.90]
        // Tier 1: recently due / learning (R > 0.90)
        // Tier 2: deeply forgotten backlog (R < 0.75) -> drip-fed
        let tier = if (0.75..=0.90).contains(&r) {
            0
        } else if r > 0.90 {
            1
        } else {
            2
        };
        let focus_match = matches_focus(item, Some(p.modality), focus_lower.as_deref());
        due_candidates.push(DueCandidate {
            progress: p,
            item,
            r,
            tier,
            focus_match,
        });
    }

    let total_due_available = due_candidates.len();
    due_candidates.sort_by(|a, b| {
        b.focus_match
            .cmp(&a.focus_match)
            .then_with(|| a.tier.cmp(&b.tier))
            .then_with(|| match a.tier {
                // Inside optimal forgetting zone: lowest R (closest to 0.75) first
                0 => a.r.total_cmp(&b.r),
                // Recently due: lowest R first
                1 => a.r.total_cmp(&b.r),
                // Deeply forgotten backlog: highest R first (easiest to rescue)
                _ => b.r.total_cmp(&a.r),
            })
            .then_with(|| a.item.id.cmp(&b.item.id))
    });

    // Reserve capacity; if weak spots empty, due reviews can use remaining budget up to total_budget - frontier_quota
    let effective_due_cap = due_quota
        .max(total_budget.saturating_sub(frontier_quota + weak_slot_reserve))
        .min(total_budget);

    let mut due_reviews: Vec<PlannedReviewItem> = Vec::new();
    let mut backlog_drip_count = 0usize;
    for cand in due_candidates {
        if due_reviews.len() >= effective_due_cap {
            break;
        }
        if cand.tier == 2 {
            if backlog_drip_count >= MAX_BACKLOG_DRIP_PER_SESSION {
                continue;
            }
            backlog_drip_count += 1;
        }
        let snippets = snippets_by_item
            .get(cand.item.id.as_str())
            .cloned()
            .unwrap_or_default();
        due_reviews.push(PlannedReviewItem {
            item_id: cand.item.id.clone(),
            modality: cand.progress.modality,
            french: cand.item.french.clone(),
            spoken_form: cand.item.spoken_form.clone(),
            english: cand.item.english.clone(),
            register: cand.item.register,
            cefr_band: cand.item.cefr_band,
            state: cand.progress.state,
            stability: cand.progress.stability,
            retrievability: cand.r,
            recent_context_snippets: snippets,
        });
    }

    // 3. Frontier (i+1): 1-2 new items unlocked via soft readiness gates
    let unlocked_bands = compute_unlocked_bands(
        &input.profile,
        &item_map,
        &input.progress,
        &weights,
        input.now,
    );
    let started_item_ids: HashSet<&str> =
        input.progress.iter().map(|p| p.item_id.as_str()).collect();

    let mut frontier_candidates: Vec<&Item> = input
        .items
        .iter()
        .filter(|item| {
            !started_item_ids.contains(item.id.as_str()) && unlocked_bands.contains(&item.cefr_band)
        })
        .collect();

    let prefers_quebec = input.profile.target_dialect.eq_ignore_ascii_case("fr-QC");
    frontier_candidates.sort_by(|a, b| {
        let a_focus = matches_focus(a, None, focus_lower.as_deref());
        let b_focus = matches_focus(b, None, focus_lower.as_deref());
        let a_qc = prefers_quebec && matches!(a.register, Register::Quebec | Register::Spoken);
        let b_qc = prefers_quebec && matches!(b.register, Register::Quebec | Register::Spoken);
        b_focus
            .cmp(&a_focus)
            .then_with(|| b_qc.cmp(&a_qc))
            .then_with(|| a.cefr_band.cmp(&b.cefr_band))
            .then_with(|| {
                a.frequency_rank
                    .unwrap_or(i64::MAX)
                    .cmp(&b.frequency_rank.unwrap_or(i64::MAX))
            })
            .then_with(|| a.id.cmp(&b.id))
    });

    let remaining_for_frontier = total_budget
        .saturating_sub(due_reviews.len())
        .min(frontier_quota);
    let frontier_items: Vec<PlannedFrontierItem> = frontier_candidates
        .into_iter()
        .take(remaining_for_frontier)
        .map(|item| PlannedFrontierItem {
            item_id: item.id.clone(),
            french: item.french.clone(),
            spoken_form: item.spoken_form.clone(),
            english: item.english.clone(),
            register: item.register,
            cefr_band: item.cefr_band,
            grammar_cluster: item.grammar_cluster.clone(),
        })
        .collect();

    // 4. Matched Podcast Clips (1-2 clips)
    let source_map: HashMap<&str, &MediaSource> =
        input.sources.iter().map(|s| (s.id.as_str(), s)).collect();
    let mut items_by_clip: HashMap<&str, Vec<&str>> = HashMap::new();
    for link in &input.clip_items {
        items_by_clip
            .entry(link.clip_id.as_str())
            .or_default()
            .push(link.item_id.as_str());
    }

    let weak_cat_strings: HashSet<&str> = weak_spots.iter().map(|w| w.category.as_str()).collect();

    let mut scored_clips: Vec<PlannedClip> = input
        .clips
        .iter()
        .map(|clip| {
            let linked = items_by_clip
                .get(clip.id.as_str())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let mut known_count = 0usize;
            let mut has_due_target = false;
            let mut has_weak_target = false;
            let mut target_is_mature = false;
            let mut target_is_learning = false;

            for &item_id in linked {
                if all_due_item_ids.contains(item_id) {
                    has_due_target = true;
                }
                if let Some(item) = item_map.get(item_id) {
                    if let Some(cluster) = item.grammar_cluster.as_deref() {
                        if weak_cat_strings
                            .iter()
                            .any(|c| cluster.contains(c) || c.contains(cluster))
                        {
                            has_weak_target = true;
                        }
                    }
                }
                if let Some(progs) = progress_by_item.get(item_id) {
                    let listening_prog = progs
                        .iter()
                        .copied()
                        .find(|p| p.modality == Modality::Listening)
                        .or_else(|| progs.first().copied());
                    if let Some(p) = listening_prog {
                        let elapsed = p
                            .last_review_at
                            .map(|lr| (input.now - lr).num_seconds().max(0) as f64 / 86_400.0)
                            .unwrap_or(0.0);
                        let r = retrievability(elapsed, p.stability, &weights);
                        if r >= 0.70 || (p.reps > 0 && p.stability >= 2.0) {
                            known_count += 1;
                        }
                        if p.stability >= 14.0 {
                            target_is_mature = true;
                        } else {
                            target_is_learning = true;
                        }
                    } else {
                        target_is_learning = true;
                    }
                } else {
                    target_is_learning = true;
                }
            }

            let known_ratio = if linked.is_empty() {
                0.0
            } else {
                known_count as f64 / linked.len() as f64
            };

            let mut score = 0.0;
            // Ideal i+1 comprehension window: 85-95% known
            if (0.85..=0.95).contains(&known_ratio) {
                score += 50.0;
            } else if (0.70..=1.0).contains(&known_ratio) {
                score += 25.0;
            } else if !linked.is_empty() {
                score += known_ratio * 15.0 + (linked.len().min(6) as f64);
            }

            if has_due_target {
                score += 25.0;
            }
            if has_weak_target {
                score += 15.0;
            }

            // WPM preference: 110-145 WPM for learning items; 150+ WPM for mature listening reviews
            if target_is_mature && !target_is_learning {
                if clip.wpm >= 150.0 {
                    score += 20.0;
                } else if clip.wpm >= 130.0 {
                    score += 8.0;
                }
            } else if (110.0..=145.0).contains(&clip.wpm) {
                score += 20.0;
            } else {
                let dist = (clip.wpm - 127.5).abs();
                score += (12.0 - dist * 0.15).max(0.0);
            }

            // Freshness bonus
            score += 10.0 / (1.0 + clip.play_count as f64);

            let source = source_map.get(clip.source_id.as_str()).copied();
            let source_title = source
                .map(|s| s.title.clone())
                .unwrap_or_else(|| "Podcast".to_string());
            let dialect = source
                .map(|s| s.dialect.clone())
                .unwrap_or_else(|| input.profile.target_dialect.clone());
            if dialect.eq_ignore_ascii_case(&input.profile.target_dialect) {
                score += 5.0;
            }

            PlannedClip {
                clip_id: clip.id.clone(),
                source_title,
                dialect,
                transcript: clip.transcript.clone(),
                wpm: clip.wpm,
                known_ratio,
                target_item_ids: linked.iter().map(|s| (*s).to_string()).collect(),
                score,
                audio_url: format!("/api/player/audio/{}", clip.id),
            }
        })
        .collect();

    scored_clips.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.clip_id.cmp(&b.clip_id))
    });
    scored_clips.truncate(2);

    let tutor_instructions = build_tutor_instructions(
        &input.profile,
        minutes,
        input.focus_override.as_deref(),
        &scored_clips,
    );

    let stats = PlanStats {
        total_due_available,
        selected_due: due_reviews.len(),
        selected_weak_spots: weak_spots.len(),
        selected_frontier: frontier_items.len(),
        selected_clips: scored_clips.len(),
    };

    DailyPlan {
        plan_date: input.now.format("%Y-%m-%d").to_string(),
        target_minutes: minutes,
        focus: input.focus_override.clone(),
        target_dialect: input.profile.target_dialect.clone(),
        cefr_estimate: input.profile.cefr_estimate,
        due_reviews,
        weak_spots,
        frontier_items,
        recommended_clips: scored_clips,
        tutor_instructions,
        stats,
    }
}

fn matches_focus(item: &Item, modality: Option<Modality>, focus_lower: Option<&str>) -> bool {
    let Some(focus) = focus_lower else {
        return false;
    };
    if let Some(m) = modality {
        if m.as_str() == focus {
            return true;
        }
    }
    item.grammar_cluster
        .as_deref()
        .is_some_and(|c| c.to_lowercase().contains(focus))
        || item.register.as_str() == focus
        || item.french.to_lowercase().contains(focus)
        || item.english.to_lowercase().contains(focus)
}

fn compute_unlocked_bands(
    profile: &LearnerProfile,
    item_map: &HashMap<&str, &Item>,
    progress: &[UserProgress],
    weights: &FsrsWeights,
    now: DateTime<Utc>,
) -> HashSet<CefrBand> {
    let mut unlocked: HashSet<CefrBand> = HashSet::new();
    for &band in CefrBand::ALL {
        if band <= profile.cefr_estimate {
            unlocked.insert(band);
        }
    }

    let mut r_by_band: HashMap<CefrBand, Vec<f64>> = HashMap::new();
    for p in progress {
        if p.reps == 0 {
            continue;
        }
        let Some(item) = item_map.get(p.item_id.as_str()) else {
            continue;
        };
        let elapsed = p
            .last_review_at
            .map(|lr| (now - lr).num_seconds().max(0) as f64 / 86_400.0)
            .unwrap_or(0.0);
        let r = retrievability(elapsed, p.stability, weights);
        r_by_band.entry(item.cefr_band).or_default().push(r);
    }

    // Unlock the next CEFR band when active items in the previous band have mean R >= 0.80
    for &band in CefrBand::ALL {
        if unlocked.contains(&band) {
            continue;
        }
        if let Some(prev) = band.prev() {
            if let Some(vals) = r_by_band.get(&prev) {
                if vals.len() >= 3 {
                    let mean_r = vals.iter().sum::<f64>() / vals.len() as f64;
                    if mean_r >= SOFT_GATE_READINESS_THRESHOLD {
                        unlocked.insert(band);
                    }
                }
            }
        }
    }

    unlocked
}

fn build_tutor_instructions(
    profile: &LearnerProfile,
    minutes: u32,
    focus: Option<&str>,
    clips: &[PlannedClip],
) -> String {
    let clip_hint = if let Some(first) = clips.first() {
        format!(
            "Riff naturally on today's podcast clip from '{}' ({:.0} WPM): \"{}\".",
            first.source_title, first.wpm, first.transcript
        )
    } else {
        format!(
            "Weave practice around learner topics: {}.",
            profile.topics.join(", ")
        )
    };
    let focus_hint = focus
        .map(|f| format!(" Session focus override: {f}."))
        .unwrap_or_default();

    format!(
        "Speak French in {} ({}) for this ~{} min session.{} Avoid English unless the learner asks twice. \
         Drill spoken_form contractions alongside standard French. Avoid repeating recent_context_snippets. \
         Call log_turn incrementally every 2-3 exchanges using objective behavioral flags (never send FSRS grades or raw SQL). \
         {} Call end_session when wrapping up.",
        profile.target_dialect,
        profile.cefr_estimate,
        minutes,
        focus_hint,
        clip_hint
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ItemType;
    use chrono::TimeZone;

    fn sample_profile(now: DateTime<Utc>) -> LearnerProfile {
        LearnerProfile {
            target_dialect: "fr-QC".into(),
            cefr_estimate: CefrBand::B1,
            topics: vec!["markets".into(), "finance".into()],
            daily_minutes: 20,
            fsrs_weights_json: None,
            desired_retention: 0.90,
            updated_at: now,
        }
    }

    fn make_item(id: &str, band: CefrBand, rank: i64) -> Item {
        Item {
            id: id.into(),
            item_type: ItemType::Word,
            french: format!("mot_{id}"),
            lemma_key: format!("mot_{id}"),
            spoken_form: None,
            english: format!("word_{id}"),
            register: Register::Neutral,
            cefr_band: band,
            grammar_cluster: Some(format!("cluster_{band}")),
            frequency_rank: Some(rank),
        }
    }

    #[test]
    fn planner_caps_backlog_and_prioritizes_forgetting_zone() {
        let now = Utc.with_ymd_and_hms(2026, 12, 8, 12, 0, 0).unwrap();
        let mut items = Vec::new();
        let mut progress = Vec::new();

        // 15 deeply forgotten backlog items (stability 1.0, last reviewed 60 days ago -> R << 0.75)
        for i in 0..15 {
            let id = format!("old_{i:02}");
            items.push(make_item(&id, CefrBand::B1, i as i64));
            progress.push(UserProgress {
                item_id: id,
                modality: Modality::Production,
                stability: 1.0,
                difficulty: 5.0,
                reps: 3,
                lapses: 1,
                state: CardState::Review,
                last_review_at: Some(now - Duration::days(60)),
                next_review_at: Some(now - Duration::days(59)),
            });
        }

        // 4 optimal forgetting-zone items (stability 10.0, last reviewed 15 days ago -> R ~ 0.86)
        for i in 0..4 {
            let id = format!("opt_{i:02}");
            items.push(make_item(&id, CefrBand::B1, 100 + i as i64));
            progress.push(UserProgress {
                item_id: id,
                modality: Modality::Production,
                stability: 10.0,
                difficulty: 5.0,
                reps: 4,
                lapses: 0,
                state: CardState::Review,
                last_review_at: Some(now - Duration::days(15)),
                next_review_at: Some(now - Duration::days(5)),
            });
        }

        // 2 frontier items
        items.push(make_item("new_01", CefrBand::B1, 1));
        items.push(make_item("new_02", CefrBand::B1, 2));

        let plan = build_daily_plan(&PlannerInput {
            profile: sample_profile(now),
            items,
            progress,
            recent_turn_logs: vec![TurnLog {
                id: "t1".into(),
                session_id: "s1".into(),
                item_id: "opt_00".into(),
                modality: Modality::Production,
                recalled: true,
                needed_hint: false,
                primed_in_prompt: false,
                error_severity: crate::fsrs::ErrorSeverity::None,
                computed_grade: 3,
                elapsed_days: 5.0,
                context_snippet: Some("Café à Montréal".into()),
                created_at: now - Duration::days(1),
            }],
            recent_error_logs: vec![ErrorLogEntry {
                id: "e1".into(),
                session_id: Some("s1".into()),
                category: ErrorCategory::GenderAgreement,
                prompt: "Translate: the bank".into(),
                user_answer: "le banque".into(),
                correction: "la banque".into(),
                created_at: now - Duration::days(2),
            }],
            clips: vec![],
            clip_items: vec![],
            sources: vec![],
            now,
            minutes_override: Some(60), // would be 30 items if uncapped
            focus_override: None,
        });

        // Total due + frontier must respect MAX_SESSION_ITEMS (12)
        assert!(plan.due_reviews.len() + plan.frontier_items.len() <= MAX_SESSION_ITEMS);
        // All 4 optimal forgetting-zone items must appear first
        let first_four: Vec<&str> = plan
            .due_reviews
            .iter()
            .take(4)
            .map(|r| r.item_id.as_str())
            .collect();
        assert!(first_four.iter().all(|id| id.starts_with("opt_")));
        // Deeply forgotten backlog drip-fed at most MAX_BACKLOG_DRIP_PER_SESSION (2)
        let old_count = plan
            .due_reviews
            .iter()
            .filter(|r| r.item_id.starts_with("old_"))
            .count();
        assert!(old_count <= MAX_BACKLOG_DRIP_PER_SESSION);
        // Context snippet attached to opt_00
        let opt0 = plan
            .due_reviews
            .iter()
            .find(|r| r.item_id == "opt_00")
            .unwrap();
        assert_eq!(opt0.recent_context_snippets, vec!["Café à Montréal"]);
        // Weak spot captured
        assert_eq!(plan.weak_spots.len(), 1);
        assert_eq!(plan.weak_spots[0].category, ErrorCategory::GenderAgreement);
    }

    #[test]
    fn planner_unlocks_next_cefr_band_via_soft_readiness_gate() {
        let now = Utc.with_ymd_and_hms(2026, 12, 8, 12, 0, 0).unwrap();
        let mut items = Vec::new();
        let mut progress = Vec::new();

        // 3 strong B1 active items (R ~ 0.95 >= 0.80)
        for i in 0..3 {
            let id = format!("b1_{i}");
            items.push(make_item(&id, CefrBand::B1, i));
            progress.push(UserProgress {
                item_id: id,
                modality: Modality::Reading,
                stability: 20.0,
                difficulty: 4.0,
                reps: 5,
                lapses: 0,
                state: CardState::Review,
                last_review_at: Some(now - Duration::days(3)),
                next_review_at: Some(now + Duration::days(17)),
            });
        }
        // Only unseen item is B2 -> should unlock!
        items.push(make_item("b2_new", CefrBand::B2, 1));

        let plan = build_daily_plan(&PlannerInput {
            profile: sample_profile(now),
            items,
            progress,
            recent_turn_logs: vec![],
            recent_error_logs: vec![],
            clips: vec![],
            clip_items: vec![],
            sources: vec![],
            now,
            minutes_override: None,
            focus_override: None,
        });
        assert_eq!(plan.frontier_items.len(), 1);
        assert_eq!(plan.frontier_items[0].item_id, "b2_new");
    }

    #[test]
    fn planner_prefers_i_plus_1_and_target_wpm_clips() {
        let now = Utc.with_ymd_and_hms(2026, 12, 8, 12, 0, 0).unwrap();
        let mut items = Vec::new();
        let mut progress = Vec::new();
        for i in 0..10 {
            let id = format!("w_{i:02}");
            items.push(make_item(&id, CefrBand::B1, i));
            if i < 9 {
                progress.push(UserProgress {
                    item_id: id,
                    modality: Modality::Listening,
                    stability: 10.0,
                    difficulty: 5.0,
                    reps: 3,
                    lapses: 0,
                    state: CardState::Review,
                    last_review_at: Some(now - Duration::days(2)),
                    next_review_at: Some(if i == 0 {
                        now - Duration::hours(1)
                    } else {
                        now + Duration::days(8)
                    }),
                });
            }
        }

        let source = MediaSource {
            id: "src_1".into(),
            feed_id: None,
            guid: "g1".into(),
            title: "Les marchés en mouvement".into(),
            published_at: Some(now),
            dialect: "fr-QC".into(),
            source_url: None,
            ingested_at: now,
        };

        let clip_ideal = MediaClip {
            id: "clip_ideal".into(),
            source_id: "src_1".into(),
            start_ms: 0,
            end_ms: 6000,
            r2_audio_key: "clips/clip_ideal.opus".into(),
            byte_size: 24000,
            transcript: "Le marché boursier monte.".into(),
            word_timestamps_json: "[]".into(),
            wpm: 130.0,
            play_count: 0,
            last_played_at: None,
            created_at: now,
        };
        let clip_too_fast = MediaClip {
            id: "clip_fast".into(),
            wpm: 210.0,
            r2_audio_key: "clips/clip_fast.opus".into(),
            ..clip_ideal.clone()
        };

        // Link 10 items (9 known + 1 unknown = 90% known, 1 due) to clip_ideal
        let mut links = Vec::new();
        for i in 0..10 {
            links.push(ClipItemLink {
                clip_id: "clip_ideal".into(),
                item_id: format!("w_{i:02}"),
            });
        }
        // Link only unknown item to clip_fast
        links.push(ClipItemLink {
            clip_id: "clip_fast".into(),
            item_id: "w_09".into(),
        });

        let plan = build_daily_plan(&PlannerInput {
            profile: sample_profile(now),
            items,
            progress,
            recent_turn_logs: vec![],
            recent_error_logs: vec![],
            clips: vec![clip_too_fast, clip_ideal],
            clip_items: links,
            sources: vec![source],
            now,
            minutes_override: None,
            focus_override: None,
        });
        assert_eq!(plan.recommended_clips[0].clip_id, "clip_ideal");
        assert!((plan.recommended_clips[0].known_ratio - 0.90).abs() < 1e-9);
    }
}
