//! The Weather model, no drawing: the places (the automatic one from the location service, the ones typed in), the report a provider returns
//! (now, 24 hours, 10 days), the provider and the permission broker behind traits with fixtures, and Open-Meteo's answer parsed. Units,
//! the forecast types, the stale caption and the location permission and source come from the crates `sankasi-weather`,
//! `sankasi-weather-units` and its `bl2893_location`.
use sankasi_weather::{DailyEntry, ForecastData, HourlyEntry};
use sankasi_weather_units::bl2893_location::{LocationPermission, LocationSource};
use sankasi_weather_units::{TempUnit, WeatherPreferences, WindUnit};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const HOURS: usize = 24;
pub const DAYS: usize = 10;

/// look-and-feel.md section 9.
pub const BASE_MS: f64 = 220.0;
pub const FAST_MS: f64 = 140.0;
pub const STANDARD: (f64, f64, f64, f64) = (0.2, 0.8, 0.2, 1.0);

pub fn bezier(t: f64, (x1, y1, x2, y2): (f64, f64, f64, f64)) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let at = |a: f64, b: f64, u: f64| 3.0 * a * u * (1.0 - u).powi(2) + 3.0 * b * u * u * (1.0 - u) + u.powi(3);
    let (mut lo, mut hi, mut u) = (0.0, 1.0, t);
    for _ in 0..40 {
        let x = at(x1, x2, u);
        if (x - t).abs() < 1e-6 {
            break;
        }
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
        u = (lo + hi) / 2.0;
    }
    at(y1, y2, u)
}

/// BL3504: Serialize/Deserialize added for location persistence to XDG_STATE_HOME.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub source: PlaceSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PlaceSource {
    Auto,
    Manual,
}

impl Place {
    pub fn badge(&self) -> &'static str {
        match self.source {
            PlaceSource::Auto => "Auto",
            PlaceSource::Manual => "Manual",
        }
    }
}

/// What the weather is now.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Current {
    pub temperature_c: f64,
    pub high_c: f64,
    pub low_c: f64,
    pub code: u32,
    pub wind_kmh: f64,
}

/// A day of the 10-day list: the model's entry and what its expanded row adds.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Day {
    pub entry: DailyEntry,
    pub precipitation_pct: u32,
    pub wind_kmh: f64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Report {
    pub current: Current,
    pub hourly: Vec<HourlyEntry>,
    pub days: Vec<Day>,
    pub fetched_at_secs: u64,
}

impl Report {
    pub fn forecast(&self) -> ForecastData {
        ForecastData::new(self.hourly.clone(), self.days.iter().map(|d| d.entry.clone()).collect(), self.fetched_at_secs)
    }
}

/// WMO weather code to the phrase under the temperature.
pub fn condition_phrase(code: u32) -> &'static str {
    match code {
        0 => "Clear sky",
        1 => "Mostly clear",
        2 => "Partly cloudy",
        3 => "Overcast",
        45 | 48 => "Fog",
        51..=55 => "Drizzle",
        56 | 57 | 66 | 67 => "Freezing rain",
        61..=65 => "Rain",
        71..=75 | 77 => "Snow",
        80..=82 => "Rain showers",
        85 | 86 => "Snow showers",
        95..=99 => "Thunderstorm",
        _ => "Unknown",
    }
}

/// The glyph of the design set for a WMO code.
pub fn icon_for(code: u32) -> &'static str {
    match code {
        0 => "weather_sunny",
        1 | 2 => "weather_partly_cloudy_day",
        3 => "weather_cloudy",
        45 | 48 => "weather_fog",
        51..=57 | 61..=65 => "weather_rain",
        66 | 67 => "weather_rain_snow",
        71..=77 | 85 | 86 => "weather_snow",
        80..=82 => "weather_rain_showers_day",
        95..=99 => "weather_thunderstorm",
        _ => "weather_cloudy",
    }
}

pub trait WeatherProvider: Send {
    fn fetch(&mut self, place: &Place, now_secs: u64) -> Result<Report, String>;
}

/// The fixture provider: the same report for the same place (the temperature follows the latitude), `bump` changes it, `fail` fails it.
#[derive(Clone, Default)]
pub struct FixtureProvider {
    pub fetches: Arc<AtomicUsize>,
    pub fail: Arc<AtomicBool>,
    /// added to every temperature, so a test can see a refresh arrive
    pub bump: Arc<Mutex<f64>>,
}

impl WeatherProvider for FixtureProvider {
    fn fetch(&mut self, place: &Place, now_secs: u64) -> Result<Report, String> {
        if self.fail.load(Ordering::SeqCst) {
            return Err("Can't reach weather service".into());
        }
        self.fetches.fetch_add(1, Ordering::SeqCst);
        let base = 30.0 - place.lat.abs() / 3.0 + *self.bump.lock().unwrap();
        let hourly = (0..HOURS)
            .map(|i| HourlyEntry { hour_label: format!("{:02}:00", (14 + i) % 24), temperature_c: base - 3.0 + ((i as f64) / 3.0).sin() * 3.0, condition_code: [0, 2, 3, 61][i / 3 % 4] })
            .collect();
        let names = ["Today", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
        let days = (0..DAYS)
            .map(|i| Day {
                entry: DailyEntry { day_name: names[i].into(), high_c: base + 3.0 - i as f64 * 0.5, low_c: base - 6.0 - i as f64 * 0.5, condition_code: [2, 0, 61, 3, 80, 0, 71, 2, 95, 45][i] },
                precipitation_pct: (i as u32 * 13 + 10) % 100,
                wind_kmh: 8.0 + i as f64 * 2.5,
            })
            .collect();
        Ok(Report { current: Current { temperature_c: base, high_c: base + 3.0, low_c: base - 6.0, code: 2, wind_kmh: 14.0 }, hourly, days, fetched_at_secs: now_secs })
    }
}

/// The request for Open-Meteo: now, 24 hours (hourly), 10 days (daily), in the units the model keeps (Celsius, km/h).
pub fn open_meteo_request_url(p: &Place) -> String {
    format!(
        "{}?latitude={}&longitude={}&current_weather=true&hourly=temperature_2m,weathercode&daily=weathercode,temperature_2m_max,temperature_2m_min,precipitation_probability_max,windspeed_10m_max&timezone=auto&forecast_days={DAYS}&forecast_hours={HOURS}",
        sankasi_weather::OPEN_METEO_BASE_URL,
        p.lat,
        p.lon
    )
}

/// Open-Meteo's answer as a report.
pub fn parse_open_meteo(json: &str, now_secs: u64) -> Result<Report, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let arr = |p: &serde_json::Value| p.as_array().cloned().unwrap_or_default();
    let f = |x: &serde_json::Value| x.as_f64().unwrap_or(0.0);
    let cw = &v["current_weather"];
    let temps = arr(&v["hourly"]["temperature_2m"]);
    let codes = arr(&v["hourly"]["weathercode"]);
    let times = arr(&v["hourly"]["time"]);
    let hourly: Vec<HourlyEntry> = (0..temps.len().min(HOURS))
        .map(|i| HourlyEntry { hour_label: times.get(i).and_then(|t| t.as_str()).and_then(|t| t.split('T').nth(1)).unwrap_or("").to_string(), temperature_c: f(&temps[i]), condition_code: codes.get(i).and_then(|c| c.as_u64()).unwrap_or(0) as u32 })
        .collect();
    let (hi, lo, dc) = (arr(&v["daily"]["temperature_2m_max"]), arr(&v["daily"]["temperature_2m_min"]), arr(&v["daily"]["weathercode"]));
    let (pp, ws, dt) = (arr(&v["daily"]["precipitation_probability_max"]), arr(&v["daily"]["windspeed_10m_max"]), arr(&v["daily"]["time"]));
    let days: Vec<Day> = (0..hi.len().min(DAYS))
        .map(|i| Day {
            entry: DailyEntry { day_name: if i == 0 { "Today".into() } else { dt.get(i).and_then(|d| d.as_str()).map(weekday).unwrap_or_default() }, high_c: f(&hi[i]), low_c: f(lo.get(i).unwrap_or(&serde_json::Value::Null)), condition_code: dc.get(i).and_then(|c| c.as_u64()).unwrap_or(0) as u32 },
            precipitation_pct: pp.get(i).and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            wind_kmh: f(ws.get(i).unwrap_or(&serde_json::Value::Null)),
        })
        .collect();
    if cw.is_null() || hourly.is_empty() || days.is_empty() {
        return Err("the forecast was not what was asked for".into());
    }
    Ok(Report {
        current: Current { temperature_c: f(&cw["temperature"]), high_c: days[0].entry.high_c, low_c: days[0].entry.low_c, code: cw["weathercode"].as_u64().unwrap_or(0) as u32, wind_kmh: f(&cw["windspeed"]) },
        hourly,
        days,
        fetched_at_secs: now_secs,
    })
}

/// `2026-11-30` to `Mon` (Zeller's congruence; no date library).
pub fn weekday(date: &str) -> String {
    let p: Vec<i32> = date.split('-').filter_map(|x| x.parse().ok()).collect();
    if p.len() != 3 {
        return String::new();
    }
    let (mut y, mut m, d) = (p[0], p[1], p[2]);
    if m < 3 {
        m += 12;
        y -= 1;
    }
    let (k, j) = (y % 100, y / 100);
    let h = (d + 13 * (m + 1) / 5 + k + k / 4 + j / 4 + 5 * j) % 7;
    ["Sat", "Sun", "Mon", "Tue", "Wed", "Thu", "Fri"][h as usize].to_string()
}

/// BL3157: the weather data provider the person selected in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WeatherProviderKind {
    /// Open-Meteo: free, no API key required.
    OpenMeteo,
    /// wttr.in: free, no API key required.
    WttrIn,
    /// A custom provider URL with an API key stored in libsecret.
    Custom,
}

impl Default for WeatherProviderKind {
    fn default() -> Self {
        Self::OpenMeteo
    }
}

impl WeatherProviderKind {
    /// Whether this provider requires an API key.
    pub fn requires_api_key(self) -> bool {
        matches!(self, Self::Custom)
    }

    /// Human-readable label for the settings pane dropdown.
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenMeteo => "Open-Meteo",
            Self::WttrIn => "wttr.in",
            Self::Custom => "Custom",
        }
    }
}

/// BL3157: store or retrieve the weather API key from libsecret via `secret-tool`.
/// Uses application="sankasi-weather" and attribute "provider" to namespace the key.
pub fn store_weather_api_key(key: &str) -> Result<(), String> {
    use std::io::Write;
    let mut c = std::process::Command::new("secret-tool")
        .args([
            "store", "--label", "Weather: API key",
            "application", "sankasi-weather",
            "provider", "custom",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("The secret service is not available: {e}"))?;
    c.stdin.take().ok_or("no stdin")?.write_all(key.as_bytes()).map_err(|e| e.to_string())?;
    let st = c.wait().map_err(|e| e.to_string())?;
    if st.success() { Ok(()) } else { Err("The secret service refused to store the key.".into()) }
}

/// BL3157: look up the weather API key from libsecret.
pub fn lookup_weather_api_key() -> Option<String> {
    let o = std::process::Command::new("secret-tool")
        .args(["lookup", "application", "sankasi-weather", "provider", "custom"])
        .output()
        .ok()?;
    (o.status.success() && !o.stdout.is_empty()).then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Open-Meteo over `curl` (no key needed). Not used by tests.
pub struct OpenMeteo;

impl WeatherProvider for OpenMeteo {
    fn fetch(&mut self, place: &Place, now_secs: u64) -> Result<Report, String> {
        let out = std::process::Command::new("curl").args(["-sS", "--max-time", "10", &open_meteo_request_url(place)]).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err("Can't reach weather service".into());
        }
        parse_open_meteo(&String::from_utf8_lossy(&out.stdout), now_secs)
    }
}

/// The places a city name can be turned into (the manual choice): a few cities the fixture knows; the real lookup is the geocoder's.
pub fn find_city(query: &str) -> Option<Place> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let cities = [("London", 51.5072, -0.1276), ("Paris", 48.8566, 2.3522), ("New York", 40.7128, -74.0060), ("Tokyo", 35.6762, 139.6503), ("Sydney", -33.8688, 151.2093), ("Mumbai", 19.0760, 72.8777), ("Chennai", 13.0827, 80.2707), ("Reykjavik", 64.1466, -21.9426)];
    cities.iter().find(|(n, ..)| n.to_lowercase().starts_with(&q)).map(|(n, lat, lon)| Place { name: (*n).into(), lat: *lat, lon: *lon, source: PlaceSource::Manual })
}

/// Who says whether the app may use the location: the permission broker. Fixtures in tests.
pub trait PermissionBroker: Send {
    fn location(&mut self) -> LocationPermission;
    /// The person was asked and answered (the trusted surface drew the question); the answer is kept.
    fn answer(&mut self, allow: bool) -> LocationPermission;
}

#[derive(Clone)]
pub struct FixtureBroker {
    pub state: Arc<Mutex<LocationPermission>>,
}

impl Default for FixtureBroker {
    fn default() -> Self {
        FixtureBroker { state: Arc::new(Mutex::new(LocationPermission::NotAsked)) }
    }
}

impl PermissionBroker for FixtureBroker {
    fn location(&mut self) -> LocationPermission {
        *self.state.lock().unwrap()
    }
    fn answer(&mut self, allow: bool) -> LocationPermission {
        let p = if allow { LocationPermission::Granted } else { LocationPermission::Denied };
        *self.state.lock().unwrap() = p;
        p
    }
}

/// The decision kept in a file (`$XDG_STATE_HOME/sankasi/weather-location.json`) until the desktop's consent service answers for the app.
pub struct FileBroker(pub std::path::PathBuf);

impl PermissionBroker for FileBroker {
    fn location(&mut self) -> LocationPermission {
        match std::fs::read_to_string(&self.0).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["allow"].as_bool()) {
            Some(true) => LocationPermission::Granted,
            Some(false) => LocationPermission::Denied,
            None => LocationPermission::NotAsked,
        }
    }
    fn answer(&mut self, allow: bool) -> LocationPermission {
        if let Some(d) = self.0.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(&self.0, serde_json::json!({ "allow": allow }).to_string());
        if allow { LocationPermission::Granted } else { LocationPermission::Denied }
    }
}

/// Where the location service puts us (geoclue's answer): the fixture is one point, accurate to 120 m.
pub trait LocationService: Send {
    fn locate(&mut self) -> Option<(f64, f64, f64, String)>;
}

#[derive(Default, Clone)]
pub struct FixtureLocation;

impl LocationService for FixtureLocation {
    fn locate(&mut self) -> Option<(f64, f64, f64, String)> {
        Some((13.0827, 80.2707, 120.0, "Chennai".into()))
    }
}

pub fn source_of(p: &Place, accuracy_m: f64) -> LocationSource {
    match p.source {
        PlaceSource::Auto => LocationSource::Auto { lat: p.lat, lon: p.lon, accuracy_m },
        PlaceSource::Manual => LocationSource::Manual { city: p.name.clone() },
    }
}

pub fn prefs(metric: bool) -> WeatherPreferences {
    if metric {
        WeatherPreferences::new(TempUnit::Celsius, WindUnit::KmH)
    } else {
        WeatherPreferences::new(TempUnit::Fahrenheit, WindUnit::Mph)
    }
}
