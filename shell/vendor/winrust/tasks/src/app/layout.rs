use std::ptr::null;
use winapi::shared::windef::HWND;
use super::*;

/// Asks for the paint that found the state in use.
pub const REPAINT_TIMER: usize = 78;
pub const TOAST_TIMER: usize = 79;

/// A button of the header without its label: only the icon, the label is its tooltip.
pub const ICON_BTN_W: f64 = 36.0;

/// The header's buttons lose their labels from the left until together they fit in `room`, so that they never reach the search.
fn fit_buttons(widths: &mut [i32], icon: i32, room: i32) {
    for i in 0..widths.len() {
        if widths.iter().sum::<i32>() <= room {
            return;
        }
        widths[i] = widths[i].min(icon);
    }
}

/// The narrowest the name of a row gets before another column gives up its place.
const NAME_MIN: f64 = 150.0;

/// Makes the columns (their width, and whether the user set it) fill `room`: what is left goes to the one that stretches
/// (width 0) or else to the name, and what does not fit is left out from the right, never cut in half.
fn fit_columns(cols: &mut Vec<(f64, bool)>, room: f64) {
    loop {
        let stretch = cols.iter().position(|c| c.0 == 0.0);
        let rest: f64 = cols.iter().skip(1).map(|c| if c.0 == 0.0 { NAME_MIN } else { c.0 }).sum();
        let name = cols.first().map_or(0.0, |c| c.0.min(NAME_MIN));
        if name + rest > room && cols.len() > 2 {
            cols.pop();
            continue;
        }
        let Some(first) = cols.first_mut() else { return };
        first.0 = if stretch.is_some() || first.1 { first.0.min(room - rest).max(name) } else { room - rest };
        if let Some(i) = stretch {
            cols[i].0 = room - cols.iter().map(|c| c.0).sum::<f64>();
        }
        return;
    }
}

/// The devices on the left, and the chosen one.
pub fn perf_panes(body: R, s: f64) -> (R, R) {
    let px = |v: f64| (v * s).round() as i32;
    let list = R::new(body.l, body.t, body.l + px(224.0).min(body.w() / 3), body.b);
    (list, R::new(list.r + px(20.0), body.t, body.r, body.b))
}

/// How high the card of a hint is.
pub fn hint_h(g: &G, text: &str, w: i32) -> i32 {
    g.wrap_h(text, Font::Ui, w - g.px(46.0 + 18.0)) + g.px(28.0)
}

impl App {
    // ================= раскладка =================
    pub fn compute_layout(&self, g: &G, ui: &Ui, d: &Data, w: i32, h: i32) -> Lay {
        let s = g.s;
        let px = |v: f64| (v * s).round() as i32;
        let nav_w = px(if w >= px(NAV_FOLDS) { NAV_W_OPEN } else { NAV_W });
        let nav = R::new(0, 0, nav_w, h);
        let mut y = px(60.0);
        let nav_items: Vec<R> = (0..NAV.len()).map(|i| {
            if group_title(i).is_some() {
                y += px(if nav_w > px(NAV_W) { 28.0 } else { 14.0 });
            }
            // the settings keep to the bottom, as in Vitral's own window
            let t = if NAV[i].0 == Page::Settings { h - px(14.0 + 35.0) } else { y };
            y += px(37.0);
            R::new(px(12.0), t, nav_w - px(12.0), t + px(35.0))
        }).collect();
        let tools = ui.page_has_search();
        let band = R::new(nav_w, 0, w, px(if tools { BAND_TOOLS_H } else { BAND_H }));
        let (left, end) = (nav_w + px(MARGIN), w - px(MARGIN));
        // the window's own buttons, right to left: close, whole screen, away
        let caption = [2, 1, 0].map(|i| R::new(w - px(27.0 + 34.0 * (i + 1) as f64), px(20.0), w - px(27.0 + 34.0 * i as f64), px(54.0)));
        let title = R::new(left, px(16.0), caption[0].l - px(12.0), px(58.0));
        // кнопки справа налево
        let mut buttons = vec![];
        let mut right = end;
        // like Windows' own: with Explorer selected on "Processes" the button restarts it instead of taking the desktop away
        let restart = ui.page == Page::Processes && ui.sel.as_ref().and_then(|k| ui.rows.iter().find(|r| &r.key == k)).is_some_and(crate::restart::offered);
        let mut all = page_buttons(ui.page);
        if let Some(b) = all.iter_mut().find(|b| restart && b.0 == Btn::EndTask) {
            *b = (Btn::Restart, crate::restart::label(), '\u{E72C}');
        }
        let mut widths: Vec<i32> = all.iter().map(|b| if b.1.is_empty() { px(ICON_BTN_W) } else { g.text_w(b.1, Font::Semibold) + px(50.0) }).collect();
        let cue_w = g.text_w(search_placeholder(), Font::Ui);
        let gap = px(8.0);
        fit_buttons(&mut widths, px(ICON_BTN_W), end - left - px(SEARCH_MIN_LOGICAL) - gap * all.len() as i32);
        let (tool_t, tool_b) = (px(64.0), px(64.0 + 34.0));
        for ((btn, label, glyph), bw) in all.into_iter().zip(widths).rev() {
            buttons.push((R::new(right - bw, tool_t, right, tool_b), btn, label, glyph));
            right -= bw + gap;
        }
        buttons.reverse();
        let sw = search_min_w(cue_w, s).min(right - left);
        let search = R::new(left, tool_t, left + sw, tool_b);
        let search_cue = search_cue_for_width(sw, cue_w, s, lang!());
        let body = R::new(left, band.b, end, h - px(20.0));
        let mut lay = Lay {
            client: R::new(0, 0, w, h),
            nav,
            nav_items,
            band,
            title,
            caption,
            search,
            search_cue,
            buttons,
            body,
            card: R::new(0, 0, 0, 0),
            header: R::new(0, 0, 0, 0),
            rows_area: R::new(0, 0, 0, 0),
            cols: vec![],
            col_x: vec![],
            vbar: R::new(0, 0, 0, 0),
            perf_list: R::new(0, 0, 0, 0),
            perf_items: vec![],
            perf_main: R::new(0, 0, 0, 0),
            perf_content_h: 0.0,
            perf_last_bottom: 0,
            setting_cards: vec![],
            run_panel: R::new(0, 0, 0, 0),
            run_label: R::new(0, 0, 0, 0),
            run_input: R::new(0, 0, 0, 0),
            run_ok: R::new(0, 0, 0, 0),
            run_cancel: R::new(0, 0, 0, 0),
            run_browse: R::new(0, 0, 0, 0),
        };
        if ui.has_table() {
            let cols = columns(ui.page);
            let hh = px(if ui.page == Page::Processes { 60.0 } else { 42.0 });
            // as high as its rows, at least a few of them
            let rows_h = (ui.rows.len() as i32).saturating_mul(px(ROW_H)).max(px(ROW_H * 4.0));
            let pad = px(8.0);
            lay.card = R::new(body.l, body.t, body.r, body.b.min(body.t + hh + rows_h + pad * 2));
            lay.header = R::new(body.l + pad, body.t, body.r - pad, body.t + hh);
            lay.rows_area = R::new(body.l + pad, body.t + hh + pad / 2, body.r - pad, lay.card.b - pad);
            lay.cols = order::shown(&order::whole(d.cfg.cols.get(&(ui.page as usize)), cols.len()));
            let mut widths: Vec<(f64, bool)> = lay.cols.iter().map(|&i| {
                let set = d.cfg.colw.get(&(ui.page as usize)).and_then(|v| v.get(i)).is_some_and(|w| *w > 0.0);
                (col_width(&d.cfg, ui.page, i, cols[i].w), set)
            }).collect();
            fit_columns(&mut widths, lay.rows_area.w() as f64 / s);
            lay.cols.truncate(widths.len());
            let mut x = lay.rows_area.l;
            lay.col_x.push(x);
            for (w, _) in &widths {
                x += px(*w);
                lay.col_x.push(x);
            }
            // beside the figures, not over them
            lay.vbar = R::new(lay.rows_area.l, lay.rows_area.t, lay.card.r - px(2.0), lay.rows_area.b);
        }
        match ui.page {
            Page::Performance => {
                // «Сводка графиков»: список ресурсов убран, график занимает всю страницу
                if d.cfg.summary {
                    lay.perf_list = R::new(body.l, body.t, body.l, body.b);
                    lay.perf_main = body;
                } else {
                    (lay.perf_list, lay.perf_main) = perf_panes(body, s);
                    let n = perf_kinds(d).len().max(1) as i32;
                    let item_h = px(68.0).min(body.h() / n); // при множестве устройств пункты сжимаются
                    lay.perf_items = (0..n).map(|i| R::new(lay.perf_list.l, body.t + i * item_h, lay.perf_list.r, body.t + (i + 1) * item_h - px(6.0).min(item_h / 8))).collect();
                    lay.vbar = R::new(lay.perf_main.l, body.t, body.r + px(14.0), body.b);
                    let pl = perf_layout(lay.perf_main, s, perf_metrics(d, ui.perf_sel));
                    lay.perf_content_h = pl.content_h as f64;
                    lay.perf_last_bottom = pl.last_bottom;
                }
            }
            Page::Settings => {
                let ids = [SettingId::Tray, SettingId::Etw, SettingId::GpuTemp, SettingId::AskEnd];
                lay.setting_cards = ids.iter().enumerate().map(|(i, id)| { let t = body.t + i as i32 * px(68.0); (R::new(body.l, t, body.r, t + px(62.0)), *id) }).collect();
            }
            _ => {}
        }
        // окно «Запустить новую задачу» — по центру рабочей области
        if ui.run {
            let w = px(520.0).min(body.w() - px(40.0));
            let h = px(200.0);
            let x = body.l + (body.w() - w) / 2;
            let y = body.t + ((body.h() - h) / 2 - px(56.0)).max(px(16.0));
            lay.run_panel = R::new(x, y, x + w, y + h);
            lay.run_label = R::new(x + px(24.0), y + px(62.0), x + px(24.0) + px(58.0), y + px(62.0) + px(36.0));
            lay.run_input = R::new(x + px(24.0) + px(66.0), y + px(62.0), x + w - px(24.0), y + px(62.0) + px(36.0));
            // кнопки справа налево: «Обзор…», «Отмена», «ОК» (как в «Выполнить»)
            let bw = px(96.0);
            let (bt, bb) = (y + h - px(20.0) - px(34.0), y + h - px(20.0));
            lay.run_browse = R::new(x + w - px(24.0) - bw, bt, x + w - px(24.0), bb);
            lay.run_cancel = R::new(lay.run_browse.l - px(8.0) - bw, bt, lay.run_browse.l - px(8.0), bb);
            lay.run_ok = R::new(lay.run_cancel.l - px(8.0) - bw, bt, lay.run_cancel.l - px(8.0), bb);
        }
        lay
    }

    pub(super) fn scroll_area_h(&self, ui: &Ui, lay: &Lay) -> f64 {
        match ui.page {
            Page::Performance => lay.perf_main.h() as f64,
            _ if ui.has_table() => lay.rows_area.h() as f64,
            _ => lay.body.h() as f64,
        }
    }

    pub(super) fn content_height(&self, g: &G, ui: &Ui, lay: &Lay, d: &Data) -> f64 {
        match ui.page {
            Page::Performance => lay.perf_content_h,
            Page::Insights => {
                d.hints().iter().map(|h| (hint_h(g, h, lay.body.w()) + g.px(6.0)) as f64).sum::<f64>()
            }
            _ => ui.rows.len() as f64 * g.px(ROW_H) as f64,
        }
    }

    // ================= рисование =================
    pub fn paint(&self, hwnd: HWND) {
        let (Ok(d), Ok(mut ui)) = (self.data.try_borrow(), self.ui.try_borrow_mut()) else {
            // the state is in use further up the stack: left invalid, the window would get WM_PAINT again at once, in a loop
            unsafe {
                ValidateRect(hwnd, null());
                SetTimer(hwnd, REPAINT_TIMER, 15, None);
            }
            return;
        };
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let (w, h) = (rc.right, rc.bottom);
            if w > 0 && h > 0 {
                let mem = winapi::um::wingdi::CreateCompatibleDC(hdc);
                let bmp = winapi::um::wingdi::CreateCompatibleBitmap(hdc, w, h);
                let old = winapi::um::wingdi::SelectObject(mem, bmp as *mut _);
                let g = G { dc: mem, seen: hdc, s: self.scale, th: ui.th, fonts: &self.fonts };
                let lay = self.compute_layout(&g, &ui, &d, w, h);
                // прокрутка не должна выходить за содержимое
                let area_h = self.scroll_area_h(&ui, &lay);
                let max_scroll = (self.content_height(&g, &ui, &lay, &d) - area_h).max(0.0);
                ui.scroll = ui.scroll.clamp(0.0, max_scroll);
                ui.lay = Some(lay);
                // the wheel and the refresh move rows under a pointer that stands still
                if ui.hover_list && ui.drag.is_none() && ui.col_drag.is_none() && ui.head_drag.is_none() {
                    ui.hit = self.hit_test(&ui, ui.mouse.0, ui.mouse.1);
                }
                let ui = &*ui;
                let Some(lay) = &ui.lay else { unreachable!() };
                g.fill(R::new(ps.rcPaint.left, ps.rcPaint.top, ps.rcPaint.right, ps.rcPaint.bottom), ui.th.bg);
                match ui.page {
                    Page::Performance => self.draw_performance(&g, ui, &d, lay),
                    Page::Insights => self.draw_insights(&g, ui, &d, lay),
                    Page::Settings => self.draw_settings(&g, ui, &d, lay),
                    _ => self.draw_table(&g, ui, &d, lay),
                }
                self.draw_band(&g, ui, &d, lay);
                self.draw_nav(&g, ui, lay);
                self.draw_run_dialog(&g, ui, lay);
                self.draw_overlay(&g, ui, lay.client);
                self.keep_looks(&g, ui, &d);
                winapi::um::wingdi::BitBlt(hdc, 0, 0, w, h, mem, 0, 0, winapi::um::wingdi::SRCCOPY);
                winapi::um::wingdi::SelectObject(mem, old);
                winapi::um::wingdi::DeleteObject(bmp as *mut _);
                winapi::um::wingdi::DeleteDC(mem);
                if let Some(path) = layout_log_path() {
                    // только для автотестов: где лежат кнопки, шапка и первая строка (физические пиксели клиентской области)
                    let mut t = format!("scale={}\nrow0={:?}\nheader={:?}\n", self.scale, (lay.rows_area.l, lay.rows_area.t, lay.rows_area.r, lay.rows_area.b), (lay.header.l, lay.header.t, lay.header.r, lay.header.b));
                    for (r, b, _, _) in &lay.buttons {
                        t += &format!("{:?}={},{},{},{}\n", b, r.l, r.t, r.r, r.b);
                    }
                    for (i, r) in lay.nav_items.iter().enumerate() {
                        t += &format!("nav{i}={},{},{},{}\n", r.l, r.t, r.r, r.b);
                    }
                    t += &format!("cols={:?}\n", lay.col_x);
                    t += &format!("run={},{},{},{}\nrunok={},{},{},{}\n", lay.run_panel.l, lay.run_panel.t, lay.run_panel.r, lay.run_panel.b, lay.run_ok.l, lay.run_ok.t, lay.run_ok.r, lay.run_ok.b);
                    if ui.page == Page::Performance {
                        t += &format!(
                            "perf_main={},{},{},{}\nperf_vbar={},{},{},{}\nperf_content_h={:.0}\nperf_scroll={:.0}\nperf_max_scroll={:.0}\nperf_last_bottom={}\n",
                            lay.perf_main.l, lay.perf_main.t, lay.perf_main.r, lay.perf_main.b,
                            lay.vbar.l, lay.vbar.t, lay.vbar.r, lay.vbar.b,
                            lay.perf_content_h, ui.scroll, max_scroll, lay.perf_last_bottom
                        );
                    }
                    let _ = std::fs::write(path, t);
                }
            }
            EndPaint(hwnd, &ps);
        }
        drop(ui);
        self.place_search();
        self.place_run_input();
    }

    /// Ставит поле поиска в шапку (оно настоящее, а рамка вокруг нарисована).
    pub fn place_search(&self) {
        let ui = self.ui.borrow();
        let Some(lay) = &ui.lay else { return };
        let show = ui.page_has_search() && !ui.run; // окно «Запустить новую задачу» убирает поиск
        let s = self.scale;
        let r = lay.search;
        if self.search_rect.get() != r || self.search.visible() != show {
            self.search_rect.set(r);
            let lg = |v: i32| (v as f64 / s).round() as i32;
            if let Some(h) = self.search.handle.hwnd() {
                sys::place(h, s, (lg(r.l) + 34, lg(r.t) + 7), ((lg(r.w()) - 46).max(40), 18));
            }
            self.search.set_visible(show);
        }
        if self.search_cue.get() != lay.search_cue {
            self.search_cue.set(lay.search_cue);
            self.search.set_placeholder_text(Some(lay.search_cue));
        }
    }

    pub fn empty_field(&self, edit: HWND, cue: &str) -> Option<isize> {
        let th = self.ui.try_borrow().ok()?.th;
        paint_cue(edit, cue, self.fonts.get(Font::Ui), th.panel, th.dim).then_some(0)
    }

    pub fn invalidate(&self) {
        if let Some(h) = self.win.handle.hwnd() {
            unsafe { InvalidateRect(h, null(), 0) };
        }
    }

    // ================= окно «Запустить новую задачу» =================

}

#[cfg(test)]
mod tests {
    use super::{NAME_MIN, fit_buttons, fit_columns};

    #[test]
    fn columns_fill_the_table_and_none_is_cut() {
        let fit = |cols: &[(f64, bool)], room| {
            let mut c = cols.to_vec();
            fit_columns(&mut c, room);
            c.iter().map(|c| c.0).collect::<Vec<_>>()
        };
        let plain = [(200.0, false), (100.0, false), (80.0, false)];
        assert_eq!(fit(&plain, 600.0), [420.0, 100.0, 80.0], "the name takes the rest");
        assert_eq!(fit(&plain, 330.0), [150.0, 100.0, 80.0]);
        assert_eq!(fit(&plain, 329.0), [229.0, 100.0], "the last one gives way whole");
        assert_eq!(fit(&[(200.0, false), (70.0, false), (0.0, false)], 600.0), [200.0, 70.0, 330.0]);
        assert_eq!(fit(&[(260.0, true), (100.0, false)], 600.0), [260.0, 100.0], "as the user left it");
        assert_eq!(fit(&[(900.0, true), (100.0, false)], 600.0), [500.0, 100.0]);
        for room in 260..1200 {
            let w = fit(&[(200.0, false), (104.0, false), (78.0, false), (0.0, false), (90.0, false)], room as f64);
            assert!((w.iter().sum::<f64>() - room as f64).abs() < 0.01 && w[0] >= NAME_MIN, "{room}: {w:?}");
        }
        assert!(fit(&[], 100.0).is_empty());
    }

    #[test]
    fn labels_go_from_the_left_until_the_buttons_fit() {
        let fit = |room| {
            let mut w = [200, 130, 190, 36];
            fit_buttons(&mut w, 36, room);
            w
        };
        assert_eq!(fit(556), [200, 130, 190, 36], "all fit");
        assert_eq!(fit(555), [36, 130, 190, 36]);
        assert_eq!(fit(300), [36, 36, 190, 36]);
        assert_eq!(fit(0), [36; 4], "never narrower than the icons");
    }
}
