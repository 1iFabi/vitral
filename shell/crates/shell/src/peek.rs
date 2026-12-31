//! Space on a file that is picked shows it. Everything slow happens in `vitral_platform::peek`.
use crate::app::{App, Tick};
use crate::state::*;
use crate::views::topic;
use vitral_compose::Bitmap;
use vitral_core::config::PeekSound;
use vitral_platform::{keys, util};
use vitral_platform::peek::{Cmd, Event};
use std::sync::atomic::Ordering::Relaxed;

impl App {
    pub fn peek_key(&mut self, on: bool) {
        if !on {
            return if self.panel() == Some(&What::Peek) { self.close(false) } else { self.peek_end() };
        }
        // What was open before may have said otherwise in the meantime.
        keys::PEEKING.store(true, Relaxed);
        let room = self.screen(self.here()).map(|s| (s.m.w as u32, s.m.h as u32)).unwrap_or((1920, 1080));
        let (w, h) = self.st.cfg.peek.size.share();
        let _ = self.to.peek.send(Cmd::Open((room.0 as f32 * w) as u32, (room.1 as f32 * h) as u32));
    }
    /// The folder has something to show, or no longer.
    pub fn peek(&mut self, e: Event) {
        // It was put away while the file was being read.
        if !keys::PEEKING.load(Relaxed) {
            return;
        }
        match e {
            Event::Show(f) => {
                let there = self.shown.panel.as_ref().filter(|p| p.what == What::Peek).map(|p| p.monitor);
                self.st.peek_at = f.at.map(|(x, y, side)| vitral_core::rect(x as f32, y as f32, side as f32, side as f32));
                let home = self.st.peek_at.map(|r| util::monitor_at(r.cx() as i32, r.cy() as i32)).filter(|m| self.screen(*m).is_some());
                let monitor = there.or(home).unwrap_or_else(|| self.here());
                let scale = self.screen(monitor).map_or(1.0, |s| s.scale);
                let mut p = Peek::new(*f, scale, self.gfx.shared.clone());
                if let Some(f) = &mut p.film {
                    p.muted = match self.st.cfg.peek.sound {
                        // Nobody wants two things to be heard at once.
                        PeekSound::Free => self.st.track.as_ref().is_some_and(|t| t.playing),
                        PeekSound::Always => false,
                        PeekSound::Never => true,
                    };
                    f.mute(p.muted);
                    p.playing = self.st.cfg.peek.play;
                    f.play(p.playing);
                }
                self.st.peek = Some(p);
                self.turned = 0;
                if there.is_none() {
                    self.open(What::Peek, Some(monitor), None);
                }
                self.dirty |= topic::PEEK;
                self.later(Tick::Peek, 30);
            }
            Event::Page(path, b, at) => {
                if let Some(p) = self.st.peek.as_mut().filter(|p| p.path == path) {
                    if let PeekKind::Page { at: now, .. } = &mut p.kind {
                        *now = at;
                    }
                    (p.picture, p.coming) = (Some(Bitmap::new(b.w, b.h, b.bgra)), None);
                    self.dirty |= topic::PEEK;
                }
            }
            Event::Gone => {
                // Its icon may not be there any more.
                self.st.peek_at = None;
                self.peek_key(false)
            }
        }
    }
    pub fn peek_do(&mut self, d: PeekDo) {
        let Some(p) = &mut self.st.peek else { return };
        match (d, &p.film) {
            (PeekDo::Page(by), _) => {
                let PeekKind::Page { at, all } = p.kind else { return };
                let to = (p.coming.unwrap_or(at) as i64 + by as i64).clamp(0, all as i64 - 1) as u32;
                // One at a time: a wheel is quicker than any page.
                if to != at && p.coming.is_none() {
                    p.coming = Some(to);
                    let _ = self.to.peek.send(Cmd::Page(to));
                }
            }
            (PeekDo::Play, Some(f)) => {
                p.playing ^= true;
                f.play(p.playing);
                self.later(Tick::Peek, 100);
            }
            (PeekDo::Mute, Some(f)) => {
                p.muted ^= true;
                f.mute(p.muted);
            }
            _ => {}
        }
        self.dirty |= topic::PEEK;
    }
    /// The line under a film moves on.
    pub fn peek_on(&mut self) {
        let Some(p) = &mut self.st.peek else { return };
        let Some(f) = &p.film else { return };
        if f.failed() || f.length() > 0.0 && !f.playing() && f.at() > f.length() - 0.15 {
            p.playing = false;
        }
        let waits = p.kind == PeekKind::Film && p.surface.is_none() && !f.failed();
        if waits {
            p.surface = f.surface(&self.gfx.compositor).and_then(|s| s.inspect_err(|e| eprintln!("film: {e}")).ok());
        }
        if p.playing || waits {
            self.after(Tick::Peek, if waits { 30 } else { 200 });
        }
        self.dirty |= topic::PEEK;
    }
    /// Something else has taken its place, or it has been closed.
    pub fn peek_over(&mut self) {
        if self.st.peek.is_some() && self.panel() != Some(&What::Peek) {
            self.peek_end();
        }
    }
    fn peek_end(&mut self) {
        self.st.peek = None;
        self.cancel(Tick::Peek);
        keys::PEEKING.store(false, Relaxed);
        let _ = self.to.peek.send(Cmd::Close);
    }
}
