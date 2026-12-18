//! Clock, IDs and form fields.

use js_sys::{Array, Function, Object, Reflect};
use shelf_core::id::{self, RANDOM_BYTES};
use shelf_core::time::{iso_from_millis, millis_from_iso, relative_age};
use wasm_bindgen::{JsCast, JsValue};
use worker::{Date, FormData, FormEntry, Request, Result};

/// The current time in the shelf's timestamp shape.
pub fn now_iso() -> String {
    iso_from_millis(now_millis())
}

/// A fresh ULID, with randomness from WebCrypto.
pub fn new_id() -> Result<String> {
    let mut random = [0u8; RANDOM_BYTES];
    crypto()?.get_random_values_with_u8_array(&mut random)?;
    Ok(id::ulid(now_millis().unsigned_abs(), random))
}

/// `n` fresh ULIDs. WebCrypto fills at most 64 KiB per call, so even a big
/// import needs only a few calls.
pub fn new_ids(n: usize) -> Result<Vec<String>> {
    const PER_CALL: usize = 65_536 / RANDOM_BYTES;
    let crypto = crypto()?;
    let ms = now_millis().unsigned_abs();
    let mut buffer = vec![0u8; PER_CALL * RANDOM_BYTES];
    let mut ids = Vec::with_capacity(n);
    while ids.len() < n {
        let bytes = &mut buffer[..(n - ids.len()).min(PER_CALL) * RANDOM_BYTES];
        crypto.get_random_values_with_u8_array(bytes)?;
        ids.extend(bytes.chunks_exact(RANDOM_BYTES).map(|chunk| {
            let mut random = [0u8; RANDOM_BYTES];
            random.copy_from_slice(chunk);
            id::ulid(ms, random)
        }));
    }
    Ok(ids)
}

fn crypto() -> Result<web_sys::Crypto> {
    Ok(js_sys::Reflect::get(&js_sys::global(), &JsValue::from_str("crypto"))?.unchecked_into())
}

/// A text field from a submitted form; missing or non-text counts as empty.
pub fn field(form: &FormData, name: &str) -> String {
    match form.get(name) {
        Some(FormEntry::Field(value)) => value,
        _ => String::new(),
    }
}

/// Every text value of a repeated form field, such as checkboxes.
pub fn fields(form: &FormData, name: &str) -> Vec<String> {
    form.get_all(name)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| match entry {
            FormEntry::Field(value) => Some(value),
            FormEntry::File(_) => None,
        })
        .collect()
}

/// The time `days` days ago, in the shelf's timestamp shape.
pub fn iso_days_ago(days: i64) -> String {
    iso_from_millis(now_millis() - days * 86_400_000)
}

/// The current time in milliseconds since the Unix epoch.
pub fn now_millis() -> i64 {
    i64::try_from(Date::now().as_millis()).unwrap_or(i64::MAX)
}

/// Turns stored timestamps into what a page shows, in the viewer's time zone.
pub struct Clock {
    now_ms: i64,
    /// An `Intl.DateTimeFormat` and its bound `format`; `None` means UTC.
    local: Option<(JsValue, Function)>,
}

impl Clock {
    /// A clock for one request. The time zone is Cloudflare's guess from the
    /// viewer's IP address (`request.cf.timezone`); without one, times are UTC.
    pub fn for_request(req: &Request) -> Self {
        Clock {
            now_ms: now_millis(),
            local: viewer_time_zone(req).and_then(|tz| date_time_format(&tz)),
        }
    }

    /// `Nov 25, 2026, 4:58 PM` in the viewer's zone, or `Nov 25, 2026, 21:58 UTC`.
    pub fn stamp(&self, iso: &str) -> String {
        let local = self.local.as_ref().zip(millis_from_iso(iso));
        local
            .and_then(|((formatter, format), ms)| {
                let date = js_sys::Date::new(&JsValue::from_f64(ms as f64));
                format.call1(formatter, &date).ok()?.as_string()
            })
            .unwrap_or_else(|| utc_stamp(iso))
    }

    /// `3 weeks ago`.
    pub fn age(&self, iso: &str) -> String {
        millis_from_iso(iso).map_or_else(String::new, |ms| relative_age(ms, self.now_ms))
    }
}

/// `2026-12-16T…` as `Dec 16, 2026`. Falls back to the raw text.
pub fn pretty_date(timestamp: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parts = (
        timestamp.get(..4),
        timestamp.get(5..7).and_then(|m| m.parse::<usize>().ok()),
        timestamp.get(8..10).and_then(|d| d.parse::<u32>().ok()),
    );
    match parts {
        (Some(year), Some(month @ 1..=12), Some(day)) => {
            format!("{} {day}, {year}", MONTHS[month - 1])
        }
        _ => timestamp.to_owned(),
    }
}

fn utc_stamp(iso: &str) -> String {
    match iso.get(11..16) {
        Some(hh_mm) => format!("{}, {hh_mm} UTC", pretty_date(iso)),
        None => pretty_date(iso),
    }
}

/// `request.cf.timezone`, e.g. `America/New_York`, if it looks like an IANA name.
fn viewer_time_zone(req: &Request) -> Option<String> {
    let cf = Reflect::get(req.inner(), &JsValue::from_str("cf")).ok()?;
    let tz = Reflect::get(&cf, &JsValue::from_str("timezone"))
        .ok()?
        .as_string()?;
    let plausible = (1..=64).contains(&tz.len())
        && tz
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/_+-".contains(&b));
    plausible.then_some(tz)
}

/// `new Intl.DateTimeFormat("en-US", {timeZone, …})` and its `format`. Every
/// step goes through `Reflect`, which returns errors instead of throwing, so
/// a zone the runtime doesn't know gives `None` (UTC), not a crash.
fn date_time_format(time_zone: &str) -> Option<(JsValue, Function)> {
    let options = Object::new();
    let fields = [
        ("timeZone", time_zone),
        ("year", "numeric"),
        ("month", "short"),
        ("day", "numeric"),
        ("hour", "numeric"),
        ("minute", "2-digit"),
    ];
    for (key, value) in fields {
        Reflect::set(&options, &key.into(), &value.into()).ok()?;
    }
    let intl = Reflect::get(&js_sys::global(), &JsValue::from_str("Intl")).ok()?;
    let ctor: Function = Reflect::get(&intl, &JsValue::from_str("DateTimeFormat"))
        .ok()?
        .dyn_into()
        .ok()?;
    let formatter = Reflect::construct(&ctor, &Array::of2(&"en-US".into(), &options)).ok()?;
    let format: Function = Reflect::get(&formatter, &JsValue::from_str("format"))
        .ok()?
        .dyn_into()
        .ok()?;
    Some((formatter, format))
}
