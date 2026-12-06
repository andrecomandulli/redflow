//! Today's exchange rate between two currencies, from Coinbase's public rates
//! (no sign-up; only the currency code is sent). Answers are kept for five minutes.

use crate::{settings, with_db};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

const RATES_URL: &str = "https://api.coinbase.com/v2/exchange-rates";
const KEEP_FOR: Duration = Duration::from_secs(5 * 60);
pub const FROM_KEY: &str = "hours_fx_from";
pub const TO_KEY: &str = "hours_fx_to";

/// Rates per base currency, with when they were fetched.
#[derive(Default)]
pub struct Rates(Mutex<HashMap<String, (Instant, u64, HashMap<String, f64>)>>);

#[derive(Debug, Serialize, PartialEq)]
pub struct Rate {
    pub from: String,
    pub to: String,
    /// One `from` in `to`.
    pub rate: f64,
    /// One US dollar in `to`, for converting what was paid.
    pub usd_rate: Option<f64>,
    /// When the rates were fetched, in milliseconds since 1970.
    pub fetched_at: u64,
    /// Every currency code the rates know, for the pickers.
    pub codes: Vec<String>,
}

/// A currency code: three capital letters.
pub fn check_code(code: &str) -> Result<String, String> {
    let code = code.trim().to_ascii_uppercase();
    if code.len() == 3 && code.chars().all(|c| c.is_ascii_uppercase()) {
        Ok(code)
    } else {
        Err("A currency is three letters, like USD.".into())
    }
}

/// The rates in Coinbase's answer: {"data": {"currency": "USD", "rates": {"PHP": "56.1", ...}}}.
pub fn parse_rates(answer: &Value) -> Option<HashMap<String, f64>> {
    let rates = answer.get("data")?.get("rates")?.as_object()?;
    let parsed: HashMap<String, f64> = rates
        .iter()
        .filter_map(|(code, value)| {
            let number = value.as_str().and_then(|v| v.parse::<f64>().ok()).or_else(|| value.as_f64())?;
            (number > 0.0 && number.is_finite()).then(|| (code.clone(), number))
        })
        .collect();
    (!parsed.is_empty()).then_some(parsed)
}

pub fn rate_between(from: &str, to: &str, rates: &HashMap<String, f64>, fetched_at: u64) -> Result<Rate, String> {
    let rate = if from == to { Some(1.0) } else { rates.get(to).copied() };
    let rate = rate.ok_or_else(|| format!("No rate from {from} to {to} is available."))?;
    let usd_rate = if from == "USD" { Some(rate) } else { rates.get("USD").map(|usd| rate / usd) };
    let mut codes: Vec<String> = rates.keys().cloned().chain([from.to_string()]).collect();
    codes.sort();
    codes.dedup();
    Ok(Rate { from: from.into(), to: to.into(), rate, usd_rate, fetched_at, codes })
}

fn fetch(from: &str) -> Result<HashMap<String, f64>, String> {
    let offline = |_| "Could not get today's rate. Check your internet connection.".to_string();
    let agent: ureq::Agent =
        ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).build().into();
    let mut answer = agent.get(RATES_URL).query("currency", from).call().map_err(offline)?;
    let text = answer.body_mut().read_to_string().map_err(offline)?;
    let json: Value = serde_json::from_str(&text).map_err(|_| "The rates service sent something unexpected.".to_string())?;
    parse_rates(&json).ok_or_else(|| format!("The rates service has no rates for {from}."))
}

/// Today's rate from `from` to `to`. Runs in the background because it waits for the network.
#[tauri::command]
pub async fn exchange_rate(app: AppHandle, from: String, to: String, fresh: Option<bool>) -> Result<Rate, String> {
    let (from, to) = (check_code(&from)?, check_code(&to)?);
    tauri::async_runtime::spawn_blocking(move || {
        let cache = app.state::<Rates>();
        let kept = cache.0.lock().map_err(|e| e.to_string())?.get(&from).cloned();
        let (fetched_at, rates) = match kept {
            Some((at, ms, rates)) if at.elapsed() < KEEP_FOR && !fresh.unwrap_or(false) => (ms, rates),
            _ => {
                let rates = fetch(&from)?;
                let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
                cache.0.lock().map_err(|e| e.to_string())?.insert(from.clone(), (Instant::now(), ms, rates.clone()));
                (ms, rates)
            }
        };
        rate_between(&from, &to, &rates, fetched_at)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Remembers the two currencies picked on the Hours page.
#[tauri::command]
pub async fn set_exchange_pair(app: AppHandle, from: String, to: String) -> Result<(), String> {
    let (from, to) = (check_code(&from)?, check_code(&to)?);
    if crate::account::ENABLED {
        return crate::cloud::run(&app, move |online| {
            crate::cloud::set_settings(online, &[(FROM_KEY, Some(&from)), (TO_KEY, Some(&to))])
        })
        .await;
    }
    with_db(&app, |conn| {
        settings::set(conn, FROM_KEY, Some(&from))?;
        settings::set(conn, TO_KEY, Some(&to))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rates_are_read_and_paired() {
        let answer = json!({"data": {"currency": "EUR", "rates": {"USD": "1.25", "PHP": "70.0", "BAD": "x", "ZERO": "0"}}});
        let rates = parse_rates(&answer).unwrap();
        assert_eq!(rates.len(), 2);
        let rate = rate_between("EUR", "PHP", &rates, 7).unwrap();
        assert_eq!(rate.rate, 70.0);
        // One dollar is 70 / 1.25 = 56 pesos.
        assert_eq!(rate.usd_rate, Some(56.0));
        assert_eq!(rate.codes, ["EUR", "PHP", "USD"]);
        assert_eq!(rate_between("EUR", "EUR", &rates, 7).unwrap().rate, 1.0);
        assert!(rate_between("EUR", "JPY", &rates, 7).is_err());
        assert!(parse_rates(&json!({"errors": []})).is_none());
        assert_eq!(check_code(" php "), Ok("PHP".into()));
        assert!(check_code("PH").is_err() && check_code("P1P").is_err());
    }
}
