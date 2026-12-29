use crate::{app::*, data::*, model::*, ui::*};
use super::{NAV_W, ROW_H, agg_text, draw_vbar};

fn has_icon(page: Page, row: &Row) -> bool {
    matches!(page, Page::Processes | Page::Details | Page::Startup) || (page == Page::Users && row.depth > 0)
}

/// Where the text of the first column starts, from the left edge of its cell: after the arrow of a group and the icon.
pub fn name_x(g: &G, page: Page, row: &Row) -> i32 {
    let arrow = if matches!(page, Page::Processes | Page::Users) { g.px(18.0) } else { 0 };
    let icon = if has_icon(page, row) { g.px(18.0) + g.px(10.0) } else { 0 };
    g.px(12.0) + row.depth as i32 * g.px(22.0) + arrow + icon
}

impl App {
    // ---------------- боковая панель ----------------
    pub fn draw_nav(&self, g: &G, ui: &Ui, lay: &Lay) {
        let th = g.th;
        if !g.shown(lay.nav) {
            return;
        }
        g.fill(lay.nav, th.bg);
        g.vline(lay.nav.r, g.px(16.0), lay.nav.b - g.px(16.0), th.border);
        let open = lay.nav.w() > g.px(NAV_W);
        // the same sign Vitral's search has for it
        let (l, t) = (if open { g.px(22.0) } else { (lay.nav.w() - g.px(20.0)) / 2 }, g.px(27.0));
        g.glyph(R::new(l, t, l + g.px(20.0), t + g.px(20.0)), '\u{EC4A}', th.accent, false);
        if open {
            g.text(R::new(l + g.px(31.0), g.px(20.0), lay.nav.r - g.px(12.0), g.px(54.0)), t!("Задачи", "Tasks", es: "Tareas"), Font::Semibold, th.text);
        }
        for (i, r) in lay.nav_items.iter().enumerate() {
            let (page, icon, label) = NAV[i];
            let sel = page == ui.page;
            if let Some(name) = group_title(i) {
                if open {
                    g.text(R::new(r.l + g.px(11.0), r.t - g.px(24.0), r.r, r.t - g.px(4.0)), name, Font::Group, th.faint);
                } else {
                    g.hline(r.l + g.px(6.0), r.r - g.px(6.0), r.t - g.px(8.0), th.border);
                }
            }
            if sel {
                g.ring(*r, g.px(12.0), th.accent);
            } else if ui.hit == Hit::Nav(i) {
                g.round(*r, g.px(12.0), th.hover);
            }
            let ir = if open { R::new(r.l + g.px(10.0), r.t, r.l + g.px(28.0), r.b) } else { *r };
            g.glyph(ir, icon, if sel { th.accent } else { th.dim }, false);
            if open {
                g.text(R::new(r.l + g.px(40.0), r.t, r.r - g.px(8.0), r.b), label, if sel { Font::Semibold } else { Font::Ui }, th.text);
            }
        }
    }

    // ---------------- шапка страницы ----------------
    pub fn draw_band(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        if !g.shown(lay.band) {
            return;
        }
        g.fill(lay.band, th.bg);
        g.text(lay.title, page_title(ui.page), Font::Title, th.text);
        let whole = self.win.handle.hwnd().is_some_and(|h| unsafe { winapi::um::winuser::IsZoomed(h) != 0 });
        for (i, (r, icon)) in lay.caption.iter().zip(['\u{E921}', if whole { '\u{E923}' } else { '\u{E922}' }, '\u{E711}']).enumerate() {
            let hov = ui.hit == Hit::Caption(i);
            if hov {
                g.round(r.inset(g.px(1.0)), g.px(10.0), if i == 2 { th.bad } else { th.track });
            }
            g.glyph(*r, icon, if hov && i == 2 { th.bg } else if hov { th.text } else { th.dim }, true);
        }
        if ui.page_has_search() {
            g.round(lay.search, g.px(12.0), th.panel);
            g.glyph(R::new(lay.search.l + g.px(8.0), lay.search.t, lay.search.l + g.px(32.0), lay.search.b), '\u{E721}', th.dim, true);
        }
        for (r, btn, label, glyph) in &lay.buttons {
            let enabled = self.btn_enabled(ui, d, *btn);
            let hov = enabled && ui.hit == Hit::Button(*btn);
            // the one that does what the page is for
            let main = enabled && matches!(btn, Btn::EndTask | Btn::Restart);
            let back = if main { th.accent } else if enabled { th.track } else { th.track.lerp(th.bg, 0.6) };
            g.round(*r, g.px(12.0), if hov { back.lerp(if main { th.text } else { th.accent }, 0.18) } else { back });
            let c = if main { th.on_accent } else if enabled { th.text } else { th.faint };
            if r.w() > g.px(ICON_BTN_W) {
                g.glyph(R::new(r.l + g.px(12.0), r.t, r.l + g.px(32.0), r.b), *glyph, c, true);
                g.text(R::new(r.l + g.px(36.0), r.t, r.r - g.px(8.0), r.b), label, Font::Semibold, c);
            } else {
                g.glyph(*r, *glyph, c, true);
            }
        }
    }

    // ---------------- таблица ----------------
    pub fn draw_table(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        let page = ui.page;
        let cols = columns(page);
        let xs = &lay.col_x;
        let area = lay.rows_area;

        g.round(lay.card, g.px(16.0), th.card);
        // шапка
        let sort = ui.sort_of(page);
        let tall = page == Page::Processes;
        for (i, &n) in lay.cols.iter().enumerate() {
            let c = &cols[n];
            let cell = R::new(xs[i], lay.header.t, xs[i + 1], lay.header.b);
            if !g.shown(cell) {
                continue;
            }
            let sorted = sort.0 == n;
            let tc = if ui.hit == Hit::Header(i) { th.text } else if sorted { th.accent } else { th.dim };
            let inner = R::new(cell.l + g.px(if i == 0 { 12.0 } else { 8.0 }), if tall { cell.b - g.px(28.0) } else { cell.t }, cell.r - g.px(8.0), if tall { cell.b - g.px(6.0) } else { cell.b });
            if let Some(m) = c.metric.filter(|_| tall) {
                g.text_right(R::new(inner.l, cell.t + g.px(10.0), inner.r, cell.t + g.px(33.0)), &agg_text(d, m), Font::Big, th.text);
            }
            // the arrow stands by the name, on its free side
            let mark = if sorted { g.px(15.0) } else { 0 };
            let w = g.text_w(c.title, Font::Small).min(inner.w() - mark);
            let arrow = if c.align == Align::Right {
                g.text_right(inner, c.title, Font::Small, tc);
                inner.r - w - mark
            } else {
                g.text(R::new(inner.l, inner.t, inner.r - mark, inner.b), c.title, Font::Small, tc);
                inner.l + w + g.px(3.0)
            };
            if sorted {
                g.glyph(R::new(arrow, inner.t, arrow + g.px(12.0), inner.b), if sort.1 { '\u{E70D}' } else { '\u{E70E}' }, tc, true);
            }
        }
        g.hline(lay.header.l + g.px(8.0), lay.header.r - g.px(8.0), lay.header.b - 1, th.border);
        // граница, под которой курсор (или которую тянут): тонкая линия акцентом
        if let Hit::ColResize(i) = ui.hit {
            if i < lay.col_x.len() {
                g.vline(lay.col_x[i] - 1, lay.header.t + g.px(10.0), lay.header.b - g.px(8.0), th.accent);
            }
        }
        // where the dragged column would land
        if let Some(x) = self.drop_line(ui, lay) {
            g.fill(R::new(x - g.px(2.0), lay.header.t + g.px(10.0), x + g.px(1.0), lay.header.b - g.px(8.0)), th.accent);
        }

        // строки
        let row_h = g.px(ROW_H);
        g.clip(area);
        for i in looks::rows_shown(ui, area, row_h) {
            let (row, y) = (&ui.rows[i], area.t + i as i32 * row_h - ui.scroll as i32);
            if !g.shown(R::new(area.l, y, area.r, y + row_h)) {
                continue;
            }
            if row.header {
                // a section heading: the name over the whole row, no cells
                g.text(R::new(xs[0] + g.px(12.0), y + g.px(6.0), area.r, y + row_h), row.cells.first().map_or("", String::as_str), Font::Group, th.faint);
                continue;
            }
            let selected = ui.sel.as_deref() == Some(row.key.as_str());
            let hovered = matches!(ui.hit, Hit::Row(j) | Hit::Chevron(j) if j == i);
            let base = if selected { th.raised } else if hovered { th.hover } else { th.card };
            if selected || hovered {
                g.round(R::new(area.l, y + 1, xs[lay.cols.len()].min(area.r), y + row_h - 1), g.px(10.0), base);
            }
            for (i, &ci) in lay.cols.iter().enumerate() {
                let c = &cols[ci];
                let cell = R::new(xs[i], y, xs[i + 1], y + row_h);
                if !g.shown(cell) {
                    continue;
                }
                let mut tc = th.text;
                if let Some(Some((v, scale))) = row.heat.get(ci) {
                    let h = heat(&th, *v, *scale);
                    let back = if selected || hovered { base.lerp(h, 0.7) } else { h };
                    // a tint only where something is going on
                    if *v >= 0.05 {
                        g.round(R::new(cell.l + g.px(3.0), y + g.px(4.0), cell.r - g.px(3.0), y + row_h - g.px(4.0)), g.px(8.0), back);
                    } else {
                        tc = th.faint;
                    }
                }
                let text = row.cells.get(ci).map(String::as_str).unwrap_or("");
                let inner = R::new(cell.l + g.px(8.0), cell.t, cell.r - g.px(8.0), cell.b);
                if ci == 0 {
                    let mut x = cell.l + g.px(12.0) + row.depth as i32 * g.px(22.0);
                    if matches!(page, Page::Processes | Page::Users) {
                        if row.expandable {
                            g.glyph(R::new(x - g.px(4.0), y, x + g.px(14.0), y + row_h), if row.expanded { '\u{E70D}' } else { '\u{E76C}' }, th.dim, true);
                        }
                        x += g.px(18.0);
                    }
                    if has_icon(page, row) {
                        let sz = g.px(18.0);
                        let ico = row.icon_path.as_deref().and_then(|p| d.res.get(p)).map_or(0, |r| r.icon);
                        g.icon(if ico != 0 { ico } else { d.res.generic_icon }, x, y + (row_h - sz) / 2, sz);
                    }
                    g.text(R::new(cell.l + name_x(g, page, row), y, inner.r, y + row_h), text, Font::Ui, th.text);
                } else if page == Page::Processes && ci == cols.len() - 1 && row.sev > 0 {
                    let col = match row.sev {
                        3 => th.bad,
                        2 => th.warn,
                        _ => th.dim,
                    };
                    g.text(inner, text, Font::Ui, col.readable_on(base, th.text));
                } else if c.align == Align::Right {
                    g.text_right(inner, text, Font::Ui, tc);
                } else {
                    g.text(inner, text, Font::Ui, tc);
                }
            }
        }
        g.unclip();

        if ui.rows.is_empty() {
            let ticks = if page == Page::Startup { u32::from(d.startup.is_some()) } else { d.ticks }; // it has a reading of its own
            let msg = empty_table_msg(page, ticks, &ui.search);
            let mid = (area.t + area.b) / 2;
            let icon = NAV.iter().find(|n| n.0 == page).map_or(' ', |n| n.1);
            g.glyph(R::new(area.l, mid - g.px(32.0), area.r, mid - g.px(8.0)), icon, th.faint, false);
            g.text_center(R::new(area.l, mid - g.px(4.0), area.r, mid + g.px(20.0)), msg, Font::Ui, th.dim);
        }

        // полоса прокрутки
        draw_vbar(g, lay.vbar, ui.rows.len() as f64 * row_h as f64, ui.scroll, ui.drag.is_some() || ui.hit == Hit::VBar);
    }

    // ---------------- «Что тормозит» ----------------
}

fn empty_table_msg(page: Page, ticks: u32, search: &str) -> &'static str {
    if !search.is_empty() {
        t!("Ничего не найдено", "Nothing found", ja: "見つかりません", pt: "Nada encontrado", zh: "未找到任何内容", es: "No se encontró nada", de: "Nichts gefunden", fr: "Aucun résultat", tr: "Bir şey bulunamadı", tw: "找不到任何項目", ko: "검색 결과가 없습니다", uk: "Нічого не знайдено", ar: "لم يتم العثور على شيء", pl: "Nic nie znaleziono")
    } else if ticks == 0 && matches!(page, Page::Processes | Page::Users | Page::Details | Page::Services | Page::Startup) {
        t!("Загрузка…", "Loading…", ja: "読み込み中…", pt: "Carregando…", zh: "加载中…", cs: "Načítání…", es: "Cargando…", de: "Wird geladen…", fr: "Chargement…", tr: "Yükleniyor…", tw: "載入中…", ko: "불러오는 중…", uk: "Завантаження…", ar: "جارٍ التحميل…", pl: "Ładowanie…")
    } else if page == Page::Rules {
        t!("Правил пока нет: их создают правой кнопкой на процессе", "No rules yet: right-click a process to make one", es: "Aún no hay reglas: se crean con clic derecho en un proceso")
    } else if page == Page::History {
        t!("Пока пусто: здесь появится запись за каждую минуту работы окна", "Nothing yet: a line is added for every minute this window is open", es: "Aún no hay nada: se anota una línea por cada minuto con esta ventana abierta")
    } else {
        t!("Нет данных", "No data", ar: "لا توجد بيانات", ja: "データなし", pt: "Sem dados", zh: "无数据", es: "Sin datos", de: "Keine Daten", fr: "Aucune donnée", tr: "Veri yok", tw: "無資料", uk: "Немає даних", pl: "Brak danych")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_table_msg_shows_loading_only_before_first_tick_on_live_pages() {
        for page in [Page::Processes, Page::Users, Page::Details, Page::Services, Page::Startup] {
            assert_eq!(empty_table_msg(page, 0, ""), "Загрузка…");
            assert_eq!(empty_table_msg(page, 1, ""), "Нет данных");
            assert_eq!(empty_table_msg(page, 0, "abc"), "Ничего не найдено");
            assert_eq!(empty_table_msg(page, 1, "abc"), "Ничего не найдено");
        }
        for page in [Page::History, Page::Rules] {
            assert!(empty_table_msg(page, 0, "").chars().count() > 30, "says how to fill it");
            assert_eq!(empty_table_msg(page, 1, ""), empty_table_msg(page, 0, ""));
            assert_eq!(empty_table_msg(page, 0, "abc"), "Ничего не найдено");
        }
    }

    #[test]
    fn initial_frame_before_first_tick_builds_every_page_safely() {
        let d = Data::new(crate::store::Settings::default());
        assert_eq!(d.ticks, 0);
        let expanded = std::collections::HashSet::new();
        for page in [Page::Processes, Page::Users, Page::Details, Page::Services] {
            let ctx = BuildCtx { page, search: "", expanded: &expanded, sort: default_sort(page) };
            assert!(build_rows(&d, &ctx).is_empty(), "{page:?}");
        }
        for page in [Page::Startup, Page::History, Page::Rules] {
            let ctx = BuildCtx { page, search: "", expanded: &expanded, sort: default_sort(page) };
            let _ = build_rows(&d, &ctx);
        }
        let items = crate::draw::perf_items(&d);
        assert!(items.len() >= 2);
        assert!(!d.hints().is_empty());
    }
}
