# Tools Suite — Media Acquisition, Restoration & Archive Pipeline

**Tools Suite** is a local-first creative media workbench built with a **Rust (Axum)** backend, **SolidJS** frontend, **SQLite (WAL mode)** state store, **FFmpeg / yt-dlp** media engines, and passive **Chromium CDP** session capture.

Rather than acting as isolated utilities, the six modules form an end-to-end operational pipeline: **acquire** media from creator platforms or web pages -> **restore / optimize** video streams -> **classify, deduplicate, and merge** artist folders into structured long-term archives.

---

## 1. End-to-End Business Workflow

```mermaid
flowchart LR
    subgraph Acquire["1. Acquisition & Auth"]
        Auth["Browser CDP Auth\nX / Pixiv / Inkbunny / FA"]
        DL["Unified Downloader\nMulti-Link & Collection Builder"]
        ME["Media Extractor\nHTML / URL / Base64 / ZIP"]
        Auth --> DL
    end

    subgraph Stage["2. Staging Workspace"]
        DLDir["Downloads Dir\nAuthor & Post Folders"]
        ProcDir["Processing Staging Dir\ne.g. D:/Processing"]
        DL --> DLDir
        ME --> DLDir
        DLDir --> ProcDir
    end

    subgraph Transform["3. Media Restoration & Transcoding"]
        OR["Overlay Remover\nTemporal Calibration + Alpha Unmix"]
        VO["Video Optimizer\nHDR Tone-Map + Social Presets"]
        ProcDir --> OR --> VO
    end

    subgraph Archive["4. Classification & Long-Term Archives"]
        AS["Artist Sorter & Matcher\n4-Tier Fuzzy + Alias Engine"]
        Cats["Category Archives\nFake / Real / Custom Paths"]
        DB[("SQLite WAL\ntools.db")]
        ProcDir --> AS
        VO --> AS
        AS -->|"Safe Non-Destructive Merge"| Cats
        AS <--> DB
        DL --> DB
    end

    Util["GenPass\nConstrained Crypto Generator"]
```

---

## 2. Deterministic Concurrency & FSM Governance

Every long-running operation (multi-file downloads, video batch transcodes, overlay restoration, browser logins, and frontend async queries) is governed by a single deterministic state enum (`FsmStatus`) rather than scattered boolean flags:

```mermaid
stateDiagram-v2
    [*] --> disconnected: Startup / Unreachable
    disconnected --> active: Health check OK / Session connected
    idle --> loading: Inspect URL / Probe video / Scan folder / Calibrate
    loading --> idle: Results ready / No error
    loading --> error: Upstream failure / Missing file
    idle --> active: Start batch download / Encode / Browser CDP login
    active --> paused: Pause requested
    paused --> active: Resume job
    active --> idle: Job completed or cancelled safely
    active --> error: All items failed / Process crash / Timeout
    error --> loading: User retries operation
    active --> terminated: App shutdown signal
```

- **Cancellation Safety**: Background Rust tasks share an `Arc<AtomicBool>` cancel flag and write atomically via `.tmp` renames (`download_stream`) or clean unique filenames (`unique_file_path`) so interrupted batches never corrupt existing files.
- **WAL Persistence**: SQLite runs in `WAL` journal mode with `busy_timeout = 10s` for concurrent reads during active writes.

---

## 3. Unified Multi-Platform Downloader

The Unified Downloader inspects heterogeneous lists of URLs in one pass, normalizes creator handles (`(` `)` and fullwidth `（` `）` become `[` `]`), groups multi-image posts, lets users combine separate links into ordered collections, and exports to local folders or in-memory ZIP archives.

### Platform Inspection & Fallback Matrix

```mermaid
flowchart TD
    In["Raw Input URLs"] --> Router{"detect_platform"}

    Router -->|"twitter.com / x.com / t.co"| X1["Tier 1: FxTwitter Public API"]
    X1 -->|"Success"| XFilter["Drop .m3u8 / 0kbps\nSort: Bitrate DESC then WxH DESC\nExtract @mentions"]
    X1 -->|"Blocked / NSFW / Fail"| X2["Tier 2: yt-dlp -J + DB Cookie"]
    X2 --> XFilter

    Router -->|"pixiv.net / pximg.net"| PParse{"parse_pixiv_target"}
    PParse -->|"/artworks/{id} or digits"| PIllust["ajax/illust + /pages"]
    PParse -->|"/series/{id}"| PSeries["Paginate ?p=1..10 series works"]
    PParse -->|"/users/{id} or member.php"| PUser["profile/all + take up to 48"]

    Router -->|"tiktok.com"| TRes["Resolve short links\nvt / vm / tiktok.com/t"]
    TRes --> TikWM["TikWM API\nhdplay > play > wmplay + slideshows"]

    Router -->|"inkbunny.net"| IB["Scrape /s/{id} + -pN- pages\nUpgrade /screen/ -> /full/"]
    Router -->|"furaffinity.net"| FA["Auth/Cloudflare wall check\nDownload Link > submissionImg > CDN"]
    Router -->|"youtube.com / youtu.be"| YT["yt-dlp JSON + MP4/MP3 toggle"]
    Router -->|"Other"| Gen["yt-dlp generic extractor"]
```

### Folder Organization & Naming Strategy

When saving locally (`download_local`) or packaging (`download_zip`), destination paths are computed per item by `resolve_item_rel_folder`:

| Setting / Mode | Single-Media Post | Multi-Media Post or Combined Group | File Prefix Rule |
| :--- | :--- | :--- | :--- |
| **`smart`** (default) | `{author}` | `{author}/{post_folder}` | `01_name`, `01.ext`, or `Original` |
| **`author`** | `{author}` | `{author}` | Zero-padded to 2 digits (3 if `>= 100`) |
| **`author_post` / `author_tweet`** | `{author}/{post_folder}` | `{author}/{post_folder}` | Optional `@` handle prefix |
| **`flat`** | *(root target dir)* | *(root target dir)* | Optional global `subfolder` root |

**Post-download transformations**:
- **YouTube Audio / Video Extraction**: Selecting `MP3 Audio` or toggling audio extraction invokes `yt-dlp -x --audio-format mp3` (YouTube) or `ffmpeg -vn -ab 320k` (video posts) and deletes the intermediate video file.
- **Hotlink & CDN Resilience**: Proxy endpoints inject platform-specific `Referer` headers and DB cookies, support HTTP `Range` requests on TikTok streams, and automatically retry Inkbunny `403`/`404` `/files/full/` failures against `/files/screen/`.

---

## 4. Passive Browser Authentication (CDP Cookie Capture)

To avoid Playwright/Selenium bot-detection fingerprints (`Runtime.enable` and webdriver flags), authentication launches the user's native browser binary cleanly and reads cookies passively over the Chrome DevTools Protocol:

```mermaid
sequenceDiagram
    actor User
    participant UI as SolidJS Auth Modal
    participant API as Axum Auth API
    participant CDP as Native Browser - Brave Chrome Edge
    participant DB as SQLite cookies

    User->>UI: Click Browser Login
    UI->>API: POST /api/auth/launch-login/{platform}
    API->>CDP: Spawn --remote-debugging-port=random with data/browser_profiles/{platform}
    loop Every 1s up to 240s
        API->>CDP: WebSocket Storage.getCookies
        CDP-->>API: Domain cookies
        Note over API: Validate X auth_token, Pixiv PHPSESSID, Inkbunny PHPSESSID, FA a+b
    end
    API->>DB: Upsert cookie + status = valid
    API->>CDP: Close WebSocket & kill browser window
    API-->>UI: Active session detected & cached status cleared
```

- Manual cookie paste on Pixiv also runs `parse_pixiv_cookie`, accepting **JSON arrays/objects**, **Netscape tab-delimited exports**, raw `Cookie:` headers, or bare `PHPSESSID` values.
- `/api/auth/providers-status` caches live upstream checks for **60 seconds** (`force_check=true` bypasses cache) and degrades gracefully to saved-token active status when ISP/rate-limit (`429`) blocks occur.

---

## 5. Artist Sorter & Archive Merge Engine

The Artist Sorter reconciles staging folders inside `processing_dir` (`D:\Processing` or fallback) against configured archive categories (`artist_categories`) and persistent alias rules (`artist_aliases`).

```mermaid
flowchart TD
    Scan["Scan processing_dir"] --> Filter{"Starts with '.' or\nin ignore_folders?"}
    Filter -->|"Yes"| SkipDir["Ignore Folder"]
    Filter -->|"No"| Norm["Normalize source name\nstrip leading '@', trailing '_', lowercase"]

    Norm --> Stats["Walk folder: count files & subdirs\nFind preview: Image > Video (max depth 4)"]
    Norm --> MatchCascade

    subgraph MatchCascade["4-Tier Matching Priority per Category Archive"]
        T1["Tier 1: Custom Alias Rule\nLookup normalized name in artist_aliases DB"]
        T2["Tier 2: Base Name Match\nStrip '(aliases)' from archive folder & compare"]
        T3["Tier 3: Parenthetical Alias Match\nCompare against each '(alias)' inside archive name"]
        T4["Tier 4: Search Keys Set Match"]
        T5["Unmatched: Suggest default category + keep source name"]

        T1 -->|"Miss"| T2 -->|"Miss"| T3 -->|"Miss"| T4 -->|"Miss"| T5
    end

    MatchCascade --> Plan["Dry-Run Preview or Execute Batch"]
    Plan --> Move{"Dry Run?"}
    Move -->|"Yes"| LogDry["Log planned destination path"]
    Move -->|"No"| Merge["move_recursive"]
    Merge --> Coll{"Destination file\nalready exists?"}
    Coll -->|"Yes"| KeepBoth["Log [SKIP Collision] — Never Overwrite"]
    Coll -->|"No"| DoMove["fs::rename -> fallback copy+delete -> rmdir empty src"]
```

- **Thumbnail Caching**: Video previews inside staging folders are extracted once at `00:00:00.5` (`scale=min(640,iw):-2`) and cached in `data/thumbs/{sha256(canonical_path + mtime + size)}.jpg`.
- **Path Traversal Guard**: `ensure_allowed_path` restricts thumbnail/stream serving strictly to canonicalized `processing_dir`, `data/thumbs`, or configured category archive paths.

---

## 6. Temporal Overlay & Watermark Remover Engine

Unlike naive spatial blur filters, the Overlay Remover uses **multi-frame temporal statistics** computed directly in Rust from raw `rgb24` frames piped from FFmpeg.

### Stage A — Temporal Calibration & Overlay Classification

```mermaid
flowchart LR
    Vid["Input Video"] -->|"FFmpeg rawvideo rgb24\n8 to 45 frames"| DarkFilter["Discard dark frames\nmean_luma <= 15.0"]
    DarkFilter --> Stats["Per-Pixel Temporal Moments\nMean Frame O(x,y)\nTemporal Std Dev sigma(x,y)"]

    Stats --> Grad["Luma Edge Projections\nHorizontal h_proj & Vertical v_proj"]
    Grad --> BoxCheck{"Strong central box?\nv_peak > 2*v_mean & h_peak > 1.8*h_mean\nbox > 35% of frame"}

    BoxCheck -->|"Yes"| Photo["photo_overlay (conf 0.94)\nROI box + alpha_unmix (0.65)"]
    BoxCheck -->|"No"| CornerCheck{"Lowest-variance 35%x25% corner\navg std < 8.0?"}
    CornerCheck -->|"Yes"| Corner["corner_watermark (conf 0.86)\nCorner ROI + inpaint"]
    CornerCheck -->|"No"| Subtle["subtle_watermark (conf 0.75)\nFull-frame alpha_unmix (0.45)"]

    Stats --> Heat["95th-percentile Jet Heatmap JPEG\n+ Cyan ROI Box Overlay"]
```

### Stage B — 3-Mode Pixel Restoration & Video Pipe Export

For any preview timestamp (`preview-frame`) or full video render (`run_full_video_restore`), pixels inside `[rx, ry, rw, rh]` are restored using the selected mathematical model:

| Mode | Core Pixel Formula | Best For |
| :--- | :--- | :--- |
| **`alpha_unmix`** | With ROI: `B_bar + ((I(t) - O) / (1 - α)) * gain` (where `B_bar` is bilinear ROI border luminance/color)<br/>Full-frame: `((I(t) - α * O) / (1 - α)) * gain` (+ exponential knee limiter above `220`) | Semi-transparent central photo overlays or translucent full-frame watermarks |
| **`demix`** | `ambient + (I(t) - O) * (gain / 2.4) * 2.0`, using `surface` (vertical border interpolation) or `flat` (`128.0`), with optional desaturation where temporal variance `σ < 12.0` | Stubborn static color washes and glowing overlays |
| **`inpaint`** | `0.5 * (vertical_border_lerp + horizontal_border_lerp)` | Opaque static corner stamps and logos |

All modes finish with **rectangular edge feathering** across `feather` pixels into the original frame and optional **4-neighbor Laplacian edge suppression** (`suppress_edges > 0.25`), then stream `rgb24` frames directly into an `ffmpeg` encoder (`libx264`, `-pix_fmt yuv420p`, audio stream copied untouched via `-c:a copy`, `-movflags +faststart`).

---

## 7. Video Optimizer Pipeline

The Video Optimizer diagnoses source streams via `ffprobe` and converts high-bitrate or non-standard mobile captures (such as iPhone 4K/60fps HDR MOV files with rotation metadata or Apple Spatial Audio) into web-compliant H.264 MP4s inside an `optimized/` sibling directory.

```mermaid
flowchart LR
    Probe["ffprobe Streams & Format"] --> Checks

    subgraph Checks["Automated Diagnostics"]
        Rot["Transpose width/height if\nrotation is +/-90 or +/-270"]
        Warn1["Bitrate > 20 Mbps warning"]
        Warn2["FPS >= 55 warning"]
        Warn3["HDR / PQ / HLG / DoVi / 10-bit detection"]
        Warn4["Apple Spatial Audio (APAC) detection"]
        Warn5["MOV -> FastStart MP4 notice"]
    end

    Checks --> Presets

    subgraph Presets["Encoding Profiles"]
        P1["social: 1080p, 30fps, CRF 20, 12M/24M"]
        P2["smooth_60: 1080p, 60fps, CRF 20, 16M/32M"]
        P3["high_4k: 4K, 30fps, CRF 20, 28M/56M"]
        P4["custom: user res / fps / CRF / maxrate"]
    end

    Presets --> Encode["FFmpeg Filter Chain\nOptional HDR->SDR BT.709 zscale tone-map\nOrientation-preserving aspect scale + even pad\nlibx264 slow + AAC 192k + faststart"]
    Encode --> Out["optimized/{stem}_optimized.mp4\nTrack live FPS, speed (x), ETA & size % saved"]
```

---

## 8. Media Extractor & GenPass Business Rules

### Media Extractor (`/api/media`)

- **Dual Input Mode**: Fetch a remote webpage (`url` mode with browser `User-Agent`) or parse user-supplied markup (`html` mode with optional `base_url` relative path resolution).
- **Extraction Layers**:
  1. HTML attributes: `src`, `href`, `poster`, `data-src`, `data-original`, `data-lazy-src`, `data-url`, `data-full-url`, `data-zoom-image`
  2. Responsive `srcset` lists (splits comma-separated candidates and strips `2x` / `800w` descriptors)
  3. Inline CSS `url(...)` rules (when `include_backgrounds` is enabled)
  4. Deep regex scan (`https?://...` ending in image/video/audio extensions when `deep_regex` is enabled)
  5. Embedded `data:image/...` URIs (when `include_data_uri` is enabled, decodable directly to local files or ZIP entries without HTTP requests)

### GenPass (`/api/genpass/generate`)

Generates constrained cryptographic passwords (length `4..64`, default `8`) using a up-to-`2000`-attempt best-candidate solver (`best_cats_count`):

1. Builds enabled character buckets (`lowercase`, `uppercase`, `numbers`, `custom symbols`, default `"!@#"`).
2. Optionally filters visually ambiguous characters (`o`, `O`, `0`, `i`, `l`, `I`, `1`) when `exclude_similar` is enabled.
3. Enforces **start-with-letter** on index `0` (if any letter bucket is active), **no consecutive sequential characters** (`|c1 - c2| == 1` on ASCII alphanumerics), and **no repeated characters** while length `< pool.len()`.
4. Prefers the first candidate covering **all active character categories** (`categories.len().min(length)`).

---

## 9. Persistent Data Model (`data/tools.db`)

```mermaid
erDiagram
    settings {
        TEXT key PK "download_dir, processing_dir"
        TEXT value
        TEXT updated_at
    }

    cookies {
        TEXT service PK "x, pixiv, inkbunny, furaffinity"
        TEXT cookie "Header cookie string"
        TEXT status "valid / missing"
        TEXT updated_at
    }

    artist_categories {
        TEXT id PK "e.g. fake, real"
        TEXT name
        TEXT path "Archive root folder on disk"
        INTEGER sort_order
        TEXT color
        TEXT created_at
    }

    artist_aliases {
        TEXT source_name PK "Normalized folder name"
        TEXT target_folder "Canonical archive folder"
        TEXT category_id "Default / preferred category"
        TEXT updated_at
    }

    downloads {
        INTEGER id PK
        TEXT platform
        TEXT author
        TEXT url
        TEXT title
        TEXT file_path
        INTEGER file_size
        TEXT status
        TEXT created_at
    }
```

---

## 10. Centralized Runtime Architecture & Lifecycle (`C:\GIT\TECHSTACK`)

Ports, process lifecycles, and VictoriaLogs observability are managed centrally via `C:\GIT\TECHSTACK\projects.json` (project key: `tool`, alias: `tools`):

| Service | Responsibility |
| :--- | :--- |
| **SolidJS Frontend** | Tabbed SPA (`Hub`, `Downloader`, `Artist Sorter`, `Media`, `Video Opt`, `Overlay`, `GenPass`), proxies `/api` to backend (`VITE_API_TARGET`) |
| **Rust Axum Backend** | REST API (`config/default.yaml`), SQLite WAL pool, FFmpeg / `yt-dlp` orchestration, CDP auth, local file proxy |
| **VictoriaLogs** | Centralized local log aggregator (`http://127.0.0.1:9428/select/vmui/`) |

```powershell
# Build frontend production bundle (dist/) and release backend binary
build tool

# Launch detached backend, frontend, and VictoriaLogs
start tool

# Stop all services or a single service cleanly by PID
stop tool
stop tool frontend
```
