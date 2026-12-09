use openiwizard_catalog::{Category, Openness};
use slint::{ModelRc, SharedString, VecModel};
use std::rc::Rc;

slint::include_modules!();

const BROWSERS: &str = include_str!("../../../catalog/browsers.json");

fn to_item(a: &openiwizard_catalog::App) -> AppItem {
    AppItem {
        id: SharedString::from(a.id.as_str()),
        name: SharedString::from(a.name.as_str()),
        license: SharedString::from(a.license.as_str()),
        openness: SharedString::from(match a.openness {
            Openness::Foss => "foss",
            Openness::Oss => "oss",
            Openness::Closed => "closed",
        }),
        verified: a.openness_verified,
        engine: SharedString::from(a.engine.as_str()),
        note: SharedString::from(a.notes.as_str()),
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let category = Category::parse(BROWSERS).expect("embedded browsers.json is valid JSON");
    let errors = category.validate();
    assert!(errors.is_empty(), "catalog invalid: {errors:#?}");

    let window = MainWindow::new()?;
    window.set_tab_title(SharedString::from(category.title.as_str()));
    let items: Vec<AppItem> = category.apps.iter().map(to_item).collect();
    window.set_apps(ModelRc::from(Rc::new(VecModel::from(items))));

    let pages: Vec<(String, String)> = category.apps.iter().map(|a| (a.id.clone(), a.download_page.clone())).collect();
    window.on_open_official(move |id| {
        if let Some((_, url)) = pages.iter().find(|(i, _)| i.as_str() == id.as_str()) {
            let _ = open::that(url);
        }
    });
    window.run()
}
