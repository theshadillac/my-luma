//! Open-Meteo data and request scheduling. API/cache temperatures remain Celsius;
//! presentation units never change the request or invalidate a cached reading.
use crate::i18n::Language;
use crate::model::Preferences;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::HashSet;

pub const REFRESH_SECONDS: i64 = 15 * 60;
pub const MAX_CACHE_AGE: i64 = 6 * 60 * 60;
/// A reading older than this is shown as the last one saved, not as current.
pub const STALE_AGE: i64 = 60 * 60;
const RETRY_SECONDS: i64 = 5 * 60;
/// Retries while there is no usable forecast yet, e.g. right after boot before the network
/// is up (upstream v3.12.1, #375).
const INITIAL_RETRY_SECONDS: [i64; 5] = [10, 20, 30, 60, 120];

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Location {
    pub name: String,
    pub region: String,
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
}
impl Location {
    pub fn parse(value: &Value) -> Option<Self> {
        let latitude = value.get("latitude")?.as_f64()?;
        let longitude = value.get("longitude")?.as_f64()?;
        let name = label(value.get("name"));
        if name.is_empty()
            || !latitude.is_finite()
            || !longitude.is_finite()
            || latitude.abs() > 90.
            || longitude.abs() > 180.
        {
            return None;
        }
        Some(Self {
            name,
            region: label(value.get("region").or_else(|| value.get("admin1"))),
            country: label(value.get("country")),
            latitude,
            longitude,
        })
    }
    pub fn key(&self) -> String {
        format!(
            "{:.4},{:.4}",
            if self.latitude == 0. {
                0.
            } else {
                self.latitude
            },
            if self.longitude == 0. {
                0.
            } else {
                self.longitude
            }
        )
    }
    pub fn detail(&self) -> String {
        let mut parts = Vec::new();
        for part in [&self.region, &self.country] {
            if !part.is_empty() && part != &self.name && !parts.contains(&part.as_str()) {
                parts.push(part.as_str());
            }
        }
        parts.join(", ")
    }
}
fn label(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect()
}
pub fn deserialize_location<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Location>, D::Error> {
    Ok(Location::parse(&Value::deserialize(deserializer)?))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    #[default]
    Celsius,
    Fahrenheit,
}
impl Unit {
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Celsius => "°C",
            Self::Fahrenheit => "°F",
        }
    }
}
pub fn deserialize_unit<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Unit, D::Error> {
    Ok(
        if Value::deserialize(deserializer)?.as_str() == Some("fahrenheit") {
            Unit::Fahrenheit
        } else {
            Unit::Celsius
        },
    )
}
pub fn deserialize_enabled<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(deserializer)? != Value::Bool(false))
}
pub fn format_temperature(celsius: f64, unit: Unit) -> String {
    let value = if unit == Unit::Fahrenheit {
        celsius * 9. / 5. + 32.
    } else {
        celsius
    };
    // Match JavaScript Math.round, including negative half-degree ties.
    format!("{}{}", (value + 0.5).floor() as i32, unit.symbol())
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Reading {
    pub temperature: f64,
    pub code: u8,
    pub is_day: bool,
    /// The next five days, today first, when the service returned them.
    #[serde(default)]
    pub daily: Option<[Day; 5]>,
    /// Today's sunrise and sunset, Unix seconds, when the service returned them.
    #[serde(default)]
    pub sun: Option<(i64, i64)>,
}

/// One day of the 5-day forecast, in Celsius like the current reading.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Day {
    /// 0 = Monday … 6 = Sunday, in the location's own time zone.
    pub weekday: u8,
    pub high: f64,
    pub low: f64,
    pub code: u8,
}
impl Day {
    fn valid(self) -> bool {
        self.weekday < 7
            && self.code <= 99
            && self.high.is_finite()
            && self.low.is_finite()
            && (-100.0..=70.0).contains(&self.high)
            && (-100.0..=70.0).contains(&self.low)
            && self.low <= self.high
    }
}

/// Today's sunrise and sunset from Open-Meteo's `daily` block, when both are sensible.
pub fn parse_sun(value: &Value) -> Option<(i64, i64)> {
    let daily = &value["daily"];
    let rise = daily["sunrise"].as_array()?.first()?.as_i64()?;
    let set = daily["sunset"].as_array()?.first()?.as_i64()?;
    (rise < set && set - rise < 86_400).then_some((rise, set))
}

/// Reads Open-Meteo's `daily` block (unixtime dates at local midnight plus the location's
/// UTC offset). Anything missing or out of range gives no forecast, never a partial one.
pub fn parse_daily(value: &Value) -> Option<[Day; 5]> {
    let daily = &value["daily"];
    let offset = value["utc_offset_seconds"].as_i64().unwrap_or(0);
    let column = |name: &str| daily[name].as_array().filter(|a| a.len() >= 5);
    let (times, codes, highs, lows) = (
        column("time")?,
        column("weather_code")?,
        column("temperature_2m_max")?,
        column("temperature_2m_min")?,
    );
    let mut days = [Day {
        weekday: 0,
        high: 0.,
        low: 0.,
        code: 0,
    }; 5];
    for (index, day) in days.iter_mut().enumerate() {
        let time = times[index].as_i64()?;
        let code = codes[index]
            .as_f64()
            .filter(|n| n.fract() == 0. && (0.0..=99.0).contains(n))?;
        // 1970-01-01 was a Thursday (3 when Monday is 0).
        let local_days = (time + offset).div_euclid(86_400);
        *day = Day {
            weekday: ((local_days + 3).rem_euclid(7)) as u8,
            high: highs[index].as_f64()?,
            low: lows[index].as_f64()?,
            code: code as u8,
        };
        if !day.valid() {
            return None;
        }
    }
    Some(days)
}
impl Reading {
    pub fn valid(self) -> bool {
        self.temperature.is_finite()
            && (-100.0..=70.0).contains(&self.temperature)
            && self.code <= 99
    }
}
pub fn parse_reading(value: &Value) -> Result<Reading, String> {
    let current = &value["current"];
    let temperature = current["temperature_2m"].as_f64();
    let code = current["weather_code"]
        .as_f64()
        .filter(|n| n.fract() == 0. && (0.0..=99.0).contains(n));
    let day = current["is_day"].as_f64().filter(|n| *n == 0. || *n == 1.);
    if let (Some(temperature), Some(code), Some(day)) = (temperature, code, day) {
        let reading = Reading {
            temperature,
            code: code as u8,
            is_day: day == 1.,
            daily: parse_daily(value),
            sun: parse_sun(value),
        };
        if reading.valid() {
            return Ok(reading);
        }
    }
    Err("The weather service returned an unreadable reading.".into())
}
pub fn parse_locations(value: &Value) -> Result<Vec<Location>, String> {
    if !value.is_object()
        || value["error"] == true
        || value.get("results").is_some_and(|v| !v.is_array())
    {
        return Err("The location service returned an unreadable response.".into());
    }
    let mut seen = HashSet::new();
    Ok(value
        .get("results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(20)
        .filter_map(Location::parse)
        .filter(|place| seen.insert(place.key()))
        .take(6)
        .collect())
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Cache {
    pub key: String,
    pub updated_at: i64,
    pub reading: Reading,
}
impl Cache {
    pub fn age(&self, now: i64) -> Option<i64> {
        now.checked_sub(self.updated_at)
            .filter(|age| (0..=MAX_CACHE_AGE).contains(age) && self.reading.valid())
    }
}

pub struct Condition {
    pub key: &'static str,
    pub icon: &'static str,
}
/// The condition shown for a forecast day: always the daytime variant.
pub fn day_condition(day: Day) -> Condition {
    condition(Reading {
        temperature: 0.,
        code: day.code,
        is_day: true,
        daily: None,
        sun: None,
    })
}
pub fn condition(reading: Reading) -> Condition {
    let (key, icon) = match reading.code {
        0 if reading.is_day => ("clearSkies", "sun"),
        0 => ("clearNight", "moon"),
        1 => ("mostlyClear", "partly-cloudy"),
        2 => ("partlyCloudy", "partly-cloudy"),
        3 => ("overcast", "cloud"),
        45 | 48 => ("fog", "fog"),
        51 | 53 | 55 | 56 | 57 => ("drizzle", "drizzle"),
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => ("rain", "rain"),
        71 | 73 | 75 | 77 | 85 | 86 => ("snow", "snow"),
        95 | 96 | 99 => ("thunderstorms", "storm"),
        _ => ("currentWeather", "cloud"),
    };
    Condition { key, icon }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Search {
        id: u64,
        query: String,
        language: Language,
    },
    Forecast {
        id: u64,
        location: Location,
    },
    Persist(Cache),
    ClearCache,
}

#[derive(Default, Serialize)]
pub struct Weather {
    pub query: String,
    pub results: Vec<Location>,
    pub searching: bool,
    pub message: Option<String>,
    pub cache: Option<Cache>,
    pub failed: bool,
    /// The reading shown is over an hour old (the TV slept, or the service was away).
    #[serde(skip)]
    pub stale: bool,
    pub loading: bool,
    #[serde(skip)]
    search_id: u64,
    #[serde(skip)]
    forecast_id: u64,
    #[serde(skip)]
    active_key: Option<String>,
    #[serde(skip)]
    pending: Option<(u64, String)>,
    #[serde(skip)]
    next_fetch: i64,
    #[serde(skip)]
    initial_failures: usize,
    #[serde(skip)]
    active_home: bool,
}
impl Weather {
    pub fn generations(&self) -> (u64, u64) {
        (self.search_id, self.forecast_id)
    }
    pub fn fetching(&self) -> bool {
        self.pending.is_some()
    }
    pub fn edit(&mut self, query: String) {
        self.query = query
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect();
        self.cancel_search();
    }
    pub fn cancel_search(&mut self) {
        self.search_id += 1;
        self.results.clear();
        self.searching = false;
        self.message = None;
    }
    pub fn search(&mut self, language: Language) -> Option<Command> {
        if self.searching {
            return None;
        }
        self.cancel_search();
        let query = self.query.trim().to_owned();
        if query.chars().count() < 2 {
            self.message = Some("enterCity".into());
            return None;
        }
        self.searching = true;
        Some(Command::Search {
            id: self.search_id,
            query,
            language,
        })
    }
    pub fn accept_search(&mut self, id: u64, result: Result<Vec<Location>, String>) -> bool {
        if id != self.search_id || !self.searching {
            return false;
        }
        self.searching = false;
        match result {
            Ok(places) => {
                self.results = places;
                if self.results.is_empty() {
                    self.message = Some("noLocations".into());
                }
            }
            Err(_) => self.message = Some("searchUnavailable".into()),
        }
        true
    }
    pub fn invalidate_forecast(&mut self) {
        self.forecast_id += 1;
        self.pending = None;
        self.active_key = None;
        self.next_fetch = 0;
        self.initial_failures = 0;
        self.loading = false;
        self.failed = false;
    }
    pub fn remove_location(&mut self) {
        self.cancel_search();
        self.invalidate_forecast();
        self.cache = None;
    }
    pub fn reading(&self, location: &Location) -> Option<Reading> {
        self.cache
            .as_ref()
            .filter(|cache| cache.key == location.key())
            .map(|cache| cache.reading)
    }
    pub fn sync(
        &mut self,
        preferences: &Preferences,
        home_visible: bool,
        now: i64,
    ) -> (Option<Command>, bool) {
        let before = (
            self.loading,
            self.failed,
            self.stale,
            self.cache.as_ref().map(|c| (c.updated_at, c.reading)),
        );
        if self
            .cache
            .as_ref()
            .is_some_and(|cache| cache.age(now).is_none())
        {
            self.cache = None;
        }
        let key = preferences.weather_location.as_ref().map(Location::key);
        if self.active_key != key {
            self.invalidate_forecast();
            self.active_key = key.clone();
        }
        let active = preferences.show_weather && home_visible && key.is_some();
        if active && !self.active_home {
            self.next_fetch = 0;
        }
        self.active_home = active;
        let mut command = None;
        if !preferences.show_weather || !home_visible || key.is_none() {
            if self.pending.take().is_some() {
                self.forecast_id += 1;
            }
            self.loading = false;
        } else if let Some(cache) = self.cache.as_ref().filter(|c| {
            Some(&c.key) == key.as_ref() && c.age(now).is_some_and(|age| age < REFRESH_SECONDS)
        }) {
            self.loading = false;
            self.failed = false;
            self.next_fetch = cache.updated_at + REFRESH_SECONDS;
        } else if self.pending.is_none() && now >= self.next_fetch {
            self.forecast_id += 1;
            self.pending = key.clone().map(|key| (self.forecast_id, key));
            self.loading = self
                .cache
                .as_ref()
                .is_none_or(|cache| Some(&cache.key) != key.as_ref());
            command = preferences
                .weather_location
                .clone()
                .map(|location| Command::Forecast {
                    id: self.forecast_id,
                    location,
                });
        }
        if active && self.pending.is_some() {
            self.loading = self
                .cache
                .as_ref()
                .is_none_or(|cache| Some(&cache.key) != key.as_ref());
        }
        self.stale = self
            .cache
            .as_ref()
            .and_then(|cache| cache.age(now))
            .is_some_and(|age| age > STALE_AGE);
        let changed = before
            != (
                self.loading,
                self.failed,
                self.stale,
                self.cache.as_ref().map(|c| (c.updated_at, c.reading)),
            );
        (command, changed)
    }
    pub fn accept_forecast(
        &mut self,
        id: u64,
        key: &str,
        result: Result<Reading, String>,
        now: i64,
    ) -> (bool, Option<Command>) {
        if self
            .pending
            .as_ref()
            .is_none_or(|(pending, location)| *pending != id || location != key)
        {
            return (false, None);
        }
        self.pending = None;
        self.loading = false;
        match result {
            Ok(reading) if reading.valid() => {
                let cache = Cache {
                    key: key.into(),
                    updated_at: now,
                    reading,
                };
                self.cache = Some(cache.clone());
                self.failed = false;
                self.initial_failures = 0;
                self.next_fetch = now + REFRESH_SECONDS;
                (true, Some(Command::Persist(cache)))
            }
            _ => {
                self.failed = true;
                if self
                    .cache
                    .as_ref()
                    .is_some_and(|cache| cache.age(now).is_none())
                {
                    self.cache = None;
                }
                let usable_cache = self.cache.as_ref().is_some_and(|cache| cache.key == key);
                let delay = if usable_cache {
                    RETRY_SECONDS
                } else {
                    let delay = INITIAL_RETRY_SECONDS
                        .get(self.initial_failures)
                        .copied()
                        .unwrap_or(RETRY_SECONDS);
                    self.initial_failures =
                        (self.initial_failures + 1).min(INITIAL_RETRY_SECONDS.len());
                    delay
                };
                self.next_fetch = now.saturating_add(delay);
                (true, None)
            }
        }
    }
}

#[cfg(test)]
#[path = "weather-tests.rs"]
mod tests;

/// Sunrise and sunset (Unix seconds) for a place and UTC calendar day, from the standard
/// almanac approximation (accurate to a couple of minutes). Used when the weather service
/// didn't send today's times, so day and night never falls back to fixed hours for a known
/// place. None during polar day or night.
pub fn solar_times(latitude: f64, longitude: f64, date: time::Date) -> Option<(i64, i64)> {
    let day = date.ordinal() as f64;
    let hour_of = |rising: bool| -> Option<f64> {
        let longitude_hour = longitude / 15.;
        let t = day + ((if rising { 6. } else { 18. }) - longitude_hour) / 24.;
        let mean_anomaly = 0.9856 * t - 3.289;
        let true_longitude = (mean_anomaly
            + 1.916 * mean_anomaly.to_radians().sin()
            + 0.020 * (2. * mean_anomaly).to_radians().sin()
            + 282.634)
            .rem_euclid(360.);
        let mut ascension = (0.91764 * true_longitude.to_radians().tan())
            .atan()
            .to_degrees()
            .rem_euclid(360.);
        ascension += (true_longitude / 90.).floor() * 90. - (ascension / 90.).floor() * 90.;
        let ascension = ascension / 15.;
        let sin_declination = 0.39782 * true_longitude.to_radians().sin();
        let cos_declination = sin_declination.asin().cos();
        let cos_hour = (90.833f64.to_radians().cos()
            - sin_declination * latitude.to_radians().sin())
            / (cos_declination * latitude.to_radians().cos());
        if !(-1. ..=1.).contains(&cos_hour) {
            return None;
        }
        let hour = if rising {
            360. - cos_hour.acos().to_degrees()
        } else {
            cos_hour.acos().to_degrees()
        } / 15.;
        let local = hour + ascension - 0.06571 * t - 6.622;
        Some((local - longitude_hour).rem_euclid(24.))
    };
    let midnight = date.midnight().assume_utc().unix_timestamp();
    let rise = midnight + (hour_of(true)? * 3600.) as i64;
    let mut set = midnight + (hour_of(false)? * 3600.) as i64;
    // West of Greenwich, sunset in UTC often falls on the next UTC day.
    if set < rise {
        set += 86_400;
    }
    (set - rise < 86_400).then_some((rise, set))
}
