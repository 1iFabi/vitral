use crate::{app::*, data::*, ui::*};
use super::{SettingId, setting_on, setting_text};

impl App {
    pub fn draw_insights(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        let mut y = lay.body.t - ui.scroll as i32;
        g.clip(lay.body);
        for h in d.hints() {
            let r = R::new(lay.body.l, y, lay.body.r, y + hint_h(g, &h, lay.body.w()));
            g.round(r, g.px(14.0), th.card);
            g.glyph(R::new(r.l + g.px(14.0), r.t + g.px(13.0), r.l + g.px(34.0), r.t + g.px(33.0)), '\u{E945}', th.accent, false);
            g.text_wrapped(R::new(r.l + g.px(46.0), r.t + g.px(14.0), r.r - g.px(18.0), r.b), &h, Font::Ui, th.text);
            y = r.b + g.px(6.0);
        }
        g.unclip();
    }

    // ---------------- «Параметры» ----------------
    pub fn draw_settings(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        g.clip(lay.body);
        for (i, (r, id)) in lay.setting_cards.iter().enumerate() {
            g.round(*r, g.px(14.0), if ui.hit == Hit::Setting(i) { th.hover } else { th.card });
            let (title, desc) = setting_text(*id);
            let on = setting_on(*id, d);
            let enabled = !(*id == SettingId::Etw && !d.is_admin);
            let room = r.r - g.px(if enabled { 76.0 } else { 230.0 });
            g.text(R::new(r.l + g.px(16.0), r.t + g.px(10.0), room, r.t + g.px(32.0)), title, Font::Semibold, th.text);
            g.text(R::new(r.l + g.px(16.0), r.t + g.px(32.0), room, r.b - g.px(10.0)), &desc, Font::Small, th.dim);
            let mid = (r.t + r.b) / 2;
            let t = R::new(r.r - g.px(16.0 + 42.0), mid - g.px(12.0), r.r - g.px(16.0), mid + g.px(12.0));
            let back = if on { th.accent } else { th.track };
            g.round(t, g.px(12.0), if enabled { back } else { back.lerp(th.card, 0.5) });
            let (kn, cx) = (g.px(8.5), if on { t.r - g.px(12.0) } else { t.l + g.px(12.0) });
            g.round(R::new(cx - kn, mid - kn, cx + kn, mid + kn), kn, if on { th.on_accent } else { th.dim });
            if !enabled {
                g.text_right(R::new(room, r.t, t.l - g.px(10.0), r.b), t!("нужен администратор", "administrator needed", ar: "يلزم المسؤول", ja: "管理者権限が必要です", pt: "requer administrador", zh: "需要管理员权限", es: "se necesita administrador", de: "Administrator erforderlich", fr: "droits d’administrateur requis", tr: "yönetici izni gerekiyor", tw: "需要系統管理員權限", uk: "потрібен адміністратор", pl: "wymagany administrator"), Font::Small, th.faint);
            }
        }
        g.unclip();
    }

    // ---------------- «Производительность» ----------------

    pub fn draw_run_dialog(&self, g: &G, ui: &Ui, lay: &Lay) {
        if !ui.run {
            return;
        }
        let th = g.th;
        let p = lay.run_panel;
        // затемняем рабочую область: окно читается как модальное
        g.veil(lay.client, if th.dark { 120 } else { 60 });
        g.round(p, g.px(20.0), th.bg);
        g.text(R::new(p.l + g.px(24.0), p.t + g.px(18.0), p.r - g.px(24.0), p.t + g.px(48.0)), t!("Запустить новую задачу", "Run new task", ar: "تشغيل مهمة جديدة", ja: "新しいタスクの実行", pt: "Executar nova tarefa", zh: "运行新任务", es: "Ejecutar nueva tarea", de: "Neuen Task ausführen", fr: "Exécuter une nouvelle tâche", tr: "Yeni görev çalıştır", tw: "執行新工作", uk: "Запустити нове завдання", pl: "Uruchom nowe zadanie"), Font::Big, th.text);
        g.text_right(lay.run_label, t!("Открыть:", "Open:", ar: "فتح:", ja: "開く:", pt: "Abrir:", zh: "打开:", es: "Abrir:", tw: "開啟：", uk: "Відкрити:", fr: "Ouvrir :", de: "Öffnen:", tr: "Aç:", pl: "Otwórz:"), Font::Ui, th.text);
        // рамка поля ввода: сам контрол лежит поверх неё (place_run_input)
        g.round(lay.run_input, g.px(12.0), th.panel);
        let hint = R::new(lay.run_input.l, lay.run_input.b + g.px(6.0), p.r - g.px(24.0), lay.run_input.b + g.px(28.0));
        g.text(hint, t!("Имя программы, папки, документа или веб-адреса", "A program, folder, document or web address", ar: "برنامج أو مجلد أو مستند أو عنوان ويب", ja: "プログラム、フォルダー、ドキュメント、または Web アドレス", pt: "Um programa, pasta, documento ou endereço web", zh: "程序、文件夹、文档或网址", es: "Un programa, carpeta, documento o dirección web", tw: "程式、資料夾、檔案或網址", uk: "Ім'я програми, теки, документа або вебадреси", fr: "Un programme, un dossier, un document ou une adresse web", de: "Ein Programm, Ordner, Dokument oder eine Webadresse", tr: "Program, klasör, belge veya web adresi", pl: "Program, folder, dokument lub adres internetowy"), Font::Small, th.dim);
        let buttons = [
            (lay.run_ok, t!("ОК", "OK", ar: "موافق", ja: "OK", pt: "OK", zh: "确定", es: "Aceptar", tw: "確定", uk: "ОК", de: "In Ordnung", pl: "OK"), Hit::RunOk, true),
            (lay.run_cancel, t!("Отмена", "Cancel", ar: "إلغاء", ja: "キャンセル", pt: "Cancelar", zh: "取消", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", uk: "Скасувати", pl: "Anuluj"), Hit::RunCancel, false),
            (lay.run_browse, t!("Обзор…", "Browse…", ar: "استعراض…", ja: "参照…", pt: "Procurar…", zh: "浏览…", es: "Examinar…", tw: "瀏覽…", uk: "Огляд…", fr: "Parcourir…", de: "Durchsuchen…", tr: "Gözat…", pl: "Przeglądaj…"), Hit::RunBrowse, false),
        ];
        for (r, label, hit, primary) in buttons {
            let hov = ui.hit == hit;
            let back = if primary { th.accent } else { th.track };
            g.round(r, g.px(12.0), if hov { back.lerp(if primary { th.text } else { th.accent }, 0.18) } else { back });
            g.text_center(r, label, Font::Semibold, if primary { th.on_accent } else { th.text });
        }
    }

    pub fn draw_overlay(&self, g: &G, ui: &Ui, client: R) {
        let th = g.th;
        if let Some((text, (mx, my))) = &ui.tip {
            let w = (g.text_w(text, Font::Small) + g.px(26.0)).min(g.px(430.0));
            let h = g.wrap_h(text, Font::Small, w - g.px(24.0)) + g.px(20.0);
            let mut x = mx + g.px(14.0);
            let mut y = my + g.px(20.0);
            if x + w > client.r {
                x = client.r - w - g.px(6.0);
            }
            if y + h > client.b {
                y = my - h - g.px(8.0);
            }
            let r = R::new(x, y, x + w, y + h);
            g.round(r, g.px(10.0), th.label.0);
            g.text_wrapped(R::new(r.l + g.px(12.0), r.t + g.px(8.0), r.r - g.px(12.0), r.b - g.px(8.0)), text, Font::Small, th.label.1);
        }
        if let Some((msg, _)) = &ui.toast {
            let tw = g.text_w(msg, Font::Ui).min(client.w() - g.px(160.0)) + g.px(40.0);
            // in the middle of the page, not of the window
            let lay_mid = ui.lay.as_ref().map_or(0, |l| l.nav.w() / 2);
            let r = R::new(client.l + (client.w() - tw) / 2 + lay_mid, client.b - g.px(62.0), client.l + (client.w() + tw) / 2 + lay_mid, client.b - g.px(24.0));
            g.round(r, g.px(14.0), th.label.0);
            g.text_center(r.inset(g.px(8.0)), msg, Font::Ui, th.label.1);
        }
    }
}

