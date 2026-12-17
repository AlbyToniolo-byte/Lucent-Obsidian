//! Control plane on the existing audio worker. Only the PCM streams get separate threads.
use super::{AudioState, Bound, Command, IMMDeviceEnumerator, LUCENT_CONTEXT, PCWSTR, apply,
    bind_device, latest, mirror::Mirror, notify, scalar_to_percent, stepped};
use std::collections::HashMap;

struct Secondary {
    stream: Mirror,
    endpoint: Bound,
    token: u64,
    delay_ms: u32,
}

#[derive(Default)]
pub(super) struct Outputs {
    source: Option<String>,
    routes: HashMap<String, Secondary>,
    next_token: u64,
    // Preserve the balance through repeated small steps and a drag through zero.
    balance: HashMap<String, u32>,
}

fn scaled(level: u32, peak: u32, master: u32) -> u32 {
    if peak == 0 { master } else { (level * master + peak / 2) / peak }
}

pub(super) fn set_level(b: &Bound, volume: u32, unmute: bool) -> Result<(), String> {
    unsafe {
        b.endpoint.SetMasterVolumeLevelScalar(volume as f32 / 100.0, &LUCENT_CONTEXT).map_err(|e| e.to_string())?;
        if unmute && volume > 0 && b.endpoint.GetMute().is_ok_and(|m| m.as_bool()) {
            b.endpoint.SetMute(false, &LUCENT_CONTEXT).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

impl Outputs {
    fn stop(&mut self) {
        self.source = None;
        self.routes.clear();
        self.balance.clear();
    }

    fn remove(&mut self, id: &str) {
        self.routes.remove(id);
        self.balance.clear();
        if self.routes.is_empty() {
            self.stop();
        }
    }

    pub(super) fn handle(&mut self, devices: &IMMDeviceEnumerator, bound: &mut Option<Bound>, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::Refresh => {
                self.balance.clear();
                return Ok(());
            }
            Command::Multi(false) => {
                self.stop();
                return Ok(());
            }
            Command::StreamFailed(token, reason) => {
                // A late error from a stopped stream must not remove a newer selection.
                if let Some((id, route)) = self.routes.iter().find(|(_, r)| r.token == token) {
                    let message = format!("{} · {reason}", route.endpoint.device_name);
                    self.remove(&id.clone());
                    return Err(message);
                }
                return Ok(());
            }
            Command::Rebind | Command::SetDefault(_) | Command::SetMute(_) => return apply(devices, bound, cmd),
            _ => {}
        }
        let primary = bound.as_ref().ok_or("no audio output device")?;
        let state = latest();
        match cmd {
            Command::Multi(true) => {
                if state.devices.len() < 2 { return Err("No other output available".into()); }
                self.source = Some(primary.device_id.clone());
            }
            Command::Mirror(id, enabled) => {
                if self.source.is_none() || id == primary.device_id || !state.devices.iter().any(|d| d.id == id) {
                    return Err("Output unavailable".into());
                }
                if !enabled {
                    self.remove(&id);
                } else if !self.routes.contains_key(&id) {
                    let wide = super::super::wide(&id);
                    let device = unsafe { devices.GetDevice(PCWSTR(wide.as_ptr())) }.map_err(|e| e.to_string())?;
                    let endpoint = bind_device(device).ok_or("Output unavailable")?;
                    self.next_token += 1;
                    let token = self.next_token;
                    let stream = Mirror::start(primary.device_id.clone(), id.clone(), 0, state.muted, move |e| {
                        notify(Command::StreamFailed(token, e));
                    })?;
                    self.routes.insert(id, Secondary { stream, endpoint, token, delay_ms: 0 });
                    self.balance.clear();
                }
            }
            Command::DeviceVolume(id, v) if self.source.is_some() => {
                let b = if id == primary.device_id { primary } else {
                    &self.routes.get(&id).ok_or("Output unavailable")?.endpoint
                };
                self.balance.clear();
                set_level(b, v, true)?;
            }
            Command::Delay(id, ms) => {
                let route = self.routes.get_mut(&id).ok_or("Output unavailable")?;
                route.stream.set_delay(ms);
                route.delay_ms = ms;
            }
            Command::SetVolume(_) | Command::Step(_) if !self.routes.is_empty() => {
                let master = match cmd {
                    Command::SetVolume(v) => v,
                    Command::Step(delta) => stepped(state.volume, delta),
                    _ => unreachable!(),
                };
                if self.balance.is_empty() {
                    for d in state.devices.iter().filter(|d| d.is_default || d.mirrored) {
                        self.balance.insert(d.id.clone(), d.volume);
                    }
                }
                let peak = self.balance.values().copied().max().unwrap_or(0);
                for b in std::iter::once(primary).chain(self.routes.values().map(|r| &r.endpoint)) {
                    let level = *self.balance.get(&b.device_id).ok_or("Output unavailable")?;
                    set_level(b, scaled(level, peak, master), false)?;
                }
                if state.muted && master > 0 {
                    unsafe { primary.endpoint.SetMute(false, &LUCENT_CONTEXT).map_err(|e| e.to_string())?; }
                }
            }
            _ => return apply(devices, bound, cmd),
        }
        Ok(())
    }

    pub(super) fn update(&mut self, state: &mut AudioState) {
        let Some(source) = &self.source else { return };
        if source != &state.device_id || state.devices.len() < 2 {
            self.stop();
            return;
        }
        let previous = self.routes.len();
        self.routes.retain(|id, _| state.devices.iter().any(|d| d.id == *id));
        if previous != self.routes.len() {
            self.balance.clear();
            if self.routes.is_empty() {
                self.stop();
                return;
            }
        }
        state.multi_output = true;
        for d in &mut state.devices {
            if d.is_default {
                d.volume = state.volume;
            } else if let Some(r) = self.routes.get(&d.id) {
                r.stream.set_muted(state.muted);
                d.mirrored = true;
                d.delay_ms = r.delay_ms;
                let ep = &r.endpoint.endpoint;
                unsafe {
                    if ep.GetMute().is_ok_and(|m| !m.as_bool()) {
                        d.volume = ep.GetMasterVolumeLevelScalar().map(scalar_to_percent).unwrap_or(0);
                    }
                }
            }
        }
        state.volume = state.devices.iter().map(|d| d.volume).max().unwrap_or(state.volume);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_preserves_relative_levels() {
        assert_eq!(scaled(80, 80, 40), 40);
        assert_eq!(scaled(60, 80, 40), 30);
        assert_eq!(scaled(0, 80, 100), 0);
        assert_eq!(scaled(0, 0, 20), 20);
        assert_eq!(scaled(60, 80, 0), 0);
    }

    #[test]
    fn source_change_disarms_mirroring() {
        let mut group = Outputs { source: Some("usb".into()), ..Default::default() };
        let mut state = AudioState::unavailable();
        state.device_id = "speakers".into();
        group.update(&mut state);
        assert!(group.source.is_none());
        assert!(!state.multi_output);
    }
}
