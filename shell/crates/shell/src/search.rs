//! What typing in Start finds.
use crate::state::*;
use crate::ui::g;
use vitral_core::i18n::tr;
use vitral_core::removal::Remove;
use vitral_core::{calc, quickadd, search};

/// Pages of Windows settings people look for, with words they might type in any of our languages.
const PAGES: &[(&str, &str, char, &str)] = &[
    ("Display", "ms-settings:display", g::SCREEN, "monitor resolucion brillo escala hz frecuencia resolution brightness scale luminosite"),
    ("Graphics", "ms-settings:display-advancedgraphics", g::SCREEN, "gpu tarjeta video rendimiento performance carte"),
    ("Night light", "ms-settings:nightlight", g::NIGHT, "luz azul calida blue bleue"),
    ("Sound", "ms-settings:sound", g::SPEAKER, "audio altavoces parlantes audifonos microfono volumen salida entrada speakers headphones microphone volume output input casque"),
    ("Volume mixer", "ms-settings:apps-volume", g::SPEAKER, "audio sonido aplicaciones sound apps son"),
    ("Notifications", "ms-settings:notifications", g::BELL, "avisos alertas molestar alerts disturb deranger"),
    ("Power and sleep", "ms-settings:powersleep", g::POWER, "energia suspender apagar pantalla battery bateria screen energie batterie"),
    ("Storage", "ms-settings:storagesense", g::DISK, "disco espacio liberar limpiar temporales almacenamiento disk space free clean temporary disque espace nettoyer"),
    ("Multitasking", "ms-settings:multitasking", g::WINDOW, "ventanas acoplar escritorios windows snap desktops fenetres"),
    ("Clipboard history", "ms-settings:clipboard", g::STASH, "copiar pegar portapapeles copy paste copier coller"),
    ("Remote desktop", "ms-settings:remotedesktop", g::SCREEN, "rdp conectar connect connexion"),
    ("Recovery", "ms-settings:recovery", g::RESTART, "restablecer formatear fabrica reset format factory reinitialiser usine"),
    ("Activation", "ms-settings:activation", g::KEY, "licencia clave producto license key product licence cle"),
    ("Troubleshoot", "ms-settings:troubleshoot", g::TOOLS, "solucionar problemas reparar arreglar fix problems repair reparer problemes"),
    ("About this PC", "ms-settings:about", g::INFO, "nombre equipo especificaciones procesador ram version sistema name specs processor system nom processeur"),
    ("Bluetooth and devices", "ms-settings:bluetooth", g::BLUETOOTH, "dispositivos emparejar audifonos conectar devices pair headphones connect appareils"),
    ("Printers and scanners", "ms-settings:printers", g::FILE, "imprimir impresora print printer imprimer imprimante"),
    ("Mouse", "ms-settings:mousetouchpad", g::SETTINGS, "raton puntero cursor velocidad sensibilidad pointer speed sensitivity pointeur vitesse"),
    ("Touchpad", "ms-settings:devices-touchpad", g::SETTINGS, "panel tactil gestos trackpad gestures gestes"),
    ("Typing", "ms-settings:typing", g::KEYBOARD, "autocorrector ortografia sugerencias escribir spelling autocorrect suggestions orthographe"),
    ("AutoPlay", "ms-settings:autoplay", g::PLAY, "usb pendrive reproduccion automatica memory"),
    ("Network and internet", "ms-settings:network", g::NETWORK, "conexion ip datos connection data connexion donnees"),
    ("Wi-Fi", "ms-settings:network-wifi", g::WIFI[4], "wifi inalambrica red contraseña wireless network password reseau"),
    ("Ethernet", "ms-settings:network-ethernet", g::ETHERNET, "cable red ip dns network reseau"),
    ("VPN", "ms-settings:network-vpn", g::NETWORK, "red privada virtual private network reseau prive"),
    ("Proxy", "ms-settings:network-proxy", g::NETWORK, "servidor red server network serveur"),
    ("Mobile hotspot", "ms-settings:network-mobilehotspot", g::NETWORK, "compartir internet zona cobertura share partager"),
    ("Airplane mode", "ms-settings:network-airplanemode", g::OFFLINE, "vuelo flight"),
    ("Wallpaper", "ms-settings:personalization-background", g::PICTURE, "fondo pantalla escritorio imagen background desktop picture fond ecran bureau"),
    ("Colours", "ms-settings:personalization-colors", g::BRUSH, "tema oscuro claro modo colors dark light mode theme sombre clair"),
    ("Themes", "ms-settings:themes", g::BRUSH, "personalizar iconos escritorio personalize desktop icons personnaliser"),
    ("Lock screen", "ms-settings:lockscreen", g::LOCK, "bloqueo protector screensaver verrouillage"),
    ("Fonts", "ms-settings:fonts", g::TEXT, "letras tipografia instalar fuente typeface install font police"),
    ("Start menu", "ms-settings:personalization-start", g::APPS, "inicio recomendaciones recommendations demarrer"),
    ("Taskbar", "ms-settings:taskbar", g::APPS, "widgets iconos bandeja icons tray"),
    ("Installed apps", "ms-settings:appsfeatures", g::APPS, "desinstalar uninstall agregar quitar eliminar borrar programas aplicaciones caracteristicas add remove delete programs apps features desinstaller supprimer programmes"),
    ("Default apps", "ms-settings:defaultapps", g::APPS, "navegador predeterminado abrir programas browser open programs navigateur defaut"),
    ("Startup apps", "ms-settings:startupapps", g::APPS, "arranque autoarranque iniciar encender programas autostart boot programs demarrage"),
    ("Optional features", "ms-settings:optionalfeatures", g::APPS, "caracteristicas componentes agregar components add composants"),
    ("Accounts", "ms-settings:yourinfo", g::PERSON, "usuario perfil foto user profile picture utilisateur compte"),
    ("Sign-in options", "ms-settings:signinoptions", g::KEY, "contraseña clave pin huella hello cara password fingerprint face mot passe empreinte"),
    ("Other users", "ms-settings:otherusers", g::PERSON, "agregar cuenta usuario familia add account user family ajouter compte famille"),
    ("Backup", "ms-settings:backup", g::STASH, "respaldo copia seguridad onedrive sauvegarde"),
    ("Date and time", "ms-settings:dateandtime", g::CLOCK, "reloj zona horaria clock timezone zone horloge"),
    ("Language and region", "ms-settings:regionlanguage", g::GLOBE, "idioma pais formato teclado country format keyboard langue pays clavier"),
    ("Game mode", "ms-settings:gaming-gamemode", g::BOLT, "juegos rendimiento games performance jeux"),
    ("Game Bar", "ms-settings:gaming-gamebar", g::BOLT, "xbox juegos grabar games record jeux"),
    ("Accessibility", "ms-settings:easeofaccess", g::ACCESS, "discapacidad ayuda accesibilidad disability disabilities handicap"),
    ("Text size", "ms-settings:easeofaccess-display", g::TEXT, "letra grande agrandar tamaño bigger larger font agrandir taille"),
    ("Magnifier", "ms-settings:easeofaccess-magnifier", g::SEARCH, "lupa zoom ampliar enlarge agrandir"),
    ("Contrast themes", "ms-settings:easeofaccess-highcontrast", g::ACCESS, "alto contraste high eleve"),
    ("Keyboard", "ms-settings:easeofaccess-keyboard", g::KEYBOARD, "teclas especiales sticky keys touches"),
    ("Privacy and security", "ms-settings:privacy", g::SHIELD, "permisos permissions autorisations"),
    ("Camera", "ms-settings:privacy-webcam", g::SHIELD, "webcam permisos permissions autorisations"),
    ("Microphone access", "ms-settings:privacy-microphone", g::MIC, "microfono permisos permissions autorisations"),
    ("Location", "ms-settings:privacy-location", g::SHIELD, "gps permisos permissions autorisations"),
    ("Windows Security", "windowsdefender:", g::SHIELD, "antivirus defender virus firewall cortafuegos amenazas threats pare-feu"),
    ("Windows Update", "ms-settings:windowsupdate", g::RESTART, "actualizar actualizaciones update updates mise jour"),
    ("For developers", "ms-settings:developers", g::CODE, "programador desarrollador modo developer mode developpeur"),
];

/// Tasks of the old Control Panel that Windows 11 has a page for, by how their id starts: the same in every language.
/// The others stay as they are, since their page would lack what the task is about.
const MOVED: &[(&str, &[&str])] = &[
    ("ms-settings:appsfeatures", &["040873CB", "A3C2D653", "8766D9F4", "98CCA0B9"]),
    ("ms-settings:windowsupdate-history", &["A7160DE5"]),
    ("ms-settings:storagesense", &["AACA901F"]),
    ("ms-settings:defaultapps", &["ABB4509D"]),
    ("ms-settings:startupapps", &["E4B554C8"]),
    ("ms-settings:easeofaccess", &["EE439E7E", "C3915CF9", "AD312C84", "EF462183", "7ABBE8E6"]),
    ("ms-settings:easeofaccess-keyboard", &["7B086E4E", "B3C577FA", "1A0593CC", "E5A79670", "08E0BCF8", "73C9C58C"]),
    ("ms-settings:easeofaccess-mouse", &["EE3E6FA5", "7238DF62"]),
    ("ms-settings:easeofaccess-mousepointer", &["53440D79", "265DF4DF"]),
    ("ms-settings:easeofaccess-narrator", &["B57D7134", "DB5EC38C", "D048311B"]),
    ("ms-settings:easeofaccess-magnifier", &["3D8638E3", "9C945AFD"]),
    ("ms-settings:easeofaccess-audio", &["C3F521C1"]),
    ("ms-settings:easeofaccess-highcontrast", &["3A0EF024"]),
    ("ms-settings:easeofaccess-visualeffects", &["54692DB7", "0374B07C"]),
    ("ms-settings:multitasking", &["CE4F7091"]),
    ("ms-settings:bluetooth", &["DAF32862", "D3D71B01", "0D2EC3D1", "1515BA81"]),
    ("ms-settings:printers", &["CF081448", "5DE5B491"]),
    ("ms-settings:mousetouchpad", &["4DE175B5", "7613CE69", "6AE88B06", "7EB05C8F"]),
    ("ms-settings:autoplay", &["4F9B0706", "E6243488", "6565D6E8"]),
    ("ms-settings:dateandtime", &["141D98AD", "1F7C24AC", "03ED382E", "D58D0F32"]),
    ("ms-settings:regionlanguage", &["7B083C74", "50DF4F13", "AF43E35C"]),
    ("ms-settings:fonts", &["D1AF7F5F", "96BC4455"]),
    ("ms-settings:taskbar", &["FE777427", "09BF6A57", "16C327FA", "2B6FE85A"]),
    ("ms-settings:powersleep", &["80A74F0F", "17266CB8", "E7A08F5A"]),
    ("ms-settings:cortana-windowssearch", &["D4690CFE"]),
    ("ms-settings:sound", &["37E2F32E", "96DF8B78"]),
    ("ms-settings:sound-devices", &["5D611F64"]),
    ("ms-settings:about", &["87454AD9", "9AF7F177", "B0A7A618", "231A4A2D", "1845AA13"]),
    ("ms-settings:remotedesktop", &["728047C0"]),
    ("ms-settings:otherusers", &["33C29E1D", "63A7F0F7", "392226F2", "181A6367"]),
    ("ms-settings:yourinfo", &["DED00988"]),
    ("windowsdefender:", &["1A4635EC", "F2E71049"]),
    ("ms-settings:network", &["EDB046FF", "BD256B65"]),
    ("ms-settings:network-proxy", &["B7622F10"]),
    ("ms-settings:network-vpn", &["7171F741"]),
    ("ms-settings:network-dialup", &["8E21794E", "9B802EF5"]),
    ("ms-settings:network-advancedsettings", &["5530E8CC", "9EF86966"]),
    ("ms-settings:troubleshoot", &["36FB1658", "3911D4F8", "5902614C", "B896819B", "B123B0AB", "895607E0", "955E7FFD", "87842A7E", "F025B6FD", "BEC9E135", "F3F491FD", "567F539A"]),
];
/// The page of Windows 11 that took over a task of the Control Panel.
fn moved(id: &str) -> Option<&'static str> {
    let start = id.rsplit('{').next()?.get(..8)?;
    MOVED.iter().find(|(_, ids)| ids.contains(&start)).map(|(url, _)| *url)
}

/// How well a page answers to words that are not its name. Below an app whose name starts like that.
fn meant(query: &str, words: &str) -> Option<i32> {
    let fold = |s: &str| s.chars().map(search::fold).collect::<String>();
    let words = fold(words);
    // "un", "de" and "to" say nothing.
    let asked: Vec<String> = query.split_whitespace().map(fold).filter(|w| w.chars().count() >= 3).collect();
    let all = asked.iter().all(|a| words.split_whitespace().any(|w| w.starts_with(a.as_str())));
    (all && !asked.is_empty()).then(|| asked.iter().map(|a| 700 + a.chars().count() as i32 * 4).sum())
}
/// What only removes some other program: whoever types just "uninstall" wants the list of Windows first.
fn uninstaller(name: &str) -> bool {
    let name: String = name.chars().map(search::fold).collect();
    ["uninstall", "desinstal"].iter().any(|w| name.starts_with(w))
}

fn hit(title: &str, sub: &str, icon: IconRef, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.trim().into(), sub: sub.into(), icon, act, kind, more: vec![], score }
}

pub fn app_hit(st: &State, id: &str, score: i32) -> Hit {
    let key = st.cfg.bar.icons.get(id).cloned().unwrap_or(id.into());
    let game = id.starts_with("steam:");
    let mut h = hit(&st.app_name(id), "", IconRef::App(key), if game { tr("Game") } else { tr("App") }, Act::Launch(id.into()), score);
    h.more = with_app(st, id).concat();
    h
}
/// Where the program of an app is.
pub fn place(st: &State, id: &str) -> Option<(char, &'static str, Act)> {
    let a = st.app(id);
    let act = match a {
        // A pinned program goes by its path.
        None if id.contains(":\\") => Act::Reveal(id.into()),
        Some(a) if a.target.contains(":\\") => Act::Reveal(a.target.clone()),
        Some(a) if !a.place.is_empty() => Act::Url(a.place.clone()),
        _ => return None,
    };
    Some((g::FOLDER, tr("Open file location"), act))
}
/// What else can be done with an app: to run it, to have it at hand, to be rid of it.
pub fn with_app(st: &State, id: &str) -> [Vec<(char, &'static str, Act)>; 3] {
    let mut run = vec![];
    if !id.starts_with("steam:") {
        run.push((g::SHIELD, tr("Run as administrator"), Act::Admin(id.into())));
    }
    run.extend(place(st, id));
    if let Some((family, _)) = id.split_once('!') {
        run.push((g::SETTINGS, tr("App settings"), Act::Url(format!("ms-settings:appsfeatures-app?{family}"))));
    }
    let bar = st.pins().iter().any(|p| p == id);
    let v = vec![if bar { (g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.into())) } else { (g::PIN, tr("Pin to the bar"), Act::Pin(id.into())) }];
    let gone = match st.app(id).map_or(&Remove::No, |a| &a.remove) {
        Remove::No => vec![],
        // Steam asks by itself, and the list of Windows has a button of its own.
        Remove::Steam(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Uninstall(id.into()))],
        Remove::List => vec![(g::DELETE, tr("Uninstall…"), Act::Url("ms-settings:appsfeatures".into()))],
        Remove::Package(_) | Remove::Entry(_) => vec![(g::DELETE, tr("Uninstall…"), Act::Open(What::Menu(Menu::Uninstall(id.into()))))],
    };
    [run, v, gone]
}
/// After something was pinned or unpinned, with the results still on the screen.
pub fn pins_changed(st: &mut State) {
    let more: Vec<_> = st.results.iter().map(|h| if let Act::Launch(id) = &h.act { Some(with_app(st, id).concat()) } else { None }).collect();
    for (h, more) in st.results.iter_mut().zip(more) {
        h.more = more.unwrap_or(std::mem::take(&mut h.more));
    }
}
/// `n`: its place among the files found, which come best first.
pub fn file_hit((n, f): (usize, &vitral_platform::files::Hit)) -> Hit {
    let dir = std::path::Path::new(&f.path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut h = hit(&f.name, &dir, IconRef::File(f.path.clone()), if f.folder { tr("Folder") } else { tr("File") }, Act::Url(f.path.clone()), 60 - n as i32);
    h.more = vec![(g::FOLDER, tr("Show in folder"), Act::Reveal(f.path.clone())), (g::COPY, tr("Copy the path"), Act::Copy(f.path.clone()))];
    h
}

/// How else to ask Arke when it finds nothing: it minds accents, and wants a folder told apart from a name.
pub fn other_ways(query: &str) -> Vec<String> {
    let plain: String = query.chars().map(search::fold).collect();
    let mut v = vec![];
    if let [a, b] = plain.split_whitespace().collect::<Vec<_>>()[..] {
        if !plain.contains([':', '\\', '*']) {
            v = vec![format!(r"{a}\{b}"), format!(r"{b}\{a}")];
        }
    }
    if plain != query.to_lowercase() {
        v.insert(0, plain);
    }
    v
}
/// What Arke answered to a search; `None` when it could not look.
pub fn from_arke(json: &str) -> Option<Vec<vitral_platform::files::Hit>> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let one = |h: &serde_json::Value| {
        let path = h["path"].as_str()?;
        Some(vitral_platform::files::Hit { name: path.rsplit('\\').next()?.into(), path: path.into(), folder: h["is_dir"].as_bool()? })
    };
    Some(v["hits"].as_array()?.iter().filter_map(one).collect())
}

/// Everything that can be answered at once. Files arrive later, from `file_hit`.
pub fn results(st: &State, query: &str) -> Vec<Hit> {
    let q = query.trim();
    if q.is_empty() {
        return vec![];
    }
    let mut v = vec![];
    if let Some(x) = calc::eval(q) {
        let s = calc::show(x);
        v.push(hit(&s, q, IconRef::Glyph(g::CALC), tr("Result"), Act::Copy(s.replace(' ', "")), 1000));
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    if words.len() > 1 && ["timer", "temporizador", "minutnik"].contains(&words[0].to_lowercase().as_str()) {
        if let Some(s) = quickadd::duration(&words[1..].join(" ")) {
            v.push(hit(&format!("{} {}", tr("Timer"), vitral_core::date::exact(s)), "", IconRef::Glyph(g::TIMER), tr("Command"), Act::Timer(s), 990));
        }
    }
    if let Some((name, url)) = search::shortcut(q) {
        v.push(hit(&format!("{}: {}", name, words[1..].join(" ")), "", IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(url), 950));
    }
    for a in &st.apps {
        if let Some(s) = search::score(q, &a.name) {
            // Something already open or pinned is more likely to be meant.
            let known = st.tasks.iter().any(|t| t.id == a.id) as i32 * 25;
            v.push(app_hit(st, &a.id, s + known - uninstaller(&a.name) as i32 * 150));
        }
    }
    let commands: [(&'static str, char, Act); 15] = [
        ("Vitral settings", g::SETTINGS, Act::Open(What::Settings(Page::General))),
        ("Lock", g::LOCK, Act::Session(Session::Lock)),
        ("Sleep", g::MOON, Act::Open(What::Menu(Menu::Ask(Session::Sleep)))),
        ("Restart", g::RESTART, Act::Open(What::Menu(Menu::Ask(Session::Restart)))),
        ("Shut down", g::POWER, Act::Open(What::Menu(Menu::Ask(Session::ShutDown)))),
        ("Sign out", g::SIGN_OUT, Act::Open(What::Menu(Menu::Ask(Session::SignOut)))),
        ("Focus", g::FOCUS, Act::Focus),
        ("Quick settings", g::SETTINGS, Act::Open(What::Quick(Quick::Main))),
        ("Screenshot", g::PICTURE, Act::Url("ms-screenclip:".into())),
        ("Clipboard", g::STASH, Act::Open(What::Clips)),
        ("Colour picker", g::PICKER, Act::ColorPicker),
        ("Task Manager", g::SPEED, Act::Tasks),
        ("Restart Explorer", g::RESTART, Act::RestartExplorer),
        ("Home", g::HOME, Act::Open(What::Home)),
        // Without a forecast yet, to where the town is chosen.
        ("Weather", g::SUN, Act::Open(if st.weather.is_some() { What::Weather } else { What::Settings(Page::Home) })),
    ];
    for (name, glyph, act) in commands {
        // They belong to the bar.
        if st.cfg.general.only && ["Home", "Quick settings"].contains(&name) {
            continue;
        }
        let also: &[&str] = if name == "Weather" { &["Clima", "Temperatura", "Temperature", "Pronóstico", "Forecast"] } else { &[] };
        if let Some(s) = also.iter().chain(&[tr(name), name]).filter_map(|n| search::score(q, n)).max() {
            v.push(hit(tr(name), vitral_core::APP, IconRef::Glyph(glyph), tr("Command"), act, s - 30));
        }
    }
    for (name, url, glyph, words) in PAGES {
        let named = search::score(q, tr(name)).max(search::score(q, name)).map(|s| s - 45);
        if let Some(s) = named.max(meant(q, &format!("{words} {} {name}", tr(name)))) {
            v.push(hit(tr(name), tr("Windows settings"), IconRef::Glyph(*glyph), "Windows", Act::Url(url.to_string()), s));
        }
    }
    if q.chars().count() >= 3 {
        for (id, name) in &st.controls {
            // They are whole sentences: only the start of a word counts.
            if let Some(s) = search::score(q, name).filter(|s| *s > 400) {
                let s = s - 140;
                let Some(url) = moved(id) else {
                    v.push(hit(name, tr("Control Panel"), IconRef::Glyph(g::TOOLS), "Windows", Act::Control(id.clone()), s));
                    continue;
                };
                // Many tasks lead to one page: it is shown once.
                match v.iter_mut().find(|h| matches!(&h.act, Act::Url(u) if u == url)) {
                    Some(h) => h.score = h.score.max(s),
                    None => v.push(hit(name, tr("Windows settings"), IconRef::Glyph(g::SETTINGS), "Windows", Act::Url(url.into()), s)),
                }
            }
        }
    }
    for w in &st.wins {
        if q.chars().count() >= 3 {
            if let Some(s) = search::score(q, &w.title).filter(|s| *s > 100) {
                let id = st.owner.get(&w.hwnd).cloned().unwrap_or_default();
                v.push(hit(&w.title, &st.app_name(&id), IconRef::App(id), tr("Open window"), Act::Window(w.hwnd), s - 70));
            }
        }
    }
    if let Some(u) = search::as_url(q) {
        v.push(hit(q, tr("Open in the browser"), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(u), 940));
    }
    if st.arke.is_some() {
        v.push(hit(q, &format!("{} Arke", tr("Search with")), IconRef::Glyph(g::FOLDER), tr("File"), Act::Arke(q.into()), 39));
    }
    let e = st.cfg.search.engine;
    v.push(hit(q, &format!("{} {}", tr("Search with"), e.name()), IconRef::Glyph(g::GLOBE), tr("Web"), Act::Url(e.url(q)), 40));
    sort(&mut v);
    v
}
pub fn sort(v: &mut [Hit]) {
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.title.len().cmp(&b.title.len())));
}
/// Recompute search results after the app list changed, keeping file hits that arrived earlier.
pub fn refresh(st: &State, query: &str, previous: &[Hit]) -> Vec<Hit> {
    let mut v = results(st, query);
    if !v.is_empty() {
        v.extend(previous.iter().filter(|h| matches!(h.icon, IconRef::File(_))).cloned());
        sort(&mut v);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asks_arke_again() {
        assert_eq!(other_ways("Configuración"), ["configuracion"]);
        assert_eq!(other_ways("vitral readme"), [r"vitral\readme", r"readme\vitral"]);
        assert!(other_ways("Notes").is_empty() && other_ways("tesis ext:pdf").is_empty());
    }
    #[test]
    #[ignore = "asks the Arke on this PC"]
    fn asks_the_real_arke() {
        let exe = vitral_platform::util::arke().unwrap();
        for q in ["vitral", "vitral readme", "readme vitral", "configuración", "ext:pdf"] {
            let at = std::time::Instant::now();
            let hits = crate::jobs::from_arke(&exe, q, || true).unwrap();
            println!("{q}: {} in {:?}, first {:?}", hits.len(), at.elapsed(), hits.first().map(|h| &h.name));
            assert!(!hits.is_empty(), "{q}");
        }
    }
    #[test]
    fn reads_arke() {
        let v = from_arke(r#"{"v":1,"hits":[{"path":"C:\\a b\\ñ.txt","is_dir":false,"size":3},{"path":"D:\\x","is_dir":true,"size":null},{"odd":1}],"more":true,"total":9}"#).unwrap();
        assert_eq!(v.iter().map(|h| (h.name.as_str(), h.path.as_str(), h.folder)).collect::<Vec<_>>(), [("ñ.txt", r"C:\a b\ñ.txt", false), ("x", r"D:\x", true)]);
        assert!(from_arke(r#"{"v":1,"error":{"code":"unavailable","message":"no"}}"#).is_none());
        assert!(from_arke("").is_none());
    }
    fn state() -> State {
        let look = vitral_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, spanish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Notepad", "Notion", "Steam", "Calculator"].iter().map(|n| vitral_platform::apps::App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st
    }
    #[test]
    fn the_obvious_answer_comes_first() {
        let st = state();
        let first = |q: &str| results(&st, q)[0].title.clone();
        assert_eq!(first("notep"), "Notepad");
        assert_eq!(first("2+2*3"), "8");
        assert_eq!(first("timer 10"), "Timer 10m");
        assert_eq!(first("temporizador 10"), "Timer 10m");
        assert_eq!(first("yt lofi beats"), "YouTube: lofi beats");
        assert_eq!(first("rust-lang.org"), "rust-lang.org");
        assert_eq!(first("shut"), "Shut down");
        assert_eq!(first("how tall is the eiffel tower"), "how tall is the eiffel tower");
        assert!(results(&st, "  ").is_empty());
    }
    #[test]
    fn pinning_from_the_results_can_be_taken_back() {
        let mut st = state();
        st.results = results(&st, "notep");
        let can = |st: &State, on: bool| st.results[0].more.iter().any(|m| matches!(&m.2, Act::Pin(id) if id == "notepad" && on) || matches!(&m.2, Act::Unpin(id) if id == "notepad" && !on));
        assert!(can(&st, true) && !can(&st, false));
        st.cfg.bar.pins = Some(vec!["notepad".into()]);
        pins_changed(&mut st);
        assert!(can(&st, false) && !can(&st, true));
        assert!(st.results.iter().filter(|h| !matches!(h.act, Act::Launch(_))).all(|h| h.more.is_empty()));
    }
    #[test]
    fn an_app_can_be_found_and_removed() {
        let mut st = state();
        let what = |st: &State, id: &str| with_app(st, id).concat().iter().map(|m| m.1).collect::<Vec<_>>();
        let (at, off) = ("Open file location", "Uninstall…");
        assert!(![at, off].iter().any(|t| what(&st, "notepad").contains(t)));
        (st.apps[0].target, st.apps[0].remove) = (r"C:\Notes\n.exe".into(), Remove::Entry(Default::default()));
        assert!([at, off].iter().all(|t| what(&st, "notepad").contains(t)));
        // Nothing goes without a question.
        assert!(with_app(&st, "notepad")[2].iter().all(|m| matches!(&m.2, Act::Open(What::Menu(Menu::Uninstall(id))) if id == "notepad")));
        (st.apps[1].id, st.apps[1].place) = ("Notion_x!App".into(), r"C:\Apps\Notion".into());
        assert!([at, "App settings"].iter().all(|t| what(&st, "Notion_x!App").contains(t)));
        assert!(what(&st, r"D:\tool.exe").contains(&at));
    }
    /// Reads the sources, so that no text of the interface is forgotten.
    #[test]
    fn everything_has_a_translation() {
        fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
            for f in std::fs::read_dir(dir).unwrap().flatten() {
                if f.path().is_dir() {
                    walk(&f.path(), out);
                } else if f.path().extension().is_some_and(|e| e == "rs") {
                    let s = std::fs::read_to_string(f.path()).unwrap();
                    out.extend(s.split("tr(\"").skip(1).filter_map(|t| Some(t[..t.find("\")")?].to_string())));
                }
            }
        }
        let mut all: Vec<String> = PAGES.iter().map(|p| p.0.to_string()).collect();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        all.retain(|t| !t.contains("\").skip"));
        assert!(all.len() > 300);
        let missing: Vec<_> = all.iter().filter(|t| !vitral_core::i18n::known(t)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
    #[test]
    fn the_weather_is_found_by_its_other_names() {
        let mut st = state();
        for q in ["clima", "temperatura", "weather"] {
            st.weather = vitral_core::feeds::weather(r#"{"current":{"time":"2026-12-27T04:00","weather_code":0},"hourly":{"time":[]},"daily":{"time":[]}}"#);
            assert!(results(&st, q).iter().any(|h| matches!(h.act, Act::Open(What::Weather))), "{q}");
            st.weather = None;
            assert!(results(&st, q).iter().any(|h| matches!(h.act, Act::Open(What::Settings(Page::Home)))), "{q}");
        }
    }
    #[test]
    fn windows_answers_to_what_people_call_it() {
        let mut st = state();
        let app = |n: &str| vitral_platform::apps::App { id: n.to_lowercase(), name: n.into(), ..Default::default() };
        st.apps.extend(["Desinstalar Foo", "Uninstall Bar", "Discord"].map(app));
        st.controls = vec![("{1}".into(), "Desinstalar un programa".into())];
        let first = |q: &str| results(&st, q)[0].title.clone();
        for q in ["desinst", "desinstalar", "Desinstalar programas", "desinstalar un programa", "uninstall", "désinstaller", "quitar programas"] {
            assert!(results(&st, q).iter().take(2).any(|h| h.title == "Installed apps"), "{q}");
        }
        assert_eq!(first("desinstalar"), "Installed apps");
        assert_eq!(first("desinstalar foo"), "Desinstalar Foo");
        assert_eq!(first("disc"), "Discord");
        assert_eq!(first("resolucion"), "Display");
        assert_eq!(first("contraseña pin"), "Sign-in options");
        assert!(results(&st, "desinstalar").iter().any(|h| matches!(&h.act, Act::Control(id) if id == "{1}")));
        // What Windows 11 has a page for goes there, once; the rest still opens the old window.
        st.controls = ["{040873CB-404A-49FE-A254-A9BB9CEFAEA5}", "{98CCA0B9-CF6C-4FFD-98E1-87BFEDDD4D21}"].map(|id| (id.to_string(), "Desinstalar un programa".to_string())).to_vec();
        st.controls.push(("{1A0593CC-3C1C-4CB7-BBB0-00E54E706D3C}".into(), "Omitir presiones de tecla repetidas".into()));
        let v = results(&st, "desinstalar");
        assert_eq!(v.iter().filter(|h| matches!(&h.act, Act::Url(u) if u == "ms-settings:appsfeatures")).count(), 1);
        assert!(!v.iter().any(|h| matches!(h.act, Act::Control(_))));
        assert!(matches!(&results(&st, "omitir presiones")[0].act, Act::Url(u) if u == "ms-settings:easeofaccess-keyboard"));
        assert_eq!((meant("de un", "de un"), meant("xyz", "red")), (None, None));
    }
    #[test]
    fn the_web_is_always_an_option() {
        assert!(results(&state(), "zzzz").iter().any(|h| matches!(&h.act, Act::Url(u) if u.contains("zzzz"))));
    }
    #[test]
    fn refresh_drops_uninstalled_apps_and_keeps_files() {
        let mut st = state();
        let mut prev = results(&st, "notep");
        prev.push(file_hit((0, &vitral_platform::files::Hit { name: "notes.txt".into(), path: r"C:\notes.txt".into(), folder: false })));
        st.apps.retain(|a| a.id != "notepad");
        let after = refresh(&st, "notep", &prev);
        assert!(!after.iter().any(|h| matches!(&h.act, Act::Launch(id) if id == "notepad")));
        assert!(after.iter().any(|h| matches!(&h.icon, IconRef::File(p) if p == r"C:\notes.txt")));
    }
}
