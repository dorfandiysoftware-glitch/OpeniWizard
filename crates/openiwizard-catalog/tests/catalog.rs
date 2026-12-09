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
      {"id":"a","name":"A","openness":"foss","openness_verified":true,"engine":"e",
       "homepage":"https://a.example","download_page":"https://evil.example/a",
       "official_hosts":["a.example"],"platforms":{"windows":{"min":"10","arch":["x64"],"portable":"no"}}},
      {"id":"a","name":"A2","openness":"closed","openness_verified":false,"engine":"e",
       "homepage":"http://a.example","download_page":"https://a.example",
       "official_hosts":["a.example"],"platforms":{"windows":{"min":"95","arch":["x64"],"portable":"no"}}}]}"#;
    let errs = Category::parse(bad).unwrap().validate();
    for needle in ["duplicate id", "not in official_hosts", "needs evidence_url", "must be an https URL", "unknown windows version"] {
        assert!(errs.iter().any(|e| e.contains(needle)), "{needle} not reported: {errs:#?}");
    }
}
