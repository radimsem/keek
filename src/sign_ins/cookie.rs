use super::Domain;
use chrono::{DateTime, TimeDelta, Utc};
use std::collections::BTreeMap;
use std::fmt;

pub struct Cookie {
    pub host: String,
    pub name: String,
    pub value: String,
    pub path: String,
    pub expires: Option<DateTime<Utc>>,
    pub created: DateTime<Utc>,
    pub last_access: DateTime<Utc>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
}

/// A sign-in cookie without an expiry would end at the sandbox browser's first restart.
const SESSION_COOKIE_KEPT: TimeDelta = TimeDelta::hours(24);

impl Cookie {
    pub(super) fn kept_until(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        self.expires.unwrap_or(now + SESSION_COOKIE_KEPT)
    }

    pub(super) fn is_live(&self, now: DateTime<Utc>) -> bool {
        live(self.expires, now)
    }
}

/// Whether a cookie expiring at `expires` outlives `now`; one without an expiry always does.
fn live(expires: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    expires.is_none_or(|expires| expires > now)
}

impl fmt::Debug for Cookie {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Cookie")
            .field("host", &self.host)
            .field("name", &self.name)
            .field("value", &"<hidden>")
            .field("path", &self.path)
            .field("expires", &self.expires)
            .field("created", &self.created)
            .field("last_access", &self.last_access)
            .field("secure", &self.secure)
            .field("http_only", &self.http_only)
            .field("same_site", &self.same_site)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SameSite {
    Unspecified,
    None,
    Lax,
    Strict,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DomainSummary {
    pub domain: Domain,
    pub cookies: usize,
    pub last_used: DateTime<Utc>,
}

/// Folds the live ones of `(host, last access, expiry)` rows into one summary per domain,
/// ordered by domain.
pub(super) fn summarize(
    rows: Vec<(String, DateTime<Utc>, Option<DateTime<Utc>>)>,
    now: DateTime<Utc>,
) -> Vec<DomainSummary> {
    let mut domains = BTreeMap::<Domain, DomainSummary>::new();
    for (host, last_access, _) in rows
        .into_iter()
        .filter(|(_, _, expires)| live(*expires, now))
    {
        let domain = Domain::from_host(&host);
        let summary = domains
            .entry(domain.clone())
            .or_insert_with(|| DomainSummary {
                domain,
                cookies: 0,
                last_used: last_access,
            });
        summary.cookies += 1;
        summary.last_used = summary.last_used.max(last_access);
    }
    domains.into_values().collect()
}

pub fn last_use_words(now: DateTime<Utc>, then: DateTime<Utc>) -> String {
    match (now.date_naive() - then.date_naive()).num_days() {
        ..=0 => "used today".into(),
        1 => "used yesterday".into(),
        days @ 2..=6 => format!("used {days} days ago"),
        7..=13 => "used last week".into(),
        days @ 14..=29 => format!("used {} weeks ago", days / 7),
        30..=59 => "used last month".into(),
        days => format!("used {} months ago", days / 30),
    }
}

#[cfg(test)]
mod tests {
    use super::{Cookie, SameSite, last_use_words};
    use chrono::{DateTime, TimeDelta, Utc};

    #[test]
    fn a_cookie_never_prints_its_value() {
        let now = "2026-12-07T10:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let cookie = Cookie {
            host: "example.test".into(),
            name: "session".into(),
            value: "made-up-secret".into(),
            path: "/".into(),
            expires: None,
            created: now,
            last_access: now,
            secure: true,
            http_only: true,
            same_site: SameSite::Lax,
        };

        let debug = format!("{cookie:?}");
        assert!(!debug.contains(cookie.value.as_str()));
        assert!(debug.contains("value: \"<hidden>\""));
    }

    #[test]
    fn last_use_reads_as_days_weeks_and_months() {
        let now = "2026-12-07T00:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let yesterday = now - TimeDelta::seconds(1);
        assert_eq!(last_use_words(now, yesterday), "used yesterday");

        for (days, expected) in [
            (0, "used today"),
            (2, "used 2 days ago"),
            (6, "used 6 days ago"),
            (7, "used last week"),
            (13, "used last week"),
            (14, "used 2 weeks ago"),
            (29, "used 4 weeks ago"),
            (30, "used last month"),
            (59, "used last month"),
            (60, "used 2 months ago"),
            (95, "used 3 months ago"),
        ] {
            assert_eq!(last_use_words(now, now - TimeDelta::days(days)), expected);
        }
    }
}
