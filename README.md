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
Stage 2 (now): desktop shell for Windows 10/11 in the classic "WPI" layout (left action panel, categories as bars, a grid of selectable tiles) — a single portable `.exe` (OpeniWizard itself is
portable; the programs it installs are installed normally). The list shows each browser with its
licence and a FOSS / OSS / Closed badge; the button opens the official download page. Silent install
from the official server with host and hash checks comes next.

## Layout
- `catalog/` — JSON catalog, one file per tab
- `crates/openiwizard-catalog` — data model and validator (`cargo test`)

## Licence
GPL-3.0 (see `LICENSE`). Catalog licences are shown as stated by the maintainer unless `license_source`
is `evidence_url`.
