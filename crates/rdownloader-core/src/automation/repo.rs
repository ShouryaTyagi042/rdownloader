//! Persistence for download rules and bandwidth schedules.

use chrono::{DateTime, Utc};

use super::rules::{BandwidthSchedule, DownloadRule, RuleActions, RuleConditions};
use crate::db::Database;
use crate::error::{CoreError, Result};

#[derive(Debug, Clone)]
pub struct RulesRepository {
    db: Database,
}

fn encode<T: serde::Serialize>(key: &str, v: &T) -> Result<String> {
    serde_json::to_string(v).map_err(|source| CoreError::SettingEncode {
        key: key.into(),
        source,
    })
}

fn decode<T: serde::de::DeserializeOwned>(what: &str, s: &str) -> Result<T> {
    serde_json::from_str(s).map_err(|_| CoreError::Corrupt(format!("invalid {what} JSON")))
}

impl RulesRepository {
    #[must_use]
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// Rules in evaluation order.
    pub async fn rules(&self) -> Result<Vec<DownloadRule>> {
        sqlx::query!(
            r#"SELECT id AS "id!", name, enabled AS "enabled!: bool", conditions, actions
               FROM download_rules ORDER BY position, created_at"#
        )
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|r| {
            Ok(DownloadRule {
                id: r.id,
                name: r.name,
                enabled: r.enabled,
                conditions: decode::<RuleConditions>("rule conditions", &r.conditions)?,
                actions: decode::<RuleActions>("rule actions", &r.actions)?,
            })
        })
        .collect()
    }

    /// Inserts or updates a rule. New rules go to the end of the list.
    pub async fn save_rule(&self, rule: &DownloadRule) -> Result<()> {
        let now: DateTime<Utc> = Utc::now();
        let conditions = encode("conditions", &rule.conditions)?;
        let actions = encode("actions", &rule.actions)?;
        let name = rule.name.trim();
        sqlx::query!(
            "INSERT INTO download_rules (id, name, enabled, position, conditions, actions, created_at, updated_at)
             VALUES (?1, ?2, ?3, (SELECT COALESCE(MAX(position), 0) + 1 FROM download_rules), ?4, ?5, ?6, ?6)
             ON CONFLICT (id) DO UPDATE SET name = ?2, enabled = ?3, conditions = ?4, actions = ?5, updated_at = ?6",
            rule.id,
            name,
            rule.enabled,
            conditions,
            actions,
            now
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn delete_rule(&self, id: &str) -> Result<bool> {
        Ok(sqlx::query!("DELETE FROM download_rules WHERE id = ?1", id)
            .execute(self.db.pool())
            .await?
            .rows_affected()
            > 0)
    }

    /// Sets the evaluation order; ids not listed keep their relative order after.
    pub async fn reorder_rules(&self, ids: &[String]) -> Result<()> {
        let mut tx = self.db.begin_write().await?;
        for (i, id) in ids.iter().enumerate() {
            let pos = i64::try_from(i).unwrap_or(i64::MAX);
            sqlx::query!(
                "UPDATE download_rules SET position = ?2 WHERE id = ?1",
                id,
                pos
            )
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn schedules(&self) -> Result<Vec<BandwidthSchedule>> {
        sqlx::query!(
            r#"SELECT id AS "id!", name, enabled AS "enabled!: bool", days, start_minute, end_minute, limit_bps
               FROM bandwidth_schedules ORDER BY created_at"#
        )
        .fetch_all(self.db.pool())
        .await?
        .into_iter()
        .map(|r| {
            Ok(BandwidthSchedule {
                id: r.id,
                name: r.name,
                enabled: r.enabled,
                days: decode("schedule days", &r.days)?,
                start_minute: u16::try_from(r.start_minute).unwrap_or(0),
                end_minute: u16::try_from(r.end_minute).unwrap_or(0),
                limit_bps: u64::try_from(r.limit_bps).unwrap_or(0),
            })
        })
        .collect()
    }

    pub async fn save_schedule(&self, s: &BandwidthSchedule) -> Result<()> {
        let now: DateTime<Utc> = Utc::now();
        let days = encode("days", &s.days)?;
        let name = s.name.trim();
        let limit = i64::try_from(s.limit_bps).unwrap_or(i64::MAX);
        sqlx::query!(
            "INSERT INTO bandwidth_schedules (id, name, enabled, days, start_minute, end_minute, limit_bps, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
             ON CONFLICT (id) DO UPDATE SET name = ?2, enabled = ?3, days = ?4, start_minute = ?5,
               end_minute = ?6, limit_bps = ?7, updated_at = ?8",
            s.id,
            name,
            s.enabled,
            days,
            s.start_minute,
            s.end_minute,
            limit,
            now
        )
        .execute(self.db.pool())
        .await?;
        Ok(())
    }

    pub async fn delete_schedule(&self, id: &str) -> Result<bool> {
        Ok(
            sqlx::query!("DELETE FROM bandwidth_schedules WHERE id = ?1", id)
                .execute(self.db.pool())
                .await?
                .rows_affected()
                > 0,
        )
    }
}
