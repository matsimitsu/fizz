use anyhow::{Result, anyhow};
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use std::str::FromStr;

pub trait TimeProvider: Send + Sync {
    fn now(&self) -> DateTime<Local>;
}

pub struct SystemTimeProvider;

impl TimeProvider for SystemTimeProvider {
    fn now(&self) -> DateTime<Local> {
        Local::now()
    }
}

pub struct MockTimeProvider {
    anchor_time: DateTime<Local>,
}

impl MockTimeProvider {
    pub fn new(anchor_time: DateTime<Local>) -> Self {
        Self { anchor_time }
    }

    pub fn new_utc(utc_time: DateTime<Utc>) -> Self {
        Self {
            anchor_time: utc_time.with_timezone(&Local),
        }
    }
}

impl TimeProvider for MockTimeProvider {
    fn now(&self) -> DateTime<Local> {
        self.anchor_time
    }
}

pub struct DateTimeParser<T: TimeProvider> {
    time_provider: T,
}

impl<T: TimeProvider> DateTimeParser<T> {
    pub fn new(time_provider: T) -> Self {
        Self { time_provider }
    }

    pub fn parse(&self, input: &str) -> Result<DateTime<Utc>> {
        let now = self.time_provider.now();

        if input.trim().is_empty() || input == "today" {
            return Ok(now.with_timezone(&Utc));
        }

        // Parse HH:MM format (today + time)
        if let Ok(time) = NaiveTime::parse_from_str(input, "%H:%M") {
            let today = now.date_naive();
            let datetime = today.and_time(time);
            return Ok(Local
                .from_local_datetime(&datetime)
                .single()
                .ok_or_else(|| anyhow!("Invalid datetime"))?
                .with_timezone(&Utc));
        }

        // Parse "yesterday" (defaults to 00:00)
        if input == "yesterday" {
            let yesterday = now
                .date_naive()
                .pred_opt()
                .ok_or_else(|| anyhow!("Could not calculate yesterday"))?;
            let datetime = yesterday.and_time(NaiveTime::from_hms_opt(0, 0, 0).unwrap());
            return Ok(Local
                .from_local_datetime(&datetime)
                .single()
                .ok_or_else(|| anyhow!("Invalid datetime"))?
                .with_timezone(&Utc));
        }

        // Parse "yesterday HH:MM" or "today HH:MM"
        if let Some(time_part) = input.strip_prefix("yesterday ") {
            if let Ok(time) = NaiveTime::parse_from_str(time_part, "%H:%M") {
                let yesterday = now
                    .date_naive()
                    .pred_opt()
                    .ok_or_else(|| anyhow!("Could not calculate yesterday"))?;
                let datetime = yesterday.and_time(time);
                return Ok(Local
                    .from_local_datetime(&datetime)
                    .single()
                    .ok_or_else(|| anyhow!("Invalid datetime"))?
                    .with_timezone(&Utc));
            }
        }

        // Parse "today HH:MM"
        if let Some(time_part) = input.strip_prefix("today ") {
            if let Ok(time) = NaiveTime::parse_from_str(time_part, "%H:%M") {
                let today = now.date_naive();
                let datetime = today.and_time(time);
                return Ok(Local
                    .from_local_datetime(&datetime)
                    .single()
                    .ok_or_else(|| anyhow!("Invalid datetime"))?
                    .with_timezone(&Utc));
            }
        }

        // Parse weekday names with optional time
        let parts: Vec<&str> = input.split_whitespace().collect();
        if !parts.is_empty() {
            if let Ok(weekday) = parts[0].parse::<Weekday>() {
                let time = if parts.len() > 1 {
                    NaiveTime::parse_from_str(parts[1], "%H:%M")?
                } else {
                    NaiveTime::from_hms_opt(0, 0, 0).unwrap()
                };

                let target_date = self.find_last_occurrence_of_weekday(now.date_naive(), weekday);
                let datetime = target_date.and_time(time);
                return Ok(Local
                    .from_local_datetime(&datetime)
                    .single()
                    .ok_or_else(|| anyhow!("Invalid datetime"))?
                    .with_timezone(&Utc));
            }
        }

        Err(anyhow!("Unable to parse datetime: {}", input))
    }

    fn find_last_occurrence_of_weekday(
        &self,
        from_date: NaiveDate,
        target_weekday: Weekday,
    ) -> NaiveDate {
        let mut date = from_date;

        // If today is the target weekday, we want last week's occurrence
        if date.weekday() == target_weekday {
            date = date.pred_opt().unwrap();
        }

        // Go back until we find the target weekday
        while date.weekday() != target_weekday {
            date = date.pred_opt().unwrap();
        }

        date
    }
}

#[derive(Debug, Clone)]
pub struct DateTimeArg {
    pub datetime: DateTime<Utc>,
}

impl FromStr for DateTimeArg {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        let parser = DateTimeParser::new(SystemTimeProvider);
        let datetime = parser.parse(s)?;
        Ok(DateTimeArg { datetime })
    }
}

impl DateTimeArg {
    pub fn into_datetime(self) -> DateTime<Utc> {
        self.datetime
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DurationComparison {
    GreaterThan(f32),
    LessThan(f32),
}

impl DurationComparison {
    pub fn matches(&self, value_ms: f32) -> bool {
        match self {
            DurationComparison::GreaterThan(threshold) => value_ms >= *threshold,
            DurationComparison::LessThan(threshold) => value_ms <= *threshold,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DurationArg {
    pub comparison: DurationComparison,
}

impl FromStr for DurationArg {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self> {
        let parser = DurationParser::new();
        let comparison = parser.parse(s)?;
        Ok(DurationArg { comparison })
    }
}

impl DurationArg {
    pub fn matches(&self, latency_ms: f32) -> bool {
        self.comparison.matches(latency_ms)
    }
}

pub struct DurationParser;

impl Default for DurationParser {
    fn default() -> Self {
        Self::new()
    }
}

impl DurationParser {
    pub fn new() -> Self {
        Self
    }

    pub fn parse(&self, input: &str) -> Result<DurationComparison> {
        let input = input.trim();

        // Check for comparison operator
        let (operator, value_str) = if let Some(stripped) = input.strip_prefix('>') {
            (">", stripped)
        } else if let Some(stripped) = input.strip_prefix('<') {
            ("<", stripped)
        } else {
            (">", input) // Default to greater than
        };

        // Parse value and unit
        let (value, unit) = if let Some(stripped) = value_str.strip_suffix("ms") {
            (stripped.parse::<f32>()?, "ms")
        } else if let Some(stripped) = value_str.strip_suffix('s') {
            (stripped.parse::<f32>()?, "s")
        } else {
            (value_str.parse::<f32>()?, "ms") // Default to milliseconds
        };

        // Convert to milliseconds
        let value_ms = match unit {
            "s" => value * 1000.0,
            "ms" => value,
            _ => unreachable!(),
        };

        // Create comparison
        let comparison = match operator {
            ">" => DurationComparison::GreaterThan(value_ms),
            "<" => DurationComparison::LessThan(value_ms),
            _ => unreachable!(),
        };

        Ok(comparison)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn create_test_parser(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        min: u32,
    ) -> DateTimeParser<MockTimeProvider> {
        // Create the anchor time in UTC for consistent testing
        let utc_anchor = Utc
            .with_ymd_and_hms(year, month, day, hour, min, 0)
            .unwrap();
        DateTimeParser::new(MockTimeProvider::new_utc(utc_anchor))
    }

    #[test]
    fn test_empty_and_today() {
        let parser = create_test_parser(2024, 8, 15, 10, 30); // Thursday

        let result = parser.parse("").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-15 10:30"
        );

        let result = parser.parse("today").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-15 10:30"
        );
    }

    #[test]
    fn test_time_only() {
        let parser = create_test_parser(2024, 8, 15, 10, 30); // Thursday

        let result = parser.parse("14:00").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-15 12:00"
        );

        let result = parser.parse("09:15").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-15 07:15"
        );
    }

    #[test]
    fn test_yesterday() {
        let parser = create_test_parser(2024, 8, 15, 10, 30); // Thursday

        // Test "yesterday" without time (should default to 00:00)
        let result = parser.parse("yesterday").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-13 22:00"
        );

        let result = parser.parse("yesterday 14:00").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-14 12:00"
        );

        let result = parser.parse("yesterday 09:15").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-14 07:15"
        );
    }

    #[test]
    fn test_today_with_time() {
        let parser = create_test_parser(2024, 8, 15, 10, 30); // Thursday

        let result = parser.parse("today 14:00").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-15 12:00"
        );

        let result = parser.parse("today 16:00").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-15 14:00"
        );
    }

    #[test]
    fn test_weekdays() {
        let parser = create_test_parser(2024, 8, 15, 10, 30); // Thursday Aug 15

        // Test Friday (should be last Friday = Aug 9)
        let result = parser.parse("friday 14:00").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-09 12:00"
        );

        // Test Monday (should be last Monday = Aug 12)
        let result = parser.parse("monday 09:00").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-12 07:00"
        );

        // Test Wednesday (should be last Wednesday = Aug 14)
        let result = parser.parse("wednesday").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-13 22:00"
        );
    }

    #[test]
    fn test_case_insensitive_weekdays() {
        let parser = create_test_parser(2024, 8, 15, 10, 30);

        let result = parser.parse("Friday 14:00").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-09 12:00"
        );

        let result = parser.parse("MONDAY 09:00").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-12 07:00"
        );
    }

    #[test]
    fn test_current_weekday() {
        let parser = create_test_parser(2024, 8, 15, 10, 30); // Thursday

        // If today is Thursday, "thursday" should refer to last Thursday
        let result = parser.parse("thursday 14:00").unwrap();
        assert_eq!(
            result.format("%Y-%m-%d %H:%M").to_string(),
            "2024-08-08 12:00"
        );
    }

    #[test]
    fn test_invalid_input() {
        let parser = create_test_parser(2024, 8, 15, 10, 30);

        assert!(parser.parse("invalid").is_err());
        assert!(parser.parse("25:00").is_err());
        assert!(parser.parse("yesterday 25:00").is_err());
    }

    #[test]
    fn test_duration_parser_basic() {
        let parser = DurationParser::new();

        // Test basic number (defaults to milliseconds and greater than)
        let result = parser.parse("100").unwrap();
        assert_eq!(result, DurationComparison::GreaterThan(100.0));

        // Test explicit greater than
        let result = parser.parse(">100").unwrap();
        assert_eq!(result, DurationComparison::GreaterThan(100.0));

        // Test less than
        let result = parser.parse("<100").unwrap();
        assert_eq!(result, DurationComparison::LessThan(100.0));
    }

    #[test]
    fn test_duration_parser_units() {
        let parser = DurationParser::new();

        // Test milliseconds
        let result = parser.parse("100ms").unwrap();
        assert_eq!(result, DurationComparison::GreaterThan(100.0));

        // Test seconds
        let result = parser.parse("10s").unwrap();
        assert_eq!(result, DurationComparison::GreaterThan(10000.0));

        // Test less than 1 second
        let result = parser.parse("<1s").unwrap();
        assert_eq!(result, DurationComparison::LessThan(1000.0));
    }

    #[test]
    fn test_duration_parser_combinations() {
        let parser = DurationParser::new();

        let result = parser.parse(">500ms").unwrap();
        assert_eq!(result, DurationComparison::GreaterThan(500.0));

        let result = parser.parse("<2s").unwrap();
        assert_eq!(result, DurationComparison::LessThan(2000.0));

        let result = parser.parse(">1s").unwrap();
        assert_eq!(result, DurationComparison::GreaterThan(1000.0));
    }

    #[test]
    fn test_duration_comparison_matches() {
        let gt_100 = DurationComparison::GreaterThan(100.0);
        assert!(gt_100.matches(100.0));
        assert!(gt_100.matches(150.0));
        assert!(!gt_100.matches(99.0));

        let lt_100 = DurationComparison::LessThan(100.0);
        assert!(lt_100.matches(100.0));
        assert!(lt_100.matches(50.0));
        assert!(!lt_100.matches(150.0));
    }

    #[test]
    fn test_duration_arg_from_str() {
        let arg: DurationArg = "100".parse().unwrap();
        assert!(arg.matches(100.0));
        assert!(arg.matches(150.0));
        assert!(!arg.matches(99.0));

        let arg: DurationArg = "<1s".parse().unwrap();
        assert!(arg.matches(500.0));
        assert!(arg.matches(1000.0));
        assert!(!arg.matches(1500.0));
    }

    #[test]
    fn test_duration_parser_invalid() {
        let parser = DurationParser::new();

        assert!(parser.parse("invalid").is_err());
        assert!(parser.parse(">").is_err());
        assert!(parser.parse("<").is_err());
        assert!(parser.parse("100x").is_err());
    }
}
