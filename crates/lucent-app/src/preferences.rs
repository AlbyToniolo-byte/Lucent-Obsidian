//! Apply preferences to the running shell and persist user changes.
use super::*;

#[derive(Debug, PartialEq)]
enum BarUpdate {
    Refresh,
    SwapGlass,
    Rebuild,
}

fn bar_update(old: &Settings, new: &Settings, current: Body, next: Body, has_bars: bool) -> BarUpdate {
    if old.gpu_preference != new.gpu_preference || old.glass_all_monitors != new.glass_all_monitors {
        BarUpdate::Rebuild
    } else if current == next && old.capture_visible == new.capture_visible {
        BarUpdate::Refresh
    } else if has_bars && current != Body::Pure && next != Body::Pure {
        // Preserve the open Start menu and avoid flashing the windows.
        BarUpdate::SwapGlass
    } else {
        BarUpdate::Rebuild
    }
}

impl App {
    /// New settings from Settings (`save`: written shortly, a slider drag is one write) or from a widget (saved
    /// already): every dock, panel and service follows at once, nothing restarts.
    pub(super) fn apply_settings(&mut self, event_loop: &ActiveEventLoop, new: Settings, save: bool) {
        if save {
            self.remember();
        }
        let old = std::mem::replace(&mut self.settings, new.clone());
        if new.capture_visible != old.capture_visible {
            self.capture_off_at = new.capture_visible.then(|| Instant::now() + CAPTURE_VISIBLE_FOR);
        }
        if new.launch_at_login != old.launch_at_login {
            set_autostart(new.launch_at_login);
        }
        if new.music_ambiance != old.music_ambiance {
            self.sync_ambient();
        }
        if new.dynamic_notch != old.dynamic_notch {
            self.sync_notch(event_loop);
        }
        // The diagnostics trail: whitelisted values, other keys by name only.
        lucent_core::diagnostics::settings_saved(&old, &new);
        // A command-line override (--theme, --frost, --lang) lasts until Settings changes that setting.
        if new.theme != old.theme {
            self.options.theme = None;
        }
        if new.glass_frost_level != old.glass_frost_level {
            self.options.frost = None;
        }
        if new.language != old.language {
            self.options.lang = None;
        }
        if save {
            self.settings_save = Some(Instant::now() + Duration::from_millis(250));
        }
        self.host.set_settings(new.clone());
        if new.stage_wallpaper && !old.stage_wallpaper {
            stage::follow(&self.host, &self.rt);
        }

        self.update_locale(&old, &new);
        if new.start_button_image_path != old.start_button_image_path {
            self.set_start_media(new.start_button_image_path.as_deref().and_then(start_media));
        }
        if let Err(e) = self.update_bars(event_loop, &old, &new) {
            self.error = Some(e);
            return self.quit(event_loop, concat!("preferences.rs:", line!()));
        }
        self.update_shortcuts(&old, &new);
        if (&new.window_animation_style, &new.window_animation_speed, new.macos_window_animation) != (&old.window_animation_style, &old.window_animation_speed, old.macos_window_animation) {
            genie::set_style(&new.window_animation_style, &new.window_animation_speed);
            genie::set_title_bar_hook(new.macos_window_animation);
        }
        // Only while this run manages the taskbar (`--hide-taskbar`): given back, then taken in the new mode.
        if new.taskbar_mode != old.taskbar_mode && self.options.hide_taskbar {
            self.taskbar = None;
            self.taskbar = shell::TaskbarGuard::arm(&new.taskbar_mode);
            if let Some(t) = &mut self.taskbar {
                t.apply();
            }
            if let Err(e) = self.sync_bars(event_loop) {
                self.error = Some(e);
                return self.quit(event_loop, concat!("preferences.rs:", line!()));
            }
        }
        if new.providers != old.providers || new.prayer != old.prayer || new.simulation != old.simulation {
            self.runner.send(Act::RefreshAll);
        }
        if new.prayer != old.prayer {
            self.prayer_alerts(event_loop);
        }
        if new.automations != old.automations {
            self.calendar_alerts(event_loop, None);
        }
        if let Some(p) = &self.picker {
            p.panel.redraw();
        }
        if let Some(p) = &self.settings_panel {
            p.panel.redraw();
        }
        if let Some(w) = &self.wizard {
            w.panel.redraw();
        }
    }

    fn update_locale(&mut self, old: &Settings, new: &Settings) {
        let lang = Lang::parse(&new.language);
        if lang != self.lang || new.font != old.font {
            self.lang = lang;
            lucent_render::set_font(&new.font);
            for bar in &mut self.bars {
                bar.renderer.set_locale(lang.code());
            }
            if let Some(is) = &mut self.island {
                is.panel.set_locale(lang);
            }
            // The picker's names and search are in the old language: it opens again in the new one.
            self.picker = None;
            if let Some(p) = &mut self.settings_panel {
                p.set_locale(lang);
            }
            if let Some(w) = &mut self.wizard {
                w.panel.set_locale(lang);
            }
            for p in &mut self.pinned {
                p.panel.set_locale(lang);
            }
            if let Some(w) = &mut self.switcher {
                w.panel.set_locale(lang);
            }
        }
    }

    fn update_bars(&mut self, event_loop: &ActiveEventLoop, old: &Settings, new: &Settings) -> Result<(), String> {
        let modules_changed = new.disabled_modules != old.disabled_modules;
        if modules_changed {
            self.layout = widgets::layout(self.host.db().kv_get("layout").as_deref(), &new.disabled_modules);
        }

        let body = if self.options.test_pill { Body::Pure } else { dock::body_of(new, dxgi_capture::live_supported()) };
        match bar_update(old, new, self.body, body, !self.bars.is_empty()) {
            BarUpdate::Rebuild => return self.rebuild_bars(event_loop, body, new.gpu_preference != old.gpu_preference),
            BarUpdate::SwapGlass => self.swap_glass(body),
            BarUpdate::Refresh => {}
        }

        let apps = new.apps_max != old.apps_max || new.app_order != old.app_order || new.apps_scope != old.apps_scope;
        let n_bars = self.bars.len();
        let extras_live = self.extras_live();
        let snapshot = self.snapshot();
        for i in 0..self.bars.len() {
            let bar = &mut self.bars[i];
            let was = bar.body;
            bar.body = bar_body(self.body, new, i, extras_live);
            // Follow whether the main bar actually renders live glass.
            if i == 0 && was != bar.body && self.body == Body::Live && self.capture_started {
                let extras = n_bars > 1 && extras_live;
                graphics::configure(Some(bar.hwnd.0 as isize), bar.body == Body::Live, snapshot, extras);
            }
            bar.dock.apply_settings(new.clone(), self.lang);
            if modules_changed {
                bar.dock.reload_layout(self.layout.clone());
            }
            let load = if apps { bar.dock.set_apps(self.apps.to_vec()) } else { Vec::new() };
            let base = bar.base;
            bar.layout(base);
            if !bar.live() {
                bar.upload_flat();
            }
            for key in load {
                self.want_icon(i, key);
            }
        }
        if new.position != old.position || watch::Rules::from(new) != watch::Rules::from(old) {
            // A dock slid away while auto-hide goes off comes back now (desktop-only: the watcher decides).
            if !new.auto_hide_dock && !new.desktop_only {
                for bar in self.bars.iter_mut().filter(|b| b.auto_hidden) {
                    bar.auto_hidden = false;
                    bar.dock.set_hidden(false);
                    if !bar.full {
                        bar.show();
                    }
                }
            }
            self.sync_watch();
            // The watcher never hides a dock whose place it does not know.
            for (i, bar) in self.bars.iter_mut().enumerate() {
                bar.sync_hit(i, &self.watch);
            }
        }
        self.sync_bands();
        Ok(())
    }

    fn rebuild_bars(&mut self, event_loop: &ActiveEventLoop, body: Body, gpu_changed: bool) -> Result<(), String> {
        if body != Body::Live && self.capture_started {
            graphics::configure(None, false, false, false);
        }
        self.body = body;
        // A Start menu switch (« Visible dans les captures », « Mode clair ») rebuilds the docks: its menu opens
        // again on the new one instead of vanishing under the click.
        let menus: Vec<usize> = (0..self.bars.len()).filter(|&i| self.bars[i].dock.widgets.menu_open()).collect();
        let data = self.bars.first_mut().map(|b| std::mem::take(&mut b.dock.widgets.data));
        if gpu_changed {
            // The docks are rebuilt on the processor just picked: the old devices and the genie overlay on them go
            // first, so the new ones are built on the chosen adapter.
            self.gpus.clear();
            self.genie_installed = false;
        }
        self.bars.clear();
        self.sync_bars(event_loop)?;
        self.seed_bars(data);
        for i in menus {
            if let Some(bar) = self.bars.get_mut(i) {
                bar.dock.toggle_start();
                bar.sync_hit(i, &self.watch);
                bar.redraw();
            }
        }
        Ok(())
    }

    fn update_shortcuts(&mut self, old: &Settings, new: &Settings) {
        if new.admin_keys != old.admin_keys {
            let (on, host) = (new.admin_keys, self.host.clone());
            if !on {
                self.sync_keys(); // the helper stops before its file goes
            }
            // Windows' administrator prompt: off this thread; `admin:keys` carries the answer.
            let _ = std::thread::Builder::new().name("lucent-admin-keys".into()).spawn(move || {
                let r = lucent_core::win32::admin_keys::set(on);
                host.emit("admin:keys", serde_json::json!({ "on": on, "error": r.err() }));
            });
        }
        if (new.win_key_menu, new.app_hotkeys, new.alt_tab, new.search_hotkey, new.screenshot_dock) != (old.win_key_menu, old.app_hotkeys, old.alt_tab, old.search_hotkey, old.screenshot_dock) {
            self.sync_keys();
            if !new.alt_tab {
                self.switcher = None;
            }
        }
    }

    /// The settings as they are, to lucent.db; a setting still overridden from the command line keeps its stored value.
    pub(super) fn save_settings(&mut self) {
        self.settings_save = None;
        let db = self.host.db();
        let result = if self.options.theme.is_none() && self.options.frost.is_none() && self.options.lang.is_none() {
            self.settings.save(db)
        } else {
            let mut s = self.settings.clone();
            let stored = Settings::load(db);
            if self.options.theme.is_some() {
                s.theme = stored.theme;
            }
            if self.options.frost.is_some() {
                s.glass_frost_level = stored.glass_frost_level;
            }
            if self.options.lang.is_some() {
                s.language = stored.language;
            }
            s.save(db)
        };
        if let Err(e) = result {
            eprintln!("lucent-obsidian: settings: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use BarUpdate::*;
    use Body::*;

    #[test]
    fn only_compatible_glass_changes_reuse_windows() {
        let old = Settings::default();
        let mut new = old.clone();
        assert_eq!(bar_update(&old, &new, Pure, Pure, true), Refresh);
        assert_eq!(bar_update(&old, &new, Live, Solid, true), SwapGlass);
        assert_eq!(bar_update(&old, &new, Solid, Live, false), Rebuild);
        assert_eq!(bar_update(&old, &new, Live, Pure, true), Rebuild);
        new.capture_visible = !old.capture_visible;
        assert_eq!(bar_update(&old, &new, Live, Live, true), SwapGlass);
        assert_eq!(bar_update(&old, &new, Pure, Pure, true), Rebuild);
        new.glass_all_monitors = !old.glass_all_monitors;
        assert_eq!(bar_update(&old, &new, Solid, Live, true), Rebuild);
    }
}
