//! Instant answers in the search: maths (« 12*8.5 »), units (« 10 km to mi »), money (« 100 usd to eur », ECB rates),
//! the time in a city (« time in tokyo »), dock settings said in words (« dock size 70 », « corner radius 100 »,
//! « make it pink », « theme cobalt ») and Windows settings pages (« display »). Pure: the search widget turns each
//! answer into a row.
//
// shortcut: answer titles are French for `Lang::Fr` and English for every other language; move them to the
// dictionaries if a translator asks.

use std::collections::HashMap;

use chrono::{DateTime, Offset, Utc};
use lucent_core::i18n::Lang;
use lucent_core::win32::app_search::fold;

#[derive(Clone, Debug, PartialEq)]
pub enum Tweak {
    Size(&'static str),
    /// Dock corner radius, px.
    Radius(f64),
    Accent(String),
    Theme(&'static str),
    Frost(f64),
    Refraction(f64),
    Flag(&'static str, bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// A value; Enter copies `copy`.
    Value { title: String, sub: String, copy: String },
    Tweak { title: String, sub: String, tweak: Tweak },
    /// A Windows settings page (`ms-settings:` URI) or admin tool (`devmgmt.msc`), its name's i18n key.
    Page { key: &'static str, uri: &'static str },
}

pub const THEMES: [&str; 13] = ["liquid-glass", "matte-glass", "beige", "obsidian", "cobalt", "purple", "teal", "frost", "rose", "orange", "cerulean", "black", "transparent"];

pub fn answers(q: &str, lang: Lang, now: DateTime<Utc>, rates: Option<&HashMap<String, f64>>) -> Vec<Answer> {
    let fr = lang == Lang::Fr;
    let q = q.trim();
    let mut out = Vec::new();
    if q.is_empty() {
        return out;
    }
    if let Some(v) = calc(q) {
        let s = num(v);
        out.push(Answer::Value { title: s.clone(), sub: format!("{q} ="), copy: s });
    }
    if let Some(a) = convert(q, fr, rates) {
        out.push(a);
    }
    if let Some(a) = time_in(q, fr, now) {
        out.push(a);
    }
    out.extend(tweak(q, fr));
    out.extend(pages(q, lang));
    out
}

/// The query names two currencies: the rates are worth fetching.
pub fn wants_rates(q: &str) -> bool {
    split_conversion(q).is_some_and(|(_, a, b)| currency(&a).is_some() && currency(&b).is_some())
}

/// Numbers as people write them: no trailing zeros, at most 6 decimals, a space every three digits.
fn num(v: f64) -> String {
    if v.abs() >= 1e15 || (v != 0.0 && v.abs() < 1e-6) {
        return format!("{v:e}");
    }
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let (int, frac) = s.split_once('.').map_or((s, None), |(i, f)| (i, Some(f)));
    let (sign, digits) = int.strip_prefix('-').map_or(("", int), |d| ("-", d));
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push('\u{202F}');
        }
        grouped.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

// ---- maths ----

/// A typed expression with at least one operator (a lone number is not an answer). Recursive descent, never eval.
pub fn calc(q: &str) -> Option<f64> {
    let s: String = q.chars().filter(|c| !c.is_whitespace()).map(|c| match c {
        'x' | 'X' | '×' => '*',
        '÷' | ':' => '/',
        ',' => '.',
        c => c,
    }).collect();
    if s.is_empty() || !s.chars().any(|c| c.is_ascii_digit()) || !s.chars().all(|c| c.is_ascii_digit() || "+-*/^%().".contains(c)) {
        return None;
    }
    if !s.chars().skip(1).any(|c| "+-*/^%".contains(c)) {
        return None;
    }
    let mut p = Calc { s: s.as_bytes(), i: 0 };
    let v = p.sum()?;
    (p.i == p.s.len() && v.is_finite()).then_some(v)
}

struct Calc<'a> {
    s: &'a [u8],
    i: usize,
}

impl Calc<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?;
        while let Some(op @ (b'+' | b'-')) = self.peek() {
            self.i += 1;
            let r = self.product()?;
            v = if op == b'+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn product(&mut self) -> Option<f64> {
        let mut v = self.unary()?;
        while let Some(op @ (b'*' | b'/')) = self.peek() {
            self.i += 1;
            let r = self.unary()?;
            v = if op == b'*' { v * r } else { v / r };
        }
        Some(v)
    }
    /// A leading sign binds looser than ^ (-3^2 = -9, as on paper and in other calculators).
    fn unary(&mut self) -> Option<f64> {
        if self.peek() == Some(b'-') {
            self.i += 1;
            return Some(-self.unary()?);
        }
        self.power()
    }
    /// Right-associative; the exponent may carry its own sign (2^-2).
    fn power(&mut self) -> Option<f64> {
        let base = self.percent()?;
        if self.peek() == Some(b'^') {
            self.i += 1;
            return Some(base.powf(self.unary()?));
        }
        Some(base)
    }
    fn percent(&mut self) -> Option<f64> {
        let mut v = self.atom()?;
        // « 15% » = 0.15.
        while self.peek() == Some(b'%') {
            self.i += 1;
            v /= 100.0;
        }
        Some(v)
    }
    fn atom(&mut self) -> Option<f64> {
        if self.peek() == Some(b'(') {
            self.i += 1;
            let v = self.sum()?;
            (self.peek() == Some(b')')).then(|| self.i += 1)?;
            return Some(v);
        }
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == b'.') {
            self.i += 1;
        }
        std::str::from_utf8(&self.s[start..self.i]).ok()?.parse().ok()
    }
}

// ---- units and money ----

/// « 10 km to mi », « 10km en miles », « 100 usd = eur »: (amount, from, to), units folded.
fn split_conversion(q: &str) -> Option<(f64, String, String)> {
    let f = fold(q).replace(',', ".");
    let words: Vec<&str> = f.split_whitespace().collect();
    let sep = words.iter().position(|w| matches!(*w, "to" | "in" | "en" | "vers" | "=" | "->" | "dans"))?;
    let (left, right) = (&words[..sep], &words[sep + 1..]);
    if left.is_empty() || right.is_empty() {
        return None;
    }
    let joined = left.join(" ");
    let cut = joined.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(joined.len());
    let amount: f64 = joined[..cut].parse().ok()?;
    let from = joined[cut..].trim().to_string();
    let to = right.join(" ");
    (!from.is_empty()).then_some((amount, from, to))
}

/// (dimension, factor to the base unit). Temperatures are handled apart.
fn unit(u: &str) -> Option<(&'static str, f64)> {
    let u = u.trim_end_matches('.');
    Some(match u {
        "mm" | "millimetre" | "millimetres" | "millimeter" | "millimeters" => ("len", 0.001),
        "cm" | "centimetre" | "centimetres" | "centimeter" | "centimeters" => ("len", 0.01),
        "m" | "metre" | "metres" | "meter" | "meters" => ("len", 1.0),
        "km" | "kilometre" | "kilometres" | "kilometer" | "kilometers" => ("len", 1000.0),
        "in" | "inch" | "inches" | "pouce" | "pouces" | "\"" => ("len", 0.0254),
        "ft" | "foot" | "feet" | "pied" | "pieds" => ("len", 0.3048),
        "yd" | "yard" | "yards" => ("len", 0.9144),
        "mi" | "mile" | "miles" => ("len", 1609.344),
        "mg" => ("mass", 0.001),
        "g" | "gramme" | "grammes" | "gram" | "grams" => ("mass", 1.0),
        "kg" | "kilo" | "kilos" | "kilogramme" | "kilogrammes" | "kilogram" | "kilograms" => ("mass", 1000.0),
        "t" | "tonne" | "tonnes" | "ton" | "tons" => ("mass", 1e6),
        "oz" | "ounce" | "ounces" | "once" | "onces" => ("mass", 28.349523125),
        "lb" | "lbs" | "pound" | "pounds" | "livre" | "livres" => ("mass", 453.59237),
        "ml" => ("vol", 0.001),
        "cl" => ("vol", 0.01),
        "l" | "litre" | "litres" | "liter" | "liters" => ("vol", 1.0),
        "gal" | "gallon" | "gallons" => ("vol", 3.785411784),
        "km/h" | "kmh" | "kph" => ("speed", 1.0 / 3.6),
        "m/s" => ("speed", 1.0),
        "mph" => ("speed", 0.44704),
        "kn" | "knot" | "knots" | "noeud" | "noeuds" => ("speed", 0.514444),
        "b" | "octet" | "octets" | "byte" | "bytes" | "o" => ("data", 1.0),
        "kb" | "ko" => ("data", 1e3),
        "mb" | "mo" => ("data", 1e6),
        "gb" | "go" => ("data", 1e9),
        "tb" | "to" => ("data", 1e12),
        "kib" => ("data", 1024.0),
        "mib" => ("data", 1048576.0),
        "gib" => ("data", 1073741824.0),
        "s" | "sec" | "seconde" | "secondes" | "second" | "seconds" => ("time", 1.0),
        "min" | "minute" | "minutes" => ("time", 60.0),
        "h" | "heure" | "heures" | "hour" | "hours" => ("time", 3600.0),
        "j" | "jour" | "jours" | "d" | "day" | "days" => ("time", 86400.0),
        "sem" | "semaine" | "semaines" | "week" | "weeks" => ("time", 604800.0),
        _ => return None,
    })
}

fn temperature(u: &str) -> Option<char> {
    Some(match u.trim_start_matches('°') {
        "c" | "celsius" => 'C',
        "f" | "fahrenheit" => 'F',
        "k" | "kelvin" => 'K',
        _ => return None,
    })
}

fn currency(u: &str) -> Option<&'static str> {
    Some(match u {
        "eur" | "euro" | "euros" | "€" => "EUR",
        "usd" | "dollar" | "dollars" | "$" | "us$" => "USD",
        "gbp" | "livre sterling" | "pound sterling" | "£" => "GBP",
        "jpy" | "yen" | "yens" | "¥" => "JPY",
        "chf" | "franc suisse" | "francs suisses" => "CHF",
        "cad" | "dollar canadien" => "CAD",
        "aud" => "AUD",
        "cny" | "yuan" | "rmb" => "CNY",
        "try" | "lira" | "livre turque" => "TRY",
        "mad" | "dirham" | "dirhams" => "MAD",
        "inr" | "roupie" | "rupee" => "INR",
        "brl" | "real" | "reais" => "BRL",
        "krw" | "won" => "KRW",
        "sek" => "SEK",
        "nok" => "NOK",
        "dkk" => "DKK",
        "pln" | "zloty" => "PLN",
        "mxn" => "MXN",
        "hkd" => "HKD",
        "sgd" => "SGD",
        "nzd" => "NZD",
        "zar" => "ZAR",
        "czk" => "CZK",
        "huf" => "HUF",
        _ => return None,
    })
}

fn convert(q: &str, fr: bool, rates: Option<&HashMap<String, f64>>) -> Option<Answer> {
    let (n, from, to) = split_conversion(q)?;
    let value = |v: f64, unit: &str| {
        let s = num(v);
        Answer::Value { title: format!("{s} {unit}"), sub: format!("{} {from}", num(n)), copy: s }
    };
    if let (Some(a), Some(b)) = (temperature(&from), temperature(&to)) {
        let c = match a {
            'C' => n,
            'F' => (n - 32.0) * 5.0 / 9.0,
            _ => n - 273.15,
        };
        let v = match b {
            'C' => c,
            'F' => c * 9.0 / 5.0 + 32.0,
            _ => c + 273.15,
        };
        let v = (v * 100.0).round() / 100.0;
        return Some(value(v, if b == 'K' { "K" } else if b == 'C' { "°C" } else { "°F" }));
    }
    if let (Some(a), Some(b)) = (currency(&from), currency(&to)) {
        let rates = rates?;
        let v = n / rates.get(a)? * rates.get(b)?;
        let s = num((v * 100.0).round() / 100.0);
        let sub = if fr { format!("{} {a} · taux BCE du jour", num(n)) } else { format!("{} {a} · ECB daily rate", num(n)) };
        return Some(Answer::Value { title: format!("{s} {b}"), sub, copy: s });
    }
    let ((da, fa), (db, fb)) = (unit(&from)?, unit(&to)?);
    (da == db).then(|| value(n * fa / fb, &to))
}

// ---- time zones ----

const CITY_ALIASES: &[(&str, &str)] = &[
    ("new york", "America/New_York"),
    ("nyc", "America/New_York"),
    ("la", "America/Los_Angeles"),
    ("san francisco", "America/Los_Angeles"),
    ("sf", "America/Los_Angeles"),
    ("seattle", "America/Los_Angeles"),
    ("miami", "America/New_York"),
    ("washington", "America/New_York"),
    ("boston", "America/New_York"),
    ("montreal", "America/Toronto"),
    ("pekin", "Asia/Shanghai"),
    ("beijing", "Asia/Shanghai"),
    ("mumbai", "Asia/Kolkata"),
    ("delhi", "Asia/Kolkata"),
    ("new delhi", "Asia/Kolkata"),
    ("londres", "Europe/London"),
    ("moscou", "Europe/Moscow"),
    ("le caire", "Africa/Cairo"),
    ("alger", "Africa/Algiers"),
    ("marrakech", "Africa/Casablanca"),
    ("rabat", "Africa/Casablanca"),
    ("dakar", "Africa/Dakar"),
    ("bruxelles", "Europe/Brussels"),
    ("geneve", "Europe/Zurich"),
    ("rome", "Europe/Rome"),
    ("milan", "Europe/Rome"),
    ("barcelone", "Europe/Madrid"),
    ("varsovie", "Europe/Warsaw"),
    ("lisbonne", "Europe/Lisbon"),
    ("athenes", "Europe/Athens"),
    ("vienne", "Europe/Vienna"),
    ("seoul", "Asia/Seoul"),
    ("la mecque", "Asia/Riyadh"),
    ("mecca", "Asia/Riyadh"),
    ("pekin", "Asia/Shanghai"),
    ("sydney", "Australia/Sydney"),
    ("rio", "America/Sao_Paulo"),
    ("mexico", "America/Mexico_City"),
];

fn city_zone(city: &str) -> Option<chrono_tz::Tz> {
    let city = city.trim().trim_end_matches('?').trim();
    if city.len() < 2 {
        return None;
    }
    if let Some((_, z)) = CITY_ALIASES.iter().find(|(c, _)| *c == city) {
        return z.parse().ok();
    }
    chrono_tz::TZ_VARIANTS.iter().copied().find(|z| {
        let name = z.name();
        name.contains('/') && fold(&name.rsplit('/').next().unwrap_or("").replace('_', " ")) == city
    })
}

fn time_in(q: &str, fr: bool, now: DateTime<Utc>) -> Option<Answer> {
    let f = fold(q);
    let f = f.trim();
    let city = ["quelle heure a ", "quelle heure est-il a ", "heure a ", "heure en ", "heure au ", "time in ", "what time in ", "what time is it in ", "now in "]
        .iter()
        .find_map(|p| f.strip_prefix(p))
        .or_else(|| f.strip_suffix(" time"))
        .or_else(|| f.strip_suffix(" heure"))?;
    let tz = city_zone(city)?;
    let t = now.with_timezone(&tz);
    let off = t.offset().fix().local_minus_utc();
    let utc = if off % 3600 == 0 { format!("UTC{:+}", off / 3600) } else { format!("UTC{:+}:{:02}", off / 3600, (off.abs() % 3600) / 60) };
    let name = tz.name().rsplit('/').next().unwrap_or("").replace('_', " ");
    let day = if fr { t.format("%d/%m").to_string() } else { t.format("%b %d").to_string() };
    let hm = t.format("%H:%M").to_string();
    Some(Answer::Value { title: hm.clone(), sub: format!("{name} · {day} · {utc}"), copy: hm })
}

// ---- dock settings in words ----

const COLOURS: &[(&[&str], &str)] = &[
    (&["pink", "rose"], "#FF5FA2"),
    (&["red", "rouge"], "#FF453A"),
    (&["orange"], "#FF9F0A"),
    (&["yellow", "jaune"], "#FFD60A"),
    (&["green", "vert", "verte"], "#30D158"),
    (&["mint", "menthe"], "#63E6BE"),
    (&["teal", "turquoise"], "#40C8E0"),
    (&["blue", "bleu", "bleue"], "#0A84FF"),
    (&["indigo"], "#5E5CE6"),
    (&["purple", "violet", "violette"], "#BF5AF2"),
    (&["brown", "marron"], "#AC8E68"),
    (&["grey", "gray", "gris", "grise"], "#8E8E93"),
    (&["white", "blanc", "blanche"], "#F2F2F7"),
];

/// The first number in the query.
fn number(f: &str) -> Option<f64> {
    f.split(|c: char| !(c.is_ascii_digit() || c == '.')).find(|s| !s.is_empty() && s != &".").and_then(|s| s.parse().ok())
}

fn on_off(f: &str) -> Option<bool> {
    let w: Vec<&str> = f.split_whitespace().collect();
    if w.iter().any(|w| matches!(*w, "off" | "non" | "no" | "desactive" | "desactiver" | "disable" | "coupe" | "couper" | "stop")) {
        Some(false)
    } else if w.iter().any(|w| matches!(*w, "on" | "oui" | "yes" | "active" | "activer" | "enable" | "allume")) {
        Some(true)
    } else {
        None
    }
}

fn tweak(q: &str, fr: bool) -> Vec<Answer> {
    let f = fold(q);
    let has = |words: &[&str]| words.iter().any(|w| f.contains(w));
    let mut out = Vec::new();
    let t = |title: String, sub: &str, tweak: Tweak| Answer::Tweak { title, sub: sub.into(), tweak };
    let sub = if fr { "Réglage de Lucent" } else { "Lucent setting" };
    if has(&["dock size", "taille du dock", "taille dock", "bar size", "taille de la barre", "dock height", "hauteur du dock"]) {
        let size = match number(&f) {
            Some(n) if n <= 25.0 => Some("xs"),
            Some(n) if n <= 50.0 => Some("compact"),
            Some(n) if n <= 75.0 => Some("medium"),
            Some(_) => Some("large"),
            None if has(&["tiny", "mini", "tres petit"]) => Some("xs"),
            None if has(&["small", "petit"]) => Some("compact"),
            None if has(&["medium", "moyen"]) => Some("medium"),
            None if has(&["large", "big", "grand"]) => Some("large"),
            None => None,
        };
        let names = |s: &str| match (s, fr) {
            ("xs", true) => "très petite",
            ("compact", true) => "petite",
            ("medium", true) => "moyenne",
            ("large", true) => "grande",
            ("xs", false) => "extra small",
            ("compact", false) => "small",
            ("medium", false) => "medium",
            _ => "large",
        };
        let opts: Vec<&'static str> = size.map_or_else(|| vec!["xs", "compact", "medium", "large"], |s| vec![s]);
        for s in opts {
            out.push(t(if fr { format!("Taille du dock : {}", names(s)) } else { format!("Dock size: {}", names(s)) }, sub, Tweak::Size(s)));
        }
    }
    if has(&["radius", "rayon", "arrondi", "coins", "corners"]) {
        // 0..100 % of the slider (8..34 px); a bigger number is pixels.
        let r = number(&f).map(|n| if n <= 100.0 { 8.0 + 26.0 * n / 100.0 } else { n }).unwrap_or(20.0).clamp(8.0, 34.0);
        let pct = ((r - 8.0) / 26.0 * 100.0).round();
        out.push(t(if fr { format!("Rayon des coins : {pct} %") } else { format!("Corner radius: {pct}%") }, sub, Tweak::Radius(r.round())));
    }
    if has(&["frost", "givre", "flou", "blur"]) {
        if let Some(n) = number(&f) {
            let v = (n / 100.0).clamp(0.0, 1.0);
            out.push(t(if fr { format!("Givré : {} %", (v * 100.0).round()) } else { format!("Frost: {}%", (v * 100.0).round()) }, sub, Tweak::Frost(v)));
        }
    }
    if has(&["refraction", "distortion", "distorsion"]) {
        if let Some(n) = number(&f) {
            let v = (0.5 + 1.5 * n / 100.0).clamp(0.5, 2.0);
            out.push(t(if fr { format!("Réfraction : {} %", n.clamp(0.0, 100.0).round()) } else { format!("Refraction: {}%", n.clamp(0.0, 100.0).round()) }, sub, Tweak::Refraction(v)));
        }
    }
    // « make it pink », « couleur rose », « accent green »: a colour word with an accent / make / colour word, or alone.
    let words: Vec<&str> = f.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if let Some((_, hex)) = COLOURS.iter().find(|(names, _)| names.iter().any(|n| words.contains(n))) {
        let colour_word = words.iter().find(|w| COLOURS.iter().any(|(n, _)| n.contains(w))).copied().unwrap_or("");
        if words.len() <= 4 && !has(&["theme", "thème"]) {
            let title = if fr { format!("Couleur d'accent : {colour_word}") } else { format!("Accent colour: {colour_word}") };
            out.push(t(title, sub, Tweak::Accent((*hex).into())));
        }
    }
    for id in THEMES {
        let name = id.replace('-', " ");
        if words.len() <= 3 && (f.contains(&name) || f.contains(id)) && !(id == "rose" && !has(&["theme", "thème"])) && !(id == "orange" && !has(&["theme", "thème"])) {
            out.push(t(if fr { format!("Thème : {name}") } else { format!("Theme: {name}") }, sub, Tweak::Theme(id)));
        }
    }
    let flags: [(&[&str], &'static str, &str, &str); 6] = [
        (&["auto hide", "autohide", "masquer auto", "masquage auto", "cacher le dock"], "autohide", "Masquer automatiquement le dock", "Auto-hide the dock"),
        (&["visualiseur", "visualizer", "bulle musique", "bulle qui bat", "sound wave", "onde sonore"], "wave", "Bulle qui bat avec la musique", "Bulge beats with the music"),
        (&["paroles", "lyrics"], "lyrics", "Afficher les paroles", "Show lyrics"),
        (&["effet de bulle", "bulge", "goutte"], "bulge", "Effet de bulle", "Glass bulge"),
        (&["ambiance"], "ambiance", "Ambiance musique", "Music ambiance"),
        (&["game mode", "mode jeu"], "game", "Mode jeu de Lucent", "Lucent game mode"),
    ];
    for (keys, id, fr_name, en_name) in flags {
        if has(keys) {
            for on in on_off(&f).map_or(vec![true, false], |v| vec![v]) {
                let state = match (fr, on) {
                    (true, true) => "activé",
                    (true, false) => "désactivé",
                    (false, true) => "on",
                    (false, false) => "off",
                };
                out.push(t(format!("{} : {state}", if fr { fr_name } else { en_name }), sub, Tweak::Flag(id, on)));
            }
        }
    }
    out
}

// ---- Windows settings pages ----

/// Settings pages and the admin tools of the Win+X menu that are no Start entry (« gestione dispositivi »): words in
/// several languages (none shorter than 4 letters but acronyms: « rete » would also catch « retro »), and the page's
/// name in the UI language and in English matches too.
const PAGES: &[(&[&str], &str, &str)] = &[
    (&["display", "screen", "ecran", "affichage", "resolution", "hdr", "schermo", "risoluzione", "pantalla", "bildschirm", "anzeige", "beeldscherm", "ekran"], "winset.display", "ms-settings:display"),
    (&["projecting", "projection", "projeter", "proiezione"], "winset.project", "ms-settings:project"),
    (&["sound", "son", "audio", "speakers", "suono", "sonido", "geluid"], "winset.sound", "ms-settings:sound"),
    (&["notification", "notifiche", "notificaciones", "benachrichtigungen", "meldingen", "notificacoes", "bildirimler"], "winset.notifications", "ms-settings:notifications"),
    (&["power", "alimentation", "batterie", "battery", "energie", "energy", "alimentazione", "batteria", "energia", "bateria", "akku"], "winset.power", "ms-settings:powersleep"),
    (&["storage", "stockage", "disque", "disk space", "archiviazione", "spazio", "almacenamiento", "speicher", "opslag", "armazenamento", "depolama"], "winset.storage", "ms-settings:storagesense"),
    (&["clipboard", "presse-papiers", "presse papiers", "appunti", "portapapeles", "zwischenablage", "klembord"], "winset.clipboard", "ms-settings:clipboard"),
    (&["bluetooth", "appareils", "devices", "dispositivi", "peripheriques", "dispositivos", "gerate", "apparaten", "cihazlar"], "winset.bluetooth", "ms-settings:bluetooth"),
    (&["printer", "imprimante", "stampante", "impresora", "drucker"], "winset.printers", "ms-settings:printers"),
    (&["mouse", "souris", "touchpad", "raton", "maus", "muis"], "winset.mouse", "ms-settings:mousetouchpad"),
    (&["wifi", "wi-fi", "wireless"], "winset.wifi", "ms-settings:network-wifi"),
    (&["reseau", "network", "internet", "netzwerk", "netwerk"], "winset.network", "ms-settings:network-status"),
    (&["vpn"], "winset.vpn", "ms-settings:network-vpn"),
    (&["wallpaper", "fond d'ecran", "fond ecran", "arriere-plan", "background", "sfondo", "fondo", "hintergrund", "achtergrond", "papel de parede", "duvar kagidi"], "winset.wallpaper", "ms-settings:personalization-background"),
    (&["colors", "colours", "couleurs", "dark mode", "mode sombre", "colori", "colores", "farben", "kleuren", "cores", "renkler"], "winset.colors", "ms-settings:colors"),
    (&["themes", "temi", "temas", "designs"], "winset.themes", "ms-settings:themes"),
    (&["apps", "applications", "programmes", "installed", "programs", "uninstall", "app installate", "programmi", "disinstalla", "aplicaciones", "programas", "programme", "deinstallieren", "uygulamalar"], "winset.apps", "ms-settings:appsfeatures"),
    (&["default apps", "applications par defaut", "app predefinite", "aplicaciones predeterminadas", "standard-apps", "standaard-apps", "aplicativos padrao", "varsayilan"], "winset.defaultApps", "ms-settings:defaultapps"),
    (&["startup", "demarrage", "avvio automatico", "esecuzione automatica", "inicio", "autostart", "opstarten", "inicializacao", "baslangic"], "winset.startupApps", "ms-settings:startupapps"),
    (&["accounts", "comptes", "compte", "account", "cuentas", "konten"], "winset.accounts", "ms-settings:yourinfo"),
    (&["date", "time", "heure", "fuseau", "clock", "timezone", "data e ora", "orologio", "fuso orario", "fecha", "datum", "uhrzeit", "zeitzone", "tarih"], "winset.dateTime", "ms-settings:dateandtime"),
    (&["language", "langue", "clavier", "keyboard", "lingua", "idioma", "sprache", "taal"], "winset.language", "ms-settings:regionlanguage"),
    (&["game mode", "mode jeu", "gaming", "modalita gioco", "modo de juego", "spielmodus"], "winset.gameMode", "ms-settings:gaming-gamemode"),
    (&["privacy", "confidentialite", "location", "localisation", "privacidad", "datenschutz", "privacidade", "gizlilik"], "winset.privacy", "ms-settings:privacy"),
    (&["update", "mise a jour", "windows update", "aggiornamenti", "aggiorna", "actualizacion", "aktualisierung", "bijwerken", "atualizacao", "guncelleme"], "winset.update", "ms-settings:windowsupdate"),
    (&["about", "a propos", "system info", "specs", "pc name", "informazioni", "info sistema", "acerca de", "hakkinda"], "winset.about", "ms-settings:about"),
    (&["focus", "concentration", "ne pas deranger", "do not disturb", "non disturbare"], "winset.focus", "ms-settings:focus"),
    (&["night light", "eclairage nocturne", "lumiere bleue", "luce notturna", "luz nocturna", "nachtmodus", "nachtlampje", "luz noturna", "gece isigi"], "winset.nightlight", "ms-settings:nightlight"),
    (&["taskbar", "barre des taches", "barra delle applicazioni", "barra de tareas", "taskleiste", "taakbalk"], "winset.taskbar", "ms-settings:taskbar"),
    (&["microphone", "micro", "microfono", "mikrofon", "microfoon"], "winset.microphone", "ms-settings:privacy-microphone"),
    (&["camera", "webcam", "fotocamera", "kamera"], "winset.camera", "ms-settings:privacy-webcam"),
    (&["device manager", "devmgmt", "gestione dispositivi", "gestore dispositivi", "gestionnaire de peripheriques", "administrador de dispositivos", "gerate-manager", "apparaatbeheer", "gerenciador de dispositivos", "aygit yoneticisi"], "winx.devmgmt", "devmgmt.msc"),
    (&["disk management", "diskmgmt", "partition", "gestione disco", "gestione dischi", "partizioni", "gestion des disques", "administracion de discos", "datentragerverwaltung", "schijfbeheer", "gerenciamento de disco", "disk yonetimi"], "winx.diskmgmt", "diskmgmt.msc"),
    (&["computer management", "compmgmt", "gestione computer", "gestion de l'ordinateur", "administracion de equipos", "computerverwaltung", "computerbeheer", "gerenciamento do computador", "bilgisayar yonetimi"], "winx.compmgmt", "compmgmt.msc"),
    (&["event viewer", "eventvwr", "visualizzatore eventi", "registro eventi", "observateur d'evenements", "visor de eventos", "ereignisanzeige", "logboeken", "visualizador de eventos", "olay goruntuleyicisi"], "winx.eventvwr", "eventvwr.msc"),
    (&["network connections", "ncpa", "adapter", "connessioni di rete", "schede di rete", "connexions reseau", "conexiones de red", "netzwerkverbindungen", "netwerkverbindingen", "conexoes de rede", "ag baglantilari"], "winx.network", "ncpa.cpl"),
];

fn pages(q: &str, lang: Lang) -> Vec<Answer> {
    let f = fold(q);
    let f = f.trim();
    if f.chars().count() < 3 {
        return Vec::new();
    }
    let word = |k: &str| k.starts_with(f) || f.starts_with(k) || (f.len() >= 4 && k.contains(f)) || (!f.contains(' ') && lucent_core::win32::app_search::near(f, k).is_some());
    // The page's own name: from its start, or a whole word of it (« Schermo », « 夜間モード »).
    let named = |key: &'static str| [lang, Lang::En].iter().any(|l| {
        let n = fold(lucent_core::i18n::ui(*l, key));
        n.starts_with(f) || (f.len() >= 4 && n.contains(f))
    });
    PAGES
        .iter()
        .filter(|(keys, key, _)| keys.iter().any(|k| word(&fold(k))) || named(key))
        .take(3)
        .map(|(_, key, uri)| Answer::Page { key, uri })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_value(q: &str) -> Option<String> {
        let rates: HashMap<String, f64> = [("EUR".to_string(), 1.0), ("USD".to_string(), 1.25)].into_iter().collect();
        answers(q, Lang::Fr, Utc::now(), Some(&rates)).into_iter().find_map(|a| match a {
            Answer::Value { copy, .. } => Some(copy),
            _ => None,
        })
    }

    #[test]
    fn maths_and_conversions() {
        assert_eq!(calc("12*8.5"), Some(102.0));
        assert_eq!(calc("-3^2"), Some(-9.0));
        assert_eq!(calc("2^-2"), Some(0.25));
        assert_eq!(calc("2^3^2"), Some(512.0));
        assert_eq!(calc("(-3)^2"), Some(9.0));
        assert_eq!(calc("2^3^2"), Some(512.0));
        assert_eq!(calc("(1+2)*-3"), Some(-9.0));
        assert_eq!(calc("200*15%"), Some(30.0));
        assert_eq!(calc("3,5 x 2"), Some(7.0));
        assert_eq!(calc("42"), None);
        assert_eq!(calc("chrome"), None);
        assert_eq!(calc("1+"), None);
        assert_eq!(first_value("10 km to mi").as_deref(), Some("6.213712"));
        assert_eq!(first_value("100 °c en f").as_deref(), Some("212"));
        assert_eq!(first_value("100 usd to eur").as_deref(), Some("80"));
        assert_eq!(first_value("1 gb in mb").as_deref(), Some("1\u{202F}000"));
        assert_eq!(first_value("10 km to kg"), None);
        assert!(wants_rates("100 usd to eur") && !wants_rates("10 km to mi"));
    }

    #[test]
    fn time_in_a_city() {
        let now: DateTime<Utc> = "2026-01-15T12:00:00Z".parse().unwrap();
        let a = answers("time in tokyo", Lang::En, now, None);
        assert!(matches!(&a[0], Answer::Value { title, sub, .. } if title == "21:00" && sub.contains("UTC+9")), "{a:?}");
        let a = answers("heure à new york", Lang::Fr, now, None);
        assert!(matches!(&a[0], Answer::Value { title, .. } if title == "07:00"), "{a:?}");
        assert!(answers("time in nowhereville", Lang::En, now, None).iter().all(|a| !matches!(a, Answer::Value { .. })));
    }

    #[test]
    fn settings_said_in_words() {
        let tw = |q: &str| tweak(q, false).into_iter().filter_map(|a| if let Answer::Tweak { tweak, .. } = a { Some(tweak) } else { None }).collect::<Vec<_>>();
        assert_eq!(tw("dock size 70"), vec![Tweak::Size("medium")]);
        assert_eq!(tw("dock size 100"), vec![Tweak::Size("large")]);
        assert_eq!(tw("corner radius 100"), vec![Tweak::Radius(34.0)]);
        assert_eq!(tw("make it pink"), vec![Tweak::Accent("#FF5FA2".into())]);
        assert_eq!(tw("theme cobalt"), vec![Tweak::Theme("cobalt")]);
        assert_eq!(tw("lyrics off"), vec![Tweak::Flag("lyrics", false)]);
        assert!(tw("chrome").is_empty());
        let page = |q: &str, l: Lang| pages(q, l).first().map(|a| if let Answer::Page { uri, .. } = a { *uri } else { "" });
        assert_eq!(page("display", Lang::Fr), Some("ms-settings:display"));
        assert_eq!(page("gestione dispositivi", Lang::It), Some("devmgmt.msc"));
        assert_eq!(page("event viewer", Lang::En), Some("eventvwr.msc"));
        assert_eq!(page("connessioni di rete", Lang::It), Some("ncpa.cpl"));
        // By the page's name in the UI language.
        assert_eq!(page("夜間モード", Lang::Ja), Some("ms-settings:nightlight"));
        assert!(pages("chrome", Lang::En).is_empty());
    }
}
