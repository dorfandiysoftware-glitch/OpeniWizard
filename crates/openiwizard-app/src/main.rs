use openiwizard_catalog::{App, Category, Openness};
use slint::{Model, ModelRc, SharedString, VecModel};
use std::rc::Rc;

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
                    format!("Вибрано: {n}. Поки що «Встановити вибране» відкриває офіційні сторінки завантаження; тихе встановлення з перевіркою хеша буде наступним кроком.")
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
            let mut opened = 0;
            for (cat, m) in s.categories.iter().zip(&s.models) {
                for (app, item) in cat.apps.iter().zip(m.iter()) {
                    if item.selected {
                        let _ = open::that(&app.download_page);
                        opened += 1;
                    }
                }
            }
            if let Some(w) = w.upgrade() {
                w.set_status(SharedString::from(if opened == 0 {
                    "Спочатку виберіть програми.".to_string()
                } else {
                    format!("Відкрито офіційних сторінок: {opened}.")
                }));
            }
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
