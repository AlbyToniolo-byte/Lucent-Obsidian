//! « Ruban Tapo »: a TP-Link Tapo L900 LED strip on the local network (power, colour, white,
//! brightness), with the `tapo` crate (the library the TapoStrip tool used through Python).
//!
//! Credentials are the Tapo account's, kept in the DPAPI secret store (`tapo_email`,
//! `tapo_password`, `tapo_ip`). The authenticated session is reused; when a call fails (session
//! expired, strip rebooted) it reconnects once and retries, like the original tool.

use serde::{Deserialize, Serialize};
use tapo::{ApiClient, RgbLightStripHandler};
use tokio::sync::Mutex;

const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Credentials {
    pub email: String,
    pub password: String,
    pub ip: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StripState {
    /// The name given to the strip in the Tapo app.
    pub name: String,
    pub on: bool,
    pub brightness: u8,
    pub hue: u16,
    pub saturation: u16,
    /// White temperature in kelvin; 0 = a colour (hue / saturation) is shown.
    pub kelvin: u16,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StripAction {
    Power { on: bool },
    Brightness { value: u8 },
    Color { hue: u16, saturation: u8 },
    White { kelvin: u16 },
}

impl StripAction {
    /// Clamps to what the strip accepts (brightness 1..100, hue 0..360, saturation 0..100, 2500..6500 K).
    fn clamped(self) -> Self {
        match self {
            Self::Brightness { value } => Self::Brightness { value: value.clamp(1, 100) },
            Self::Color { hue, saturation } => Self::Color { hue: hue.min(360), saturation: saturation.min(100) },
            Self::White { kelvin } => Self::White { kelvin: kelvin.clamp(2500, 6500) },
            power => power,
        }
    }
}

static SESSION: Mutex<Option<(Credentials, RgbLightStripHandler)>> = Mutex::const_new(None);

async fn connect(c: &Credentials) -> Result<RgbLightStripHandler, String> {
    ApiClient::new(&c.email, &c.password)
        .with_timeout(TIMEOUT)
        .l900(&c.ip)
        .await
        .map_err(|e| format!("Tapo strip unreachable at {}: {e}", c.ip))
}

async fn run(strip: &RgbLightStripHandler, action: Option<&StripAction>) -> Result<StripState, tapo::Error> {
    match action {
        Some(StripAction::Power { on: true }) => strip.on().await?,
        Some(StripAction::Power { on: false }) => strip.off().await?,
        Some(StripAction::Brightness { value }) => strip.set_brightness(*value).await?,
        Some(StripAction::Color { hue, saturation }) => strip.set_hue_saturation(*hue, *saturation).await?,
        Some(StripAction::White { kelvin }) => strip.set_color_temperature(*kelvin).await?,
        None => {}
    }
    let info = strip.get_device_info().await?;
    Ok(StripState {
        name: info.nickname,
        on: info.device_on,
        brightness: info.brightness,
        hue: info.hue.unwrap_or(0),
        saturation: info.saturation.unwrap_or(100),
        kelvin: info.color_temp,
    })
}

/// Applies `action` (if any) and returns the strip's state afterwards.
pub async fn apply(creds: Credentials, action: Option<StripAction>) -> Result<StripState, String> {
    let action = action.map(StripAction::clamped);
    let mut session = SESSION.lock().await;
    if session.as_ref().is_none_or(|(c, _)| *c != creds) {
        *session = Some((creds.clone(), connect(&creds).await?));
    }
    let strip = &session.as_ref().expect("connected above").1;
    match run(strip, action.as_ref()).await {
        Ok(state) => Ok(state),
        Err(_) => {
            // Session expired or strip restarted: one fresh login, then retry.
            *session = None;
            let strip = connect(&creds).await?;
            let state = run(&strip, action.as_ref()).await.map_err(|e| e.to_string())?;
            *session = Some((creds, strip));
            Ok(state)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_parse_from_the_widget_and_are_clamped() {
        let a: StripAction = serde_json::from_str(r#"{"kind":"color","hue":400,"saturation":120}"#).unwrap();
        assert_eq!(a.clamped(), StripAction::Color { hue: 360, saturation: 100 });
        let w: StripAction = serde_json::from_str(r#"{"kind":"white","kelvin":9000}"#).unwrap();
        assert_eq!(w.clamped(), StripAction::White { kelvin: 6500 });
        let b: StripAction = serde_json::from_str(r#"{"kind":"brightness","value":0}"#).unwrap();
        assert_eq!(b.clamped(), StripAction::Brightness { value: 1 });
        let p: StripAction = serde_json::from_str(r#"{"kind":"power","on":true}"#).unwrap();
        assert_eq!(p.clamped(), StripAction::Power { on: true });
    }
}
