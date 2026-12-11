use openiwizard_catalog::{App, Category, Openness};
use slint::{Model, ModelRc, SharedString, VecModel};
use openiwizard_installer as inst;
use std::rc::Rc;
use std::sync::Arc;

slint::include_modules!();

const CATALOGS: &[&str] = &[
    include_str!("../../../catalog/browsers.json"),
    include_str!("../../../catalog/system.json"),
    include_str!("../../../catalog/archive.json"),
    include_str!("../../../catalog/antivirus.json"),
    include_str!("../../../catalog/cd-dvd.json"),
    include_str!("../../../catalog/internet.json"),
    include_str!("../../../catalog/audio-video.json"),
    include_str!("../../../catalog/office.json"),
    include_str!("../../../catalog/graphics.json"),
    include_str!("../../../catalog/players.json"),
    include_str!("../../../catalog/virtual-machines.json"),
];

fn to_item(a: &App) -> AppItem {
    AppItem {
        id: SharedString::from(a.id.as_str()),
        name: SharedString::from(a.name.as_str()),
        initial: SharedString::from(a.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into())),
        license: SharedString::from(if a.license.is_empty() {
            match a.openness { Openness::Foss => "Відкритий код", Openness::Oss => "Частково відкритий код", Openness::Closed => "Закритий код" }
        } else { a.license.as_str() }),
        openness: SharedString::from(match a.openness {
            Openness::Foss => "foss",
            Openness::Oss => "oss",
            Openness::Closed => "closed",
        }),
        verified: a.openness_verified,
        engine: SharedString::from(a.engine.as_str()),
        note: SharedString::from(a.notes.as_str()),
        icon: slint::Image::default(),
        has_icon: false,
        abandoned: a.abandoned,
        icon_crop: a.icon_crop_left_square,
        selected: false,
    }
}

struct State {
    categories: Vec<Category>,
    models: Vec<Rc<VecModel<AppItem>>>,
}

impl State {
    fn selected_count(&self) -> usize {
        self.models.iter().flat_map(|m| m.iter()).filter(|a| a.selected).count()
    }
    fn set_all(&self, f: impl Fn(&AppItem) -> bool) {
        for m in &self.models {
            for i in 0..m.row_count() {
                let mut it = m.row_data(i).unwrap();
                it.selected = f(&it);
                m.set_row_data(i, it);
            }
        }
    }
}

enum RawIcon {
    Rgba(Vec<u8>, u32, u32),
    Svg(Vec<u8>),
}

/// Tries each icon candidate from the catalog. Rasters must be >= 64 px (tiny favicons are
/// never blown up); SVG is rendered by Slint at any size.
fn icon_cache_path(app: &App) -> std::path::PathBuf {
    std::env::temp_dir().join("openiwizard").join("icons").join(format!("{}.bin", app.id))
}

fn decode_icon(buf: Vec<u8>) -> Option<RawIcon> {
    let head = String::from_utf8_lossy(&buf[..buf.len().min(512)]).to_lowercase();
    if head.contains("<svg") || (head.contains("<?xml") && head.contains("svg")) {
        return Some(RawIcon::Svg(buf));
    }
    let img = image::load_from_memory(&buf).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w >= 64 && h >= 64 { Some(RawIcon::Rgba(img.into_raw(), w, h)) } else { None }
}

fn fetch_icon(app: &App) -> Option<RawIcon> {
    let cache = icon_cache_path(app);
    if let Ok(buf) = std::fs::read(&cache) {
        if let Some(i) = decode_icon(buf) { return Some(i); }
    }
    let mut hosts = app.official_hosts.clone();
    hosts.extend(app.icon_hosts.iter().cloned());
    let policy = inst::Policy { allowed_hosts: &hosts, allow_http: false, max_bytes: 2 << 20 };
    for url in &app.icons {
        let mut buf = Vec::new();
        if inst::download_to(url, &mut buf, &policy, &mut |_, _| {}).is_err() { continue; }
        if let Some(i) = decode_icon(buf.clone()) {
            if let Some(dir) = cache.parent() { let _ = std::fs::create_dir_all(dir); }
            let _ = std::fs::write(&cache, &buf);
            return Some(i);
        }
    }
    None
}

fn install_one(app: &App, say: &dyn Fn(String)) -> Result<(), inst::Error> {
    let Some(i) = &app.installer else {
        let _ = open::that(&app.download_page);
        say(format!("{}: прямого інсталятора ще немає, відкрито офіційну сторінку", app.name));
        return Ok(());
    };
    let hosts = app.download_hosts();
    let ext = if i.kind == openiwizard_catalog::InstallerKind::Msi { "msi" } else { "exe" };
    let dir = std::env::temp_dir().join("openiwizard");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.{}", app.id, ext));
    let mut f = std::fs::File::create(&path)?;
    let policy = inst::Policy { allowed_hosts: &hosts, allow_http: false, max_bytes: 600 << 20 };
    let name = app.name.clone();
    let mut last = 0u64;
    let d = inst::download_to(&i.url, &mut f, &policy, &mut |n, total| {
        if n - last > 512 * 1024 {
            last = n;
            let pct = total.map(|t| format!(" {}%", n * 100 / t.max(1))).unwrap_or_default();
            say(format!("{name}: завантаження{pct}"));
        }
    });
    drop(f);
    let res = d.and_then(|d| {
        say(format!("{name}: перевірка підпису"));
        inst::check_signature(&path, &i.publisher)?;
        say(format!("{name}: встановлення (sha256 {}…)", &d.sha256[..12]));
        let kind = if ext == "msi" { inst::Kind::Msi } else { inst::Kind::Exe };
        inst::run_installer(kind, &path, &i.silent_args, &i.ok_codes)
    });
    let _ = std::fs::remove_file(&path);
    res
}

fn main() -> Result<(), slint::PlatformError> {
    let categories: Vec<Category> = CATALOGS
        .iter()
        .map(|j| {
            let c = Category::parse(j).expect("embedded catalog is valid JSON");
            let errors = c.validate();
            assert!(errors.is_empty(), "catalog {} invalid: {errors:#?}", c.category);
            c
        })
        .collect();

    let window = MainWindow::new()?;
    let models: Vec<Rc<VecModel<AppItem>>> = categories
        .iter()
        .map(|c| Rc::new(VecModel::from(c.apps.iter().map(to_item).collect::<Vec<_>>())))
        .collect();
    let sections: Vec<Section> = categories
        .iter()
        .zip(&models)
        .map(|(c, m)| Section { title: SharedString::from(c.title.as_str()), apps: ModelRc::from(m.clone()) })
        .collect();
    window.set_sections(ModelRc::from(Rc::new(VecModel::from(sections))));
    // icons: each fetched in parallel from the program's own official host (cached on disk)
    for (si, c) in categories.iter().enumerate() {
        for (ai, app) in c.apps.iter().enumerate() {
            if app.icons.is_empty() { continue; }
            let app = app.clone();
            let w = window.as_weak();
            std::thread::spawn(move || {
                if let Some(raw) = fetch_icon(&app) {
                    let _ = w.upgrade_in_event_loop(move |win| {
                        let img = match raw {
                            RawIcon::Rgba(px, wd, ht) => slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&px, wd, ht)),
                            RawIcon::Svg(data) => match slint::Image::load_from_svg_data(&data) { Ok(i) => i, Err(_) => return },
                        };
                        if let Some(sec) = win.get_sections().row_data(si) {
                            if let Some(mut it) = sec.apps.row_data(ai) {
                                it.icon = img;
                                it.has_icon = true;
                                sec.apps.set_row_data(ai, it);
                            }
                        }
                    });
                }
            });
        }
    }
    let state = Rc::new(State { categories, models });

    let refresh = {
        let w = window.as_weak();
        let s = state.clone();
        move || {
            if let Some(w) = w.upgrade() {
                let n = s.selected_count();
                w.set_status(SharedString::from(if n == 0 {
                    "Нічого не вибрано.".to_string()
                } else {
                    format!("Вибрано: {n}. «Встановити вибране» завантажує напряму з офіційних серверів і перевіряє підпис видавця.")
                }));
            }
        }
    };
    refresh();

    {
        let s = state.clone();
        let r = refresh.clone();
        window.on_toggle(move |si, ai| {
            if let Some(m) = s.models.get(si as usize) {
                if let Some(mut it) = m.row_data(ai as usize) {
                    it.selected = !it.selected;
                    m.set_row_data(ai as usize, it);
                }
            }
            r();
        });
    }
    {
        let s = state.clone();
        let r = refresh.clone();
        window.on_select_all(move || { s.set_all(|_| true); r(); });
    }
    {
        let s = state.clone();
        let r = refresh.clone();
        window.on_select_foss(move || { s.set_all(|a| a.openness == "foss"); r(); });
    }
    {
        let s = state.clone();
        let r = refresh.clone();
        window.on_deselect_all(move || { s.set_all(|_| false); r(); });
    }
    {
        let s = state.clone();
        let w = window.as_weak();
        window.on_install(move || {
            let mut todo: Vec<App> = Vec::new();
            for (cat, m) in s.categories.iter().zip(&s.models) {
                for (app, item) in cat.apps.iter().zip(m.iter()) {
                    if item.selected { todo.push(app.clone()); }
                }
            }
            if todo.is_empty() {
                if let Some(w) = w.upgrade() { w.set_status(SharedString::from("Спочатку виберіть програми.")); }
                return;
            }
            let w2 = w.clone();
            std::thread::spawn(move || {
                let say: Arc<dyn Fn(String) + Send + Sync> = {
                    let w = w2.clone();
                    Arc::new(move |t: String| { let _ = w.upgrade_in_event_loop(move |win| win.set_status(SharedString::from(t))); })
                };
                let mut report = Vec::new();
                for app in &todo {
                    match install_one(app, &*say) {
                        Ok(()) => report.push(format!("{} ✓", app.name)),
                        Err(e) => report.push(format!("{} ✗ ({e})", app.name)),
                    }
                }
                say(report.join("; "));
            });
        });
    }
    {
        let w = window.as_weak();
        window.on_about(move || {
            if let Some(w) = w.upgrade() {
                w.set_status(SharedString::from("OpeniWizard — GPL-3.0. Усе завантажується лише з офіційних серверів. github.com/dorfandiysoftware-glitch/OpeniWizard"));
            }
        });
    }
    window.on_quit(|| { let _ = slint::quit_event_loop(); });
    window.run()
}
