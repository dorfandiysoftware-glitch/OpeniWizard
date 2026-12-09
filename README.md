# OpeniWizard

A modern take on the old "click and install" program catalogs. Pick programs, get them from
**their official servers only** — nothing is mirrored or repackaged.

## Principles
- Every download comes from a host listed in the entry's `official_hosts`. The catalog validator
  fails CI otherwise.
- Each app is labelled **FOSS** (fully free licence), **OSS** (source available, with restrictions or
  closed parts) or **Closed**. A label is only marked `openness_verified` when it was checked against
  the project itself (`evidence_url`); the rest is shown as unverified in the catalog data.
- Planned targets: Windows (a separate portable build per Windows generation, XP–11), Android, iOS
  (iOS can only link to the App Store; it cannot install outside it).

## Status
Stage 1: catalog data model + first tab, **Browsers** (`catalog/browsers.json`), with tests.
The desktop app (Windows 10/11 first, single portable `.exe`) comes next.

## Layout
- `catalog/` — JSON catalog, one file per tab
- `crates/openiwizard-catalog` — data model and validator (`cargo test`)

## Licence
Not chosen yet.
