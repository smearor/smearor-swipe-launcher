use std::str::FromStr;

/// Fallback zones when `world_clocks` is not configured.
const DEFAULT_WORLD_CLOCKS: &[&str] = &["Europe/Berlin", "America/New_York", "Asia/Tokyo", "Australia/Sydney"];

/// A configured world-clock zone of the `clock_world_grid` view.
///
/// Pairs a resolved IANA timezone with a short display label derived
/// from the zone name (last path component, underscores as spaces).
#[derive(Debug, Clone)]
pub struct WorldClock {
    /// The resolved IANA timezone (e.g. `Europe/Berlin`).
    pub zone: chrono_tz::Tz,
    /// The display label (e.g. `"New York"` for `America/New_York`).
    pub label: String,
}

impl WorldClock {
    /// Parses the `world_clocks` array of a widget config into zones.
    ///
    /// Entries that fail to resolve are skipped; falls back to
    /// [`DEFAULT_WORLD_CLOCKS`] when the key is absent or parses to an
    /// empty list.
    pub fn from_config(config: &serde_json::Value) -> Vec<Self> {
        let clocks = config
            .get("world_clocks")
            .and_then(|value| value.as_array())
            .map(|entries| Self::parse_specs(entries.iter().filter_map(|entry| entry.as_str())))
            .unwrap_or_default();
        if clocks.is_empty() {
            Self::parse_specs(DEFAULT_WORLD_CLOCKS.iter().copied())
        } else {
            clocks
        }
    }

    /// Parses an iterator of IANA zone specs, skipping unresolvable entries.
    pub fn parse_specs<'a>(specs: impl Iterator<Item = &'a str>) -> Vec<Self> {
        specs.filter_map(|spec| Self::from_str(spec).ok()).collect()
    }
}

impl FromStr for WorldClock {
    type Err = chrono_tz::ParseError;

    /// Parses an IANA zone name such as `"America/New_York"` or `"UTC"`.
    /// The label is the last `/`-separated component with `_` rendered
    /// as a space (`America/New_York` → `"New York"`).
    fn from_str(spec: &str) -> Result<Self, Self::Err> {
        let zone = chrono_tz::Tz::from_str(spec.trim())?;
        let label = spec.trim().rsplit('/').next().unwrap_or(spec.trim()).replace('_', " ");
        Ok(Self { zone, label })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iana_name_into_zone_and_city_label() {
        let world = WorldClock::from_str("America/New_York").expect("valid zone");
        assert_eq!(world.label, "New York");
        assert_eq!(world.zone, chrono_tz::America::New_York);
    }

    #[test]
    fn rejects_unknown_zone_names() {
        assert!(WorldClock::from_str("Middle/Earth").is_err());
    }
}
