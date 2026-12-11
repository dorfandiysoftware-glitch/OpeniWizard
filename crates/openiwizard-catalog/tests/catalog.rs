use openiwizard_catalog::*;

fn browsers() -> Category {
    let json = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalog/browsers.json")).unwrap();
    Category::parse(&json).unwrap()
}

#[test]
fn browsers_catalog_is_valid() {
    let errs = browsers().validate();
    assert!(errs.is_empty(), "{errs:#?}");
}

#[test]
fn browsers_catalog_has_all_requested_entries() {
    let c = browsers();
    for id in ["edge", "chrome", "opera", "opera-gx", "chromium", "ungoogled-chromium", "brave", "helium", "firefox", "zen", "librewolf", "tor"] {
        assert!(c.apps.iter().any(|a| a.id == id), "missing {id}");
    }
    assert_eq!(c.apps.len(), 12);
}

#[test]
fn closed_source_browsers() {
    let c = browsers();
    for id in ["edge", "chrome", "opera", "opera-gx"] {
        let a = c.apps.iter().find(|a| a.id == id).unwrap();
        assert_eq!(a.openness, Openness::Closed, "{id}");
    }
}

#[test]
fn validator_rejects_foreign_host_and_duplicates() {
    let bad = r#"{"category":"x","title":"x","apps":[
      {"id":"a","name":"A","openness":"foss","openness_verified":true,"engine":"e","license":"MIT","license_source":"user",
       "homepage":"https://a.example","download_page":"https://evil.example/a",
       "official_hosts":["a.example"],"platforms":{"windows":{"min":"10","arch":["x64"]}}},
      {"id":"a","name":"A2","openness":"closed","openness_verified":false,"engine":"e","license":"MIT","license_source":"user",
       "homepage":"http://a.example","download_page":"https://a.example",
       "official_hosts":["a.example"],"platforms":{"windows":{"min":"95","arch":["x64"]}}}]}"#;
    let errs = Category::parse(bad).unwrap().validate();
    for needle in ["duplicate id", "not in official_hosts", "needs evidence_url", "must be an https URL", "unknown windows version"] {
        assert!(errs.iter().any(|e| e.contains(needle)), "{needle} not reported: {errs:#?}");
    }
}

#[test]
fn licenses_match_what_the_maintainer_stated() {
    let c = browsers();
    let lic = |id: &str| c.apps.iter().find(|a| a.id == id).unwrap().license.clone();
    assert_eq!(lic("brave"), "MPL-2.0");
    assert_eq!(lic("helium"), "GPL-3.0");
    assert_eq!(lic("ungoogled-chromium"), "BSD-3-Clause");
    assert!(lic("tor").contains("MPL"));
    // only Helium was checked against its repository
    let verified: Vec<_> = c.apps.iter().filter(|a| a.openness_verified).map(|a| a.id.as_str()).collect();
    assert_eq!(verified, ["helium"]);
}

#[test]
fn all_catalog_files_are_valid_and_ids_unique() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../catalog");
    let mut seen = std::collections::BTreeSet::new();
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().map(|x| x == "json").unwrap_or(false) {
            let c = Category::parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let errs = c.validate();
            assert!(errs.is_empty(), "{}: {errs:#?}", p.display());
            for a in &c.apps {
                assert!(seen.insert(a.id.clone()), "duplicate id across files: {}", a.id);
            }
            n += 1;
        }
    }
    assert!(n >= 11, "expected all category files, found {n}");
}
