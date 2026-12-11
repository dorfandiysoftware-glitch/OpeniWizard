use openiwizard_catalog::{App, Category, Openness};
use slint::{Model, ModelRc, SharedString, VecModel};
use openiwizard_installer as inst;
use std::rc::Rc;
use std::sync::Arc;

slint::include_modules!();

const BROWSERS: &str = include_str!("../../../catalog/browsers.json");

fn to_item(a: &App) -> AppItem {
    AppItem {
        id: SharedString::from(a.id.as_str()),
        name: SharedString::from(a.name.as_str()),
        initial: SharedString::from(a.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into())),
        license: SharedString::from(a.license.as_str()),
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
fn fetch_icon(app: &App) -> Option<RawIcon> {
    let mut hosts = app.official_hosts.clone();
    hosts.extend(app.icon_hosts.iter().cloned());
    let policy = inst::Policy { allowed_hosts: &hosts, allow_http: false, max_bytes: 2 << 20 };
    for url in &app.icons {
        let mut buf = Vec::new();
        if inst::download_to(url, &mut buf, &policy, &mut |_, _| {}).is_err() { continue; }
        let head = String::from_utf8_lossy(&buf[..buf.len().min(512)]).to_lowercase();
        if head.contains("<svg") || (head.contains("<?xml") && head.contains("svg")) {
            return Some(RawIcon::Svg(buf));
        }
        let Ok(img) = image::load_from_memory(&buf) else { continue };
        let img = img.to_rgba8();
        let (w, h) = img.dimensions();
        if w >= 64 && h >= 64 { return Some(RawIcon::Rgba(img.into_raw(), w, h)); }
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
        inst::run_installer(kind, &path, &i.silent_args)
    });
    let _ = std::fs::remove_file(&path);
    res
}

fn main() -> Result<(), slint::PlatformError> {
    let category = Category::parse(BROWSERS).expect("embedded browsers.json is valid JSON");
    let errors = category.validate();
    assert!(errors.is_empty(), "catalog invalid: {errors:#?}");

    let window = MainWindow::new()?;
    let models: Vec<Rc<VecModel<AppItem>>> = vec![Rc::new(VecModel::from(category.apps.iter().map(to_item).collect::<Vec<_>>()))];
    let sections: Vec<Section> = vec![Section {
        title: SharedString::from(category.title.as_str()),
        apps: ModelRc::from(models[0].clone()),
    }];
    window.set_sections(ModelRc::from(Rc::new(VecModel::from(sections))));
    // icons: fetched in the background from each program's own official host
    {
        let w = window.as_weak();
        let apps: Vec<App> = category.apps.clone();
        std::thread::spawn(move || {
            for (i, app) in apps.into_iter().enumerate() {
                if let Some(raw) = fetch_icon(&app) {
                    let _ = w.upgrade_in_event_loop(move |win| {
                        let img = match raw {
                            RawIcon::Rgba(px, wd, ht) => slint::Image::from_rgba8(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&px, wd, ht)),
                            RawIcon::Svg(data) => match slint::Image::load_from_svg_data(&data) { Ok(i) => i, Err(_) => return },
                        };
                        let sections = win.get_sections();
                        if let Some(sec) = sections.row_data(0) {
                            if let Some(mut it) = sec.apps.row_data(i) {
                                it.icon = img;
                                it.has_icon = true;
                                sec.apps.set_row_data(i, it);
                            }
                        }
                    });
                }
            }
        });
    }
    let state = Rc::new(State { categories: vec![category], models });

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
