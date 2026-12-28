//! Download rules ("PDFs go to Documents", "this site goes to that folder",
//! "skip files that already exist") and bandwidth schedules ("limit to
//! 500 KB/s between 9:00 and 18:00 on weekdays"). Each can be switched on
//! and off on its own.

use chrono::{Datelike, NaiveDateTime, Timelike};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::library::Category;
use crate::validation::ValidationError;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct RuleConditions {
    /// Sites: `example.com` matches it and its subdomains. Empty = any.
    pub domains: Vec<String>,
    /// File extensions without the dot (`pdf`, `mp3`). Empty = any.
    pub extensions: Vec<String>,
    /// Categories (from the file type). Empty = any.
    pub categories: Vec<Category>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RulePriority {
    /// Start before other waiting downloads.
    High,
    /// Wait behind other downloads.
    Low,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct RuleActions {
    /// Absolute folder to save into (when the download didn't pick one).
    #[ts(optional)]
    pub folder: Option<String>,
    /// Don't download when a file with the same name is already there.
    pub skip_if_exists: bool,
    /// Per-download speed limit in bytes/s.
    #[ts(optional, type = "number")]
    pub speed_limit_bps: Option<u64>,
    #[ts(optional)]
    pub priority: Option<RulePriority>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownloadRule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub conditions: RuleConditions,
    pub actions: RuleActions,
}

/// What a download looks like to the rules.
#[derive(Debug, Clone, Default)]
pub struct RuleInput<'a> {
    pub host: Option<&'a str>,
    pub extension: Option<&'a str>,
    pub category: Option<Category>,
}

/// The combined effect of the matching rules. For each action the first
/// enabled matching rule (in list order) that sets it wins.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RuleDecision {
    pub folder: Option<String>,
    pub skip_if_exists: bool,
    pub speed_limit_bps: Option<u64>,
    pub priority: Option<RulePriority>,
    /// Names of the rules that contributed, in order.
    pub matched: Vec<String>,
}

fn normalise_domain(d: &str) -> String {
    d.trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

fn normalise_ext(e: &str) -> String {
    e.trim().trim_start_matches('.').to_ascii_lowercase()
}

impl RuleConditions {
    #[must_use]
    pub fn matches(&self, input: &RuleInput<'_>) -> bool {
        let domain_ok = self.domains.is_empty()
            || input.host.is_some_and(|h| {
                let h = h.to_ascii_lowercase();
                self.domains
                    .iter()
                    .map(|d| normalise_domain(d))
                    .any(|d| !d.is_empty() && (h == d || h.ends_with(&format!(".{d}"))))
            });
        let ext_ok = self.extensions.is_empty()
            || input.extension.is_some_and(|e| {
                let e = e.to_ascii_lowercase();
                self.extensions.iter().any(|x| normalise_ext(x) == e)
            });
        let cat_ok = self.categories.is_empty()
            || input.category.is_some_and(|c| self.categories.contains(&c));
        domain_ok && ext_ok && cat_ok
    }

    fn is_empty(&self) -> bool {
        self.domains.is_empty() && self.extensions.is_empty() && self.categories.is_empty()
    }
}

impl RuleActions {
    fn is_empty(&self) -> bool {
        self.folder.is_none()
            && !self.skip_if_exists
            && self.speed_limit_bps.is_none()
            && self.priority.is_none()
    }
}

impl DownloadRule {
    pub fn validate(&self) -> Result<(), ValidationError> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(ValidationError::Setting(
                "a rule needs a name of 1–100 characters".into(),
            ));
        }
        if self.actions.is_empty() {
            return Err(ValidationError::Setting(format!(
                "rule “{name}” doesn't do anything"
            )));
        }
        if self.conditions.is_empty() && self.actions.folder.is_some() {
            return Err(ValidationError::Setting(format!(
                "rule “{name}” would send every download to one folder; add a site, file type or category"
            )));
        }
        if let Some(folder) = &self.actions.folder {
            let path = std::path::Path::new(folder.trim());
            if !path.is_absolute()
                || path
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(ValidationError::Setting(format!(
                    "rule “{name}”: the folder must be an absolute path without .."
                )));
            }
        }
        if self.actions.speed_limit_bps == Some(0) {
            return Err(ValidationError::Setting(format!(
                "rule “{name}”: the speed limit must be above 0"
            )));
        }
        for d in &self.conditions.domains {
            let d = normalise_domain(d);
            if d.is_empty() || d.contains('/') || d.contains(' ') {
                return Err(ValidationError::Setting(format!(
                    "rule “{name}”: “{d}” isn't a site name"
                )));
            }
        }
        for e in &self.conditions.extensions {
            let e = normalise_ext(e);
            if e.is_empty() || e.len() > 10 || !e.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(ValidationError::Setting(format!(
                    "rule “{name}”: “{e}” isn't a file type"
                )));
            }
        }
        Ok(())
    }
}

/// Applies the enabled rules in order.
#[must_use]
pub fn evaluate(rules: &[DownloadRule], input: &RuleInput<'_>) -> RuleDecision {
    let mut d = RuleDecision::default();
    for rule in rules
        .iter()
        .filter(|r| r.enabled && r.conditions.matches(input))
    {
        let mut used = false;
        if d.folder.is_none() && rule.actions.folder.is_some() {
            d.folder = rule.actions.folder.as_ref().map(|f| f.trim().to_owned());
            used = true;
        }
        if !d.skip_if_exists && rule.actions.skip_if_exists {
            d.skip_if_exists = true;
            used = true;
        }
        if d.speed_limit_bps.is_none() && rule.actions.speed_limit_bps.is_some() {
            d.speed_limit_bps = rule.actions.speed_limit_bps;
            used = true;
        }
        if d.priority.is_none() && rule.actions.priority.is_some() {
            d.priority = rule.actions.priority;
            used = true;
        }
        if used {
            d.matched.push(rule.name.clone());
        }
    }
    d
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BandwidthSchedule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Weekdays the window starts on: 0 = Monday … 6 = Sunday.
    pub days: Vec<u8>,
    /// Minutes after midnight (local time). An end before the start means
    /// the window runs past midnight.
    pub start_minute: u16,
    pub end_minute: u16,
    /// Bytes per second; 0 pauses nothing but means "no limit".
    #[ts(type = "number")]
    pub limit_bps: u64,
}

impl BandwidthSchedule {
    pub fn validate(&self) -> Result<(), ValidationError> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(ValidationError::Setting(
                "a schedule needs a name of 1–100 characters".into(),
            ));
        }
        if self.days.is_empty() || self.days.iter().any(|d| *d > 6) {
            return Err(ValidationError::Setting(format!(
                "schedule “{name}”: pick at least one day"
            )));
        }
        if self.start_minute > 1439
            || self.end_minute > 1439
            || self.start_minute == self.end_minute
        {
            return Err(ValidationError::Setting(format!(
                "schedule “{name}”: start and end must be different times of day"
            )));
        }
        if self.limit_bps == 0 {
            return Err(ValidationError::Setting(format!(
                "schedule “{name}”: the limit must be above 0"
            )));
        }
        Ok(())
    }

    /// Whether the window covers `now` (local time).
    #[must_use]
    pub fn active_at(&self, now: NaiveDateTime) -> bool {
        if !self.enabled {
            return false;
        }
        let minute = u16::try_from(now.hour() * 60 + now.minute()).unwrap_or(0);
        let today = u8::try_from(now.weekday().num_days_from_monday()).unwrap_or(0);
        let yesterday = (today + 6) % 7;
        if self.start_minute < self.end_minute {
            self.days.contains(&today) && (self.start_minute..self.end_minute).contains(&minute)
        } else {
            // Overnight: the part after midnight belongs to the start day.
            (self.days.contains(&today) && minute >= self.start_minute)
                || (self.days.contains(&yesterday) && minute < self.end_minute)
        }
    }
}

/// The tightest limit among active schedules, with its name.
#[must_use]
pub fn active_limit(schedules: &[BandwidthSchedule], now: NaiveDateTime) -> Option<(u64, String)> {
    schedules
        .iter()
        .filter(|s| s.active_at(now))
        .min_by_key(|s| s.limit_bps)
        .map(|s| (s.limit_bps, s.name.clone()))
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    fn rule(name: &str, conditions: RuleConditions, actions: RuleActions) -> DownloadRule {
        DownloadRule {
            id: name.into(),
            name: name.into(),
            enabled: true,
            conditions,
            actions,
        }
    }

    fn folder(f: &str) -> RuleActions {
        RuleActions {
            folder: Some(f.into()),
            ..RuleActions::default()
        }
    }

    #[test]
    fn brief_examples_work_and_rules_toggle_independently() {
        let mut rules = vec![
            rule(
                "PDFs to Documents",
                RuleConditions {
                    extensions: vec![".PDF".into()],
                    ..Default::default()
                },
                folder("/Users/me/Documents"),
            ),
            rule(
                "Audio to Music",
                RuleConditions {
                    categories: vec![Category::Audio, Category::Podcast],
                    ..Default::default()
                },
                folder("/Users/me/Music"),
            ),
            rule(
                "Example site",
                RuleConditions {
                    domains: vec!["https://www.example.com/".into()],
                    ..Default::default()
                },
                folder("/Users/me/Example"),
            ),
            rule(
                "Skip existing",
                RuleConditions::default(),
                RuleActions {
                    skip_if_exists: true,
                    ..Default::default()
                },
            ),
        ];
        let pdf = RuleInput {
            host: Some("cdn.other.org"),
            extension: Some("pdf"),
            category: Some(Category::Document),
        };
        let d = evaluate(&rules, &pdf);
        assert_eq!(d.folder.as_deref(), Some("/Users/me/Documents"));
        assert!(d.skip_if_exists);
        assert_eq!(d.matched, vec!["PDFs to Documents", "Skip existing"]);

        let song = RuleInput {
            host: Some("files.example.com"),
            extension: Some("mp3"),
            category: Some(Category::Audio),
        };
        assert_eq!(
            evaluate(&rules, &song).folder.as_deref(),
            Some("/Users/me/Music"),
            "first match wins"
        );
        rules[1].enabled = false;
        assert_eq!(
            evaluate(&rules, &song).folder.as_deref(),
            Some("/Users/me/Example")
        );
        let lookalike = RuleInput {
            host: Some("notexample.com"),
            ..Default::default()
        };
        assert_eq!(evaluate(&rules, &lookalike).folder, None);
    }

    #[test]
    fn rules_are_validated() {
        let ok = rule(
            "PDFs",
            RuleConditions {
                extensions: vec!["pdf".into()],
                ..Default::default()
            },
            folder("/Docs"),
        );
        assert!(ok.validate().is_ok());
        let mut bad = ok.clone();
        bad.actions.folder = Some("relative/dir".into());
        assert!(bad.validate().is_err());
        let mut bad = ok.clone();
        bad.actions = RuleActions::default();
        assert!(bad.validate().is_err(), "does nothing");
        let mut bad = ok.clone();
        bad.conditions = RuleConditions::default();
        assert!(bad.validate().is_err(), "folder for everything");
        let mut bad = ok;
        bad.conditions.extensions = vec!["p df".into()];
        assert!(bad.validate().is_err());
    }

    fn at(day: u32, h: u32, m: u32) -> NaiveDateTime {
        // 2026-12-28 is a Monday.
        (NaiveDate::from_ymd_opt(2026, 12, 28).unwrap() + chrono::Days::new(u64::from(day)))
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    #[test]
    fn schedules_cover_their_window_including_overnight() {
        let work = BandwidthSchedule {
            id: "w".into(),
            name: "Work hours".into(),
            enabled: true,
            days: vec![0, 1, 2, 3, 4],
            start_minute: 9 * 60,
            end_minute: 18 * 60,
            limit_bps: 500_000,
        };
        assert!(work.active_at(at(0, 9, 0)));
        assert!(!work.active_at(at(0, 18, 0)));
        assert!(!work.active_at(at(5, 12, 0)), "Saturday");

        let night = BandwidthSchedule {
            id: "n".into(),
            name: "Night".into(),
            enabled: true,
            days: vec![4],
            start_minute: 23 * 60,
            end_minute: 6 * 60,
            limit_bps: 100_000,
        };
        assert!(night.active_at(at(4, 23, 30)), "Friday night");
        assert!(night.active_at(at(5, 5, 59)), "Saturday early morning");
        assert!(
            !night.active_at(at(4, 5, 0)),
            "Friday early morning belongs to Thursday"
        );

        let both = [
            work.clone(),
            BandwidthSchedule {
                limit_bps: 200_000,
                name: "Tighter".into(),
                ..work
            },
        ];
        assert_eq!(
            active_limit(&both, at(0, 10, 0)),
            Some((200_000, "Tighter".into()))
        );
        assert_eq!(active_limit(&both, at(0, 20, 0)), None);
    }
}
