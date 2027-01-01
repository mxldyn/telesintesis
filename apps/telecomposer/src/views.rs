//! Vistas del host: mixer y matriz de ruteo MIDI. Son de texto, con los
//! colores de la ventana: lo elegido en celeste, lo encendido en verde, el mute en rojo.

use crate::setup::Route;
use crate::{App, meter};
use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use tele_engine::EngineCmd;
use tele_gfx::skin::tok;

const NAME_W: usize = 18;

/// Un color de la ventana, para el texto.
fn rgb(color: u32) -> Color {
    Color::Rgb((color >> 16) as u8, (color >> 8) as u8, color as u8)
}

fn short(name: &str, w: usize) -> String {
    let s: String = name.chars().take(w).collect();
    format!("{s:<w$}")
}

impl App {
    pub fn mixer_key(&mut self, key: KeyEvent) {
        let channels = self.setup.channels.len();
        // El último lugar es el master.
        let master = self.mixer_sel == channels;
        let delta = match key.code {
            KeyCode::Left => {
                self.mixer_sel = self.mixer_sel.saturating_sub(1);
                return;
            }
            KeyCode::Right => {
                self.mixer_sel = (self.mixer_sel + 1).min(channels);
                return;
            }
            KeyCode::Up => 1,
            KeyCode::Down => -1,
            KeyCode::PageUp => 8,
            KeyCode::PageDown => -8,
            KeyCode::Char('s') if !master => {
                self.toggle_solo(self.mixer_sel);
                return;
            }
            KeyCode::Char('m') if !master => {
                let c = &mut self.setup.channels[self.mixer_sel];
                c.mute = !c.mute;
                self.push_levels(self.mixer_sel);
                return;
            }
            _ => return,
        };
        if master {
            self.setup.main.volume = (self.setup.main.volume as i32 + delta).clamp(0, 127) as u8;
            self.engine.send(EngineCmd::Master(self.setup.main.volume));
        } else {
            let c = &mut self.setup.channels[self.mixer_sel];
            c.volume = (c.volume as i32 + delta).clamp(0, 127) as u8;
            self.push_levels(self.mixer_sel);
        }
    }

    pub fn draw_mixer(&self, frame: &mut Frame, area: Rect) {
        let block = Block::bordered().title(" mixer ");
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let status = self.engine.status();
        let mut lines = vec![Line::from(""), Line::from(format!("  {:NAME_W$} vol  {:24}  nivel", "canal", "")).fg(rgb(tok::label_dim()))];
        let row = |name: &str, vol: u8, mute: bool, peak: f64, selected: bool| {
            let style = if selected { Style::new().fg(rgb(tok::lit())).bold() } else { Style::new().fg(rgb(tok::label())) };
            let cells = vol as usize * 24 / 127;
            let bar_style = if mute { Style::new().fg(rgb(tok::off())) } else { Style::new().fg(rgb(tok::focus())) };
            Line::from(vec![
                Span::styled(format!("{} {} ", if selected { '▸' } else { ' ' }, short(name, NAME_W)), style),
                Span::styled(format!("{vol:>3}  "), style),
                Span::styled(format!("{}{}", "━".repeat(cells), "·".repeat(24 - cells)), bar_style),
                Span::raw("  "),
                meter(peak, 12),
                Span::styled(if mute { "  mute" } else { "" }, Style::new().fg(rgb(tok::alert())).bold()),
            ])
        };
        for (i, c) in self.setup.channels.iter().enumerate() {
            let name = format!("{:02} {}", i + 1, self.channel_label(i, NAME_W - 3).to_lowercase());
            lines.push(row(&name, c.volume, c.mute, status.channel_peak(i), self.mixer_sel == i));
        }
        lines.push(Line::from(""));
        let master_sel = self.mixer_sel == self.setup.channels.len();
        lines.push(row("master", self.setup.main.volume, false, status.peak(), master_sel));
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn route_on(&self, src: usize, dst: usize) -> bool {
        let r = Route { from: self.names.sources[src].clone(), to: self.names.destinations[dst].clone() };
        self.setup.routes.contains(&r)
    }

    pub fn routing_key(&mut self, key: KeyEvent) {
        let (rows, cols) = (self.names.sources.len(), self.names.destinations.len());
        let (mut r, mut c) = self.route_cursor;
        // Los lugares sin máquina no se ven: el cursor los salta.
        let step = |names: &[String], at: usize, d: i32| {
            let mut i = at as i32 + d;
            while (0..names.len() as i32).contains(&i) && names[i as usize].starts_with(crate::fleet::FREE) {
                i += d;
            }
            if (0..names.len() as i32).contains(&i) { i as usize } else { at }
        };
        match key.code {
            KeyCode::Up => r = step(&self.names.sources, r, -1),
            KeyCode::Down => r = step(&self.names.sources, r, 1),
            KeyCode::Left => c = step(&self.names.destinations, c, -1),
            KeyCode::Right => c = step(&self.names.destinations, c, 1),
            KeyCode::Enter => {
                let (src, dst) = self.route_cursor;
                if src >= rows || dst >= cols || self.names.sources[src].starts_with(crate::fleet::FREE) || self.names.destinations[dst].starts_with(crate::fleet::FREE) {
                    return;
                }
                let route = Route { from: self.names.sources[src].clone(), to: self.names.destinations[dst].clone() };
                let on = !self.route_on(src, dst);
                if on {
                    self.setup.routes.push(route);
                } else {
                    self.setup.routes.retain(|x| *x != route);
                }
                self.sync_routes();
            }
            _ => {}
        }
        self.route_cursor = (r, c);
        // Si el cursor quedó en un lugar vacío (se quitó esa máquina), baja al primero que haya.
        if self.names.sources.get(r).is_some_and(|n| n.starts_with(crate::fleet::FREE)) {
            self.route_cursor.0 = self.names.sources.iter().position(|n| !n.starts_with(crate::fleet::FREE)).unwrap_or(0);
        }
        if self.names.destinations.get(c).is_some_and(|n| n.starts_with(crate::fleet::FREE)) {
            self.route_cursor.1 = self.names.destinations.iter().position(|n| !n.starts_with(crate::fleet::FREE)).unwrap_or(0);
        }
    }

    pub fn draw_routing(&self, frame: &mut Frame, area: Rect) {
        let block = Block::bordered().title(" ruteo MIDI · fila = desde, columna = hacia ");
        let inner = block.inner(area);
        frame.render_widget(block, area);
        const COL: usize = 14;
        let mut header = vec![Span::raw(format!("  {:NAME_W$}", ""))];
        for (d, name) in self.names.destinations.iter().enumerate().filter(|(_, n)| !n.starts_with(crate::fleet::FREE)) {
            let style = if d == self.route_cursor.1 { Style::new().fg(rgb(tok::lit())).bold() } else { Style::new().fg(rgb(tok::label_dim())) };
            header.push(Span::styled(format!(" {}", short(name, COL - 1)), style));
        }
        let mut lines = vec![Line::from(""), Line::from(header)];
        for (s, name) in self.names.sources.iter().enumerate().filter(|(_, n)| !n.starts_with(crate::fleet::FREE)) {
            let row_sel = s == self.route_cursor.0;
            let style = if row_sel { Style::new().fg(rgb(tok::lit())).bold() } else { Style::new().fg(rgb(tok::label())) };
            let mut spans = vec![Span::styled(format!("{} {}", if row_sel { '▸' } else { ' ' }, short(name, NAME_W)), style)];
            for d in (0..self.names.destinations.len()).filter(|&d| !self.names.destinations[d].starts_with(crate::fleet::FREE)) {
                let on = self.route_on(s, d);
                let mut st = if on { Style::new().fg(rgb(tok::go())).bold() } else { Style::new().fg(rgb(tok::off())) };
                if (s, d) == self.route_cursor {
                    st = st.add_modifier(Modifier::REVERSED);
                }
                let glyph = if on { "●" } else { "·" };
                spans.push(Span::raw(" ".repeat(COL / 2)));
                spans.push(Span::styled(glyph, st));
                spans.push(Span::raw(" ".repeat(COL - COL / 2 - 1)));
            }
            lines.push(Line::from(spans));
        }
        lines.push(Line::from(""));
        lines.push(
            Line::from("  teletrack: notas en canales 1-8 disparan las pistas 1-8; m1-m8 mandan por su chan · teledrumz: canal 10 (gm) · telefemme: canales 1-16 = pistas 1-16 · teletaur: canal 12.")
                .fg(rgb(tok::label_dim())),
        );
        frame.render_widget(Paragraph::new(lines), inner);
    }
}
