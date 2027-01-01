# License Preservation & Patch Provenance Policy

## Repository Licensing Boundary

- **Rill-Wine tooling, scripts, manifests, and documentation**: licensed under the repository [LICENSE](../LICENSE) (MIT License, Copyright (c) 2026 Rill OS).
- **Imported Wine patches (`patches/**`)**: retain their **original upstream license** (typically `LGPL-2.1-or-later` for Wine, Wine Staging, CodeWeavers CrossOver Wine, and Valve Proton Wine patches; BSD/MIT/Zlib where applicable). Rill-Wine does **not** relicense third-party patches under MIT.

## Mandatory Rules for Every Imported Patch

1. **Standalone Patch File**: Each patch lives as its own independent `.patch` file under `patches/<category>/`. No squashed mega-patches or wholesale fork merges.
2. **Header Provenance**: Every imported `.patch` file must preserve original authorship (`From:`, `Author:`, `Date:`, `Signed-off-by:`) and carry RFC-style trailer tags:
   ```
   Origin: <source-id> (<exact repository URL>)
   Commit: <exact SHA or tarball filename + SHA-256>
   License: <SPDX identifier, e.g. LGPL-2.1-or-later>
   Category: <desktop|wayland|gpu|multimedia|pro-software>
   Upstream-Status: <Pending|Submitted|Merged|Backport|Not-Upstreamable>
   Steam-Runtime-Required: no
   ```
3. **Manifest Registration**: Every patch file must be registered in [`patches/series.json`](../patches/series.json) with matching metadata (`id`, `path`, `source`, `source_ref`, `source_commit`, `author`, `license`, `status`, `upstream_commit`, `benchmark_ref`, `sha256`).
4. **No Proprietary Code**:
   - From CodeWeavers CrossOver, **only** openly licensed LGPL/GPL source tarballs from [codeweavers.com/about/source](https://www.codeweavers.com/about/source) may be inspected or diffed. Proprietary GUI components, bottle installers, and commercial binaries are strictly prohibited.
   - From Valve Proton / GE-Proton, do **not** import `lsteamclient`, `steam_helper`, `steam`, proprietary codecs, or any patch that introduces a mandatory Steam runtime dependency.
5. **Reversibility & Upstream Retirement**:
   - Patches must apply cleanly to the pinned WineHQ commit (`upstream.json`) via `git apply --check`.
   - When a patch is merged into upstream WineHQ, mark its status as `merged` in `patches/series.json`, record `upstream_commit`, and remove the `.patch` file when rebasing `upstream.json` onto that WineHQ release.
   - A patch that fails verification, regresses benchmarks, or breaks compatibility must be reverted cleanly using `scripts/patch-queue.py revert <id>`.

## Acceptable SPDX Licenses for Imported Patches

- `LGPL-2.1-or-later` / `LGPL-2.1-only`
- `LGPL-2.0-or-later`
- `MIT`
- `BSD-2-Clause` / `BSD-3-Clause`
- `Zlib`
- `ISC`
- `Apache-2.0` (only where compatible with downstream Wine distribution; note explicitly)

Any other license requires explicit maintainer review before import.
