use super::*;
pub fn hex(rgb: Option<[u8; 3]>) -> String {
    rgb.map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}"))
        .unwrap_or_default()
}
fn parse(s: &str) -> Result<Option<[u8; 3]>, ()> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let s = s.strip_prefix('#').unwrap_or(s);
    if s.len() != 6 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(());
    }
    let [_, r, g, b] = u32::from_str_radix(s, 16).map_err(|_| ())?.to_be_bytes();
    Ok(Some([r, g, b]))
}
impl ScPulseUi {
    pub(super) fn extra(&mut self, msg: Message) -> Task<Message> {
        use Message::*;
        match msg {
            Overlay => {
                if let Some(id) = self.overlay.take() {
                    if self.main_window.is_none() {
                        self.current_hd_artwork = None;
                    }
                    return window::close(id);
                }
                let (id, task) = window::open(window::Settings {
                    size: Size::new(340., 84.),
                    decorations: false,
                    resizable: false,
                    level: window::Level::AlwaysOnTop,
                    exit_on_close_request: false,
                    position: window::Position::Centered,
                    ..Default::default()
                });
                self.overlay = Some(id);
                return task.map(|_| OverlayReady);
            }
            OverlayReady => {}
            OverlayDrag => {
                if let Some(id) = self.overlay {
                    return window::drag(id);
                }
            }
            QueueMenu(i) => self.menu = self.active_queue.get(i).cloned().map(Box::new),
            TrackMenu(t) => self.menu = t,
            Similar(seeds, artist, title) => {
                self.menu = None;
                self.fullscreen_player = false;
                self.last_search_query = title.clone();
                self.search_from_for_you = true;
                self.is_searching = true;
                self.active_tab = ActiveTab::Search;
                self.search_results.clear();
                self.list_page = 0;
                self.status_banner = Some("Подбираем похожие треки…".into());
                let _ = self.cmd_tx.send(PlayerCommand::Similar {
                    seeds,
                    artist,
                    title,
                });
            }
            BlockTrack(id, name) => {
                self.menu = None;
                let _ = self.cmd_tx.send(PlayerCommand::ToggleBlockTrack(id, name));
            }
            BlockArtist(id, name) => {
                self.menu = None;
                let _ = self.cmd_tx.send(PlayerCommand::ToggleBlockArtist(id, name));
            }
            DragStart(list, from, id) => self.drag = Some((list, from, id, from)),
            DragOver(list, to) => {
                if let Some(d) = &mut self.drag {
                    if d.0 == list {
                        d.3 = to;
                    }
                }
            }
            DragLeave(list, index) => {
                if let Some(d) = &mut self.drag {
                    if d.0 == list && d.3 == index {
                        d.3 = d.1;
                    }
                }
            }
            DragCancel => self.drag = None,
            DragFinish => {
                if let Some((playlist, from, id, to)) = self.drag.take() {
                    if from != to {
                        let _ = self.cmd_tx.send(PlayerCommand::MoveTrack {
                            playlist,
                            from,
                            to,
                            id,
                        });
                    }
                }
            }
            QueuePage(page) => {
                self.queue_page = page;
                return self.prefetch_visible_media();
            }
            Period(period) => {
                self.period = period;
                self.report = None;
                let _ = self.cmd_tx.send(PlayerCommand::Report(period));
            }
            ToggleDuck => {
                let _ = self.cmd_tx.send(PlayerCommand::ToggleDuck);
            }
            ColorInput(accent, s) => {
                if accent {
                    self.accent_input = s
                } else {
                    self.background_input = s
                }
            }
            Palette(_) | Dynamic(_) | ApplyColors | Karaoke(_) | ConsentDiscord(_) => {
                let a = &mut self.config.appearance;
                match msg {
                    Palette(p) => {
                        *a = scpulse_core::config::Appearance {
                            palette: p,
                            ..Default::default()
                        };
                        self.accent_input.clear();
                        self.background_input.clear();
                    }
                    Dynamic(v) => a.dynamic = v,
                    ApplyColors => {
                        let (Ok(accent), Ok(background)) =
                            (parse(&self.accent_input), parse(&self.background_input))
                        else {
                            self.status_banner =
                                Some("Введите цвет в формате #RRGGBB или очистите поле.".into());
                            return Task::none();
                        };
                        a.accent = accent;
                        a.background = background;
                        a.dynamic = false;
                        self.status_banner = None;
                    }
                    Karaoke(v) => self.config.karaoke = v,
                    ConsentDiscord(v) => self.config.discord_duck = v,
                    _ => unreachable!(),
                }
                let _ = self
                    .cmd_tx
                    .send(PlayerCommand::UpdateConfig(Box::new(self.config.clone())));
            }
            _ => unreachable!("unhandled UI message {msg:?}"),
        }
        Task::none()
    }
}
