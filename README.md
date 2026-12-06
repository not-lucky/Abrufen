# Abrufen

**Abrufen** is a declarative **YAML-to-Anki** compiler, linter, previewer, and live AnkiConnect sync tool. Write version-controlled, human-readable flashcards in YAML—complete with Markdown, syntax-highlighted code snippets, unified diffs, MathJax, interactive multiple-choice cards, and structured LeetCode problem breakdowns—and compile them into deterministic Anki `.apkg` packages or push incremental updates straight to Anki Desktop.

- **10 purpose-built card types:** `basic`, `basic-reversed`, `cloze`, `mcq`, `leetcode` (auto-expanding up to 4 facets per problem), `code-output`, `bug-hunt` (with automatic unified diffs), `api`, `comparison`, and `custom`.
- **Dark-first Bento Grid card UI:** Responsive twelve-column Anki card templates with syntax highlighting, collapsible statements and hints, clickable source links, and interactive keyboard-navigable MCQs (`1`–`9`).
- **Directory inheritance (`_deck.yaml`):** Mirror your folder tree directly into nested Anki decks (`Parent::Child::Topic`) with cascading defaults, tags, and tech-stack metadata.
- **Strict validation & linting:** YAML 1.2 parsing, JSON Schema Draft 2020-12 validation with exact JSON Pointer paths, and 25 built-in lint rules (`E001`–`E015`, `W001`–`W010`) supporting text, JSON, and SARIF 2.1.0 output.
- **Deterministic builds & live sync:** Byte-reproducible `.apkg` archives (Anki 23.10+ format), `--watch` rebuild mode, local HTML/text/JSON previewing, and incremental AnkiConnect syncing with `--dry-run` and `--prune`.

---

## Table of Contents

1. [Installation](#installation)
2. [Quick Start](#quick-start)
3. [Project Layout & Deck Inheritance (`_deck.yaml`)](#project-layout--deck-inheritance-_deckyaml)
4. [Configuration (`abrufen.toml` & Environment Variables)](#configuration-abrufentoml--environment-variables)
5. [Authoring YAML Decks](#authoring-yaml-decks)
   - [Editor Schema Validation & Autocomplete](#editor-schema-validation--autocomplete)
   - [Top-Level Document Fields](#top-level-document-fields)
   - [Identifiers, References & Auto-Tags](#identifiers-references--auto-tags)
   - [Card Lifecycle Statuses](#card-lifecycle-statuses)
   - [All 10 Card Types](#all-10-card-types)
6. [Rich Content: Markdown, MathJax, Code Snippets & Media](#rich-content-markdown-mathjax-code-snippets--media)
7. [CLI Reference](#cli-reference)
8. [Linter Rules Reference](#linter-rules-reference)
9. [Live Sync with Anki Desktop (AnkiConnect)](#live-sync-with-anki-desktop-ankiconnect)
10. [YAML Gotchas & Troubleshooting](#yaml-gotchas--troubleshooting)
11. [CI & Automation Examples](#ci--automation-examples)

---

## Installation

### Prebuilt Release Binaries

Optimized, stripped release binaries (with `SHA256SUMS.txt`) for Linux (`x86_64-unknown-linux-gnu`), macOS (`aarch64-apple-darwin`), and Windows (`x86_64-pc-windows-msvc`) are available on the [GitHub Releases](https://github.com/not-lucky/Abrufen/releases/) page.

#### Linux (`x86_64`) & macOS (Apple Silicon)

Installs the latest release (or set `TAG=v0.1.0` to pin a version) to `~/.local/bin/abrufen` and verifies its SHA-256 checksum:

```bash
(
  set -euo pipefail
  REPO="not-lucky/Abrufen"
  TAG="${TAG:-$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest" | sed 's#.*/tag/##')}"
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64)  TARGET="x86_64-unknown-linux-gnu" ;;
    Darwin-arm64)  TARGET="aarch64-apple-darwin" ;;
    *) echo "Unsupported platform: $(uname -s)-$(uname -m)" >&2; exit 1 ;;
  esac
  PKG="abrufen-${TAG}-${TARGET}"
  ARCHIVE="${PKG}.tar.gz"
  BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
  WORK_DIR="$(mktemp -d)"
  trap 'rm -rf "$WORK_DIR"' EXIT

  curl -fsSL -o "${WORK_DIR}/${ARCHIVE}" "${BASE_URL}/${ARCHIVE}"
  curl -fsSL -o "${WORK_DIR}/SHA256SUMS.txt" "${BASE_URL}/SHA256SUMS.txt"
  if command -v sha256sum >/dev/null; then
    (cd "$WORK_DIR" && awk -v f="$ARCHIVE" '$2 == f' SHA256SUMS.txt | sha256sum -c -)
  else
    (cd "$WORK_DIR" && awk -v f="$ARCHIVE" '$2 == f' SHA256SUMS.txt | shasum -a 256 -c -)
  fi

  mkdir -p "$HOME/.local/bin"
  tar -xzf "${WORK_DIR}/${ARCHIVE}" -C "$HOME/.local/bin" --strip-components=1 "${PKG}/abrufen"
  chmod +x "$HOME/.local/bin/abrufen"
)
```

Ensure `~/.local/bin` is on your `PATH`.

#### Windows (`x86_64`, PowerShell)

```powershell
$Repo = "not-lucky/Abrufen"
$Tag = (Invoke-RestMethod "https://api.github.com/repos/$Repo/releases/latest").tag_name
$Pkg = "abrufen-$Tag-x86_64-pc-windows-msvc"
$Base = "https://github.com/$Repo/releases/download/$Tag"
$Work = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName()))
try {
  Invoke-WebRequest "$Base/$Pkg.zip" -OutFile "$Work\$Pkg.zip"
  Invoke-WebRequest "$Base/SHA256SUMS.txt" -OutFile "$Work\SHA256SUMS.txt"
  $Expected = (Select-String -Path "$Work\SHA256SUMS.txt" -SimpleMatch "$Pkg.zip").Line.Split()[0]
  if ((Get-FileHash "$Work\$Pkg.zip" -Algorithm SHA256).Hash -ne $Expected.ToUpper()) { throw "Checksum mismatch" }
  Expand-Archive "$Work\$Pkg.zip" -DestinationPath $Work -Force
  $InstallDir = "$env:LOCALAPPDATA\Programsbrufen"
  New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
  Move-Item "$Work\$Pkgbrufen.exe" "$InstallDirbrufen.exe" -Force
} finally {
  Remove-Item -Recurse -Force $Work
}
```

Add `%LOCALAPPDATA%\Programsbrufen` to your user `PATH` if it is not already present.

### With Nix

Run directly without installing:

```bash
nix run . -- --help
```

Install into your user profile:

```bash
nix profile install .
```

Enter the project development shell (includes `abrufen` toolchain, `check-jsonschema`, `yamllint`, and `yaml-language-server`):

```bash
nix develop
```

### With Cargo (Rust 1.89+)

```bash
cargo install --path crates/abrufen-cli
```

Verify installation:

```bash
abrufen --version
```

### Shell Completions

Abrufen generates completion scripts for `bash`, `zsh`, `fish`, `powershell`, and `elvish`:

```bash
# Bash
abrufen completions bash > ~/.local/share/bash-completion/completions/abrufen

# Zsh
abrufen completions zsh > ~/.zfunc/_abrufen

# Fish
abrufen completions fish > ~/.config/fish/completions/abrufen.fish

# PowerShell
abrufen completions powershell > abrufen.ps1
```

---

## Quick Start

1. **Scaffold a new deck repository:**

   ```bash
   abrufen init my-decks --template general
   # Other templates: --template leetcode | --template minimal
   cd my-decks
   ```

   This creates:
   - `abrufen.toml` — workspace defaults (`output`, `max_cards_per_topic`, `strict`)
   - `decks/_deck.yaml` — root deck manifest
   - `decks/starter.yaml` — starter topic file

2. **Lint your decks:**

   ```bash
   abrufen lint --strict --deny-warnings decks/
   ```

3. **Inspect deck hierarchy, card counts, and tags:**

   ```bash
   abrufen inspect decks/
   ```

4. **Preview rendered cards in your terminal or browser (no Anki required):**

   ```bash
   abrufen preview decks/ --format html -o preview.html
   ```

5. **Build an `.apkg` archive and import it into Anki Desktop (`File -> Import`):**

   ```bash
   abrufen build decks/ -o dist/my-decks.apkg
   ```

   Or rebuild automatically on every save:

   ```bash
   abrufen build decks/ --watch
   ```

6. **Sync directly to a running Anki Desktop instance (requires AnkiConnect):**

   ```bash
   abrufen sync decks/ --dry-run
   abrufen sync decks/
   ```

---

## Project Layout & Deck Inheritance (`_deck.yaml`)

Abrufen maps your directory tree directly onto Anki's `::` subdeck hierarchy.

### Example Repository Structure

```text
my-decks/
├── abrufen.toml
├── schemas/
│   └── abrufen.schema.json
└── decks/
    ├── _deck.yaml                           # root: true (no name -> omits "Decks::")
    └── leetcode/
        ├── _deck.yaml                       # name: "LeetCode", python stack, 4-facet defaults
        └── 01-arrays-and-hashing/
            ├── _deck.yaml                   # name: "01. Arrays & Hashing"
            ├── 00-arrays-and-hashing-overview.yaml
            ├── 01-contains-duplicate.yaml   # -> LeetCode::01. Arrays & Hashing::01. Contains Duplicate
            └── 02-valid-anagram.yaml        # -> LeetCode::01. Arrays & Hashing::02. Valid Anagram
```

### Discovery & Ordering Rules

- **Topic files:** Any regular `.yaml` or `.yml` file whose filename does **not** start with `.` or `_`.
- **Directory manifests:** Named strictly `_deck.yaml` with `kind: directory`.
- **Ignore files:** Directory walks automatically skip hidden files/folders and honor both `.gitignore` and `.abrufenignore` (symlinks are not followed).
- **Deterministic order:** Discovered files are sorted lexicographically by path. Prefixing filenames and `topic.name` with zero-padded numbers (`01-`, `02-`, ...) guarantees stable study order in Anki.
- **Upward inheritance:** When you run `abrufen` on a file or subdirectory (e.g., `abrufen lint decks/leetcode/01-arrays-and-hashing/`), Abrufen walks upward collecting `_deck.yaml` files until it hits a root boundary:
  1. A `_deck.yaml` declaring `directory.root: true`, **or**
  2. A directory containing `abrufen.toml` or `.git`.
  
  If a root directory omits `directory.name`, it contributes no segment to the Anki deck name. Non-root directories without `_deck.yaml` derive a Title-Cased segment from their folder name. Passing `--standalone` disables upward inheritance completely.
- **Overriding the deck path:** Set `topic.deck_override: "Custom::Deck::Path"` on any topic file to bypass folder-derived deck naming.

### `_deck.yaml` Reference

```yaml
# yaml-language-server: $schema=../schemas/abrufen.schema.json
schema_version: 1
kind: directory
directory:
  root: true                  # Optional (default: false). Stops upward inheritance.
  name: LeetCode              # Optional. Deck segment name (omit on root to hide folder name).
  description: Problem decks  # Optional human-readable description.
  stack:                      # Optional; shallow-merged downward to topics and cards.
    language: python
    framework: fastapi
    library: pydantic
    runtime: cpython
    version: "3.12"
  tags:                       # Optional; unioned downward to all descendant cards.
    - dsa
    - leetcode
defaults:                     # Optional; scalar fields override downward, tags take set union.
  type: basic
  content_format: markdown    # markdown (default) | html | plain
  code_language: python
  difficulty: medium          # easy | medium | hard
  status: active              # active (default) | draft | suspended
  mcq_shuffle: true           # default: true
  generate:                   # Default facets for leetcode cards
    - intuition
    - complexity
    - edge-cases
    - code
  tags:
    - review
build:                        # Optional; merged downward.
  anki_options_preset: Default
  mathjax: true               # default: true
  mermaid_render: svg         # none | svg (default) | png
  highlight_theme: github-dark
  custom_css_file: ./theme.css
  auto_tags:
    from_stack: true          # default: true  -> stack::<value>
    from_patterns: true       # default: true  -> pattern::<pattern>
    from_difficulty: true     # default: true  -> difficulty::<level>
    from_type: false          # default: false -> type::<card_type>
```

---

## Configuration (`abrufen.toml` & Environment Variables)

Configuration precedence (highest to lowest):

```text
CLI flags  >  Environment variables  >  abrufen.toml  >  Built-in defaults
```

Abrufen auto-discovers `abrufen.toml` by walking upward from the current working directory unless `-c/--config` or `ABRUFEN_CONFIG` is specified.

### Full `abrufen.toml` Example

```toml
[build]
output = "dist/all-decks.apkg"

[sync]
url = "http://127.0.0.1:8765"

[lint]
max_cards_per_topic = 100
strict = true
deny_warnings = false

# Override any lint rule by its kebab-case name:
# Allowed levels: "off" | "info" | "warning" | "error"
[lint.rules]
missing-card-id = "error"
draft-cards-present = "off"
cohesion-card-limit = "warning"
```

### Environment Variables

| Variable | Effect |
| :--- | :--- |
| `ABRUFEN_CONFIG` | Path to `abrufen.toml` (equivalent to `-c/--config`). |
| `ABRUFEN_STRICT` | Enable strict lint mode (`true`/`1`, equivalent to `--strict`). |
| `ABRUFEN_DENY_WARNINGS` | Fail with exit code `2` on warnings (`true`/`1`, equivalent to `--deny-warnings`). |
| `ABRUFEN_ANKICONNECT_URL` | AnkiConnect HTTP endpoint URL (default `http://127.0.0.1:8765`). |
| `ABRUFEN_ANKICONNECT_KEY` | Optional AnkiConnect API key sent in sync requests. |
| `NO_COLOR` | Disables ANSI color output when `--color auto` is active. |

---

## Authoring YAML Decks

### Editor Schema Validation & Autocomplete

Export the embedded JSON Schema (Draft 2020-12) to any directory:

```bash
abrufen schema export -o schemas/abrufen.schema.json
```

Add the `yaml-language-server` directive at line 1 of every YAML file (adjusting `../` to match depth) for real-time autocomplete and validation in VS Code, Neovim, Helix, and JetBrains IDEs:

```yaml
# yaml-language-server: $schema=../schemas/abrufen.schema.json
```

### Top-Level Document Fields

Every topic file (`kind: topic`, the default) requires `schema_version: 1`, `topic`, and `cards`:

```yaml
# yaml-language-server: $schema=../schemas/abrufen.schema.json
schema_version: 1
kind: topic                     # Optional (default: "topic")
defaults:                       # Optional topic-level overrides
  difficulty: medium
  code_language: python
build:                          # Optional topic-level build overrides
  mathjax: true
topic:
  id: lc.0001                   # Required. Unique logical ID across all loaded files.
  name: "03. Two Sum"           # Required. Leaf Anki subdeck name.
  summary: One-pass hash map.   # Optional short summary.
  deck_override: null           # Optional string to override folder-derived deck path.
  stack:                        # Optional; merged over ancestor _deck.yaml stack.
    language: python
  problem:                      # Optional; inherited by leetcode cards in this topic.
    number: 1
    title: Two Sum
    difficulty: easy
    platform: leetcode          # leetcode | codeforces | atcoder | neetcode | hackerrank | custom
    url: https://leetcode.com/problems/two-sum/
    companies: [Google, Meta]
    statement: Given an array of integers nums and an integer target...
    io_examples:
      - input: "nums = [2, 7, 11, 15], target = 9"
        output: "[0, 1]"
        explanation: nums[0] + nums[1] == 9.
  tags:
    - hash-map
  sources:
    - https://leetcode.com/problems/two-sum/
  related:                      # Optional logical IDs of related topics
    - lc.0217
cards:
  - id: core
    type: leetcode
    # ...
```

### Identifiers, References & Auto-Tags

| Concept | Pattern | Example | Purpose |
| :--- | :--- | :--- | :--- |
| `topic.id` (`LogicalId`) | `^[a-z0-9][a-z0-9._-]*$` | `lc.0001`, `go.channels` | Path-independent stable topic identity. |
| `card.id` (`LocalCardId`) | `^[a-zA-Z0-9_.-]+$` | `core`, `bug-hunt-1` | Stable note GUID (`<topic.id>::<card.id>`). Always set explicitly so reordering cards never resets Anki review history. |
| `card.related[]` | `<topic.id>` or `<topic.id>::<card.id>` | `lc.0217`, `lc.0001::core` | Cross-references validated by `W004` and exported by `abrufen inspect --format dot`. |
| `tags[]` / `patterns[]` | `^[a-zA-Z0-9_:.-]+$` | `topic::arrays-and-hashing` | Whitespace-free hierarchical Anki tags (`uniqueItems: true`). |

**Automatic tags** (controlled by `build.auto_tags`):
- `stack::<value>` from `stack.language`, `framework`, `library`, `runtime` (enabled by default).
- `pattern::<p>` from `leetcode` card `patterns[]` (enabled by default).
- `difficulty::<easy|medium|hard>` from `card.difficulty` $\to$ `defaults.difficulty` $\to$ `topic.problem.difficulty` (enabled by default).
- `type::<card_type>` (disabled by default).

### Card Lifecycle Statuses

| `status` | Behavior |
| :--- | :--- |
| `active` (default) | Compiled into normal Anki review queue. |
| `draft` | Excluded from `build` and `sync` unless `--include-drafts` is passed (automatically tagged `abrufen::draft`). |
| `suspended` | Compiled into `.apkg` / synced in Anki's suspended queue (`-1`), keeping progress intact without appearing in daily reviews. |

### Common Fields Available on Every Card

`id`, `type`, `status`, `difficulty`, `content_format`, `stack`, `tags`, `sources`, `media`, `related`, `hint` (rendered in a collapsible `<details>` block on the Front), `extra` (rendered on the Back).

---

### All 10 Card Types

#### 1. `basic` and `basic-reversed`

Standard front/back flashcard. `basic-reversed` generates two Anki cards from one note (Forward: Front $\to$ Back, Reverse: Back $\to$ Front).

```yaml
- id: python-hashing
  type: basic
  front: What is the average vs. worst-case lookup complexity of Python `dict`?
  back: "**Average:** $O(1)$ amortized. **Worst case:** $O(n)$ under hash collisions."
  hint: Think about open addressing and hash collisions.
  extra: Since Python 3.7, `dict` also preserves insertion order.
  sources:
    - https://wiki.python.org/moin/TimeComplexity
```

#### 2. `cloze`

Fill-in-the-blank card using 1-indexed Anki cloze deletions (`{{c1::...}}`, `{{c2::...}}`). Generates one Anki card per distinct cloze ordinal. Supports optional inline hints (`{{c1::answer::hint}}`).

```yaml
- id: box-formula
  type: cloze
  text: |
    In Valid Sudoku, cell `(r, c)` maps to 3x3 box index
    `{{c1::(r // 3) * 3 + (c // 3)::row-major formula}}`
    in the range `{{c2::0..8}}`.
  extra: Multiplying `r // 3` by 3 avoids diagonal collisions like `(0, 3)` vs. `(3, 0)`.
```

#### 3. `mcq`

Interactive multiple-choice card with clickable options, keyboard shortcuts (`1`–`9`), optional shuffling (`shuffle: true` by default), single or multiple correct answers (`selection: single | multiple`), per-option `why` feedback, and optional `code` context.

```yaml
- id: complexity-trap
  type: mcq
  selection: single       # single (default) | multiple
  shuffle: true           # default: true (inherits defaults.mcq_shuffle)
  prompt: Why must `counts = [0] * 26` be converted to `tuple(counts)` before indexing a Python `dict`?
  options:
    - text: Python `list` is mutable and unhashable (`TypeError`), whereas `tuple` is immutable and hashable.
      correct: true
      why: Dict keys require a stable `__hash__`; mutable containers set `__hash__ = None`.
    - text: Dictionaries reject keys longer than 16 elements unless they are tuples.
      correct: false
      why: Hashability depends on immutability, not length.
  explanation: Converting to `tuple(counts)` takes $O(26) = O(1)$ time and gives a collision-free key.
```

#### 4. `leetcode`

Structured algorithmic problem card. Each entry in `generate` (`[intuition, complexity, edge-cases, code]`; defaults to `[intuition]`) emits a dedicated Anki note:

| Facet | Front Prompt | Back Tiles |
| :--- | :--- | :--- |
| `intuition` | *What is the core intuition and approach?* | Patterns, Intuition, Approaches summary, Edge Cases |
| `complexity` | *Analyze time and space complexity.* | 4-column Approaches table (`Approach \| Time \| Space \| Notes`) |
| `edge-cases` | *List key edge cases, pitfalls, and follow-ups.* | Edge Cases, Pitfalls, Follow-Ups |
| `code` | *Write the reference implementation.* | Approach headers + syntax-highlighted implementations |

All facets display `problem.title` (with `#number` and difficulty badge), collapsible `problem.statement`, `io_examples` (with explanations), collapsible `hint`, `extra`, and clickable `sources`.

```yaml
- id: core
  type: leetcode
  generate: [intuition, complexity, edge-cases, code]
  patterns: [hash-map, complement-lookup]
  hint: Ask whether `target - nums[i]` was already seen at an earlier index.
  intuition: |
    Maintain `seen: dict[int, int]` mapping `value -> index` for indices strictly before `i`.
    Check `target - num in seen` **before** inserting `seen[num] = i`.
  approaches:
    - name: Brute Force
      time: $O(n^2)$
      space: $O(1)$
      notes: Checks every pair `(i, j)` with `j > i`.
      implementations:
        - lang: python
          title: Nested Loop Scan
          code: |
            def two_sum(nums: list[int], target: int) -> list[int]:
                for i in range(len(nums)):
                    for j in range(i + 1, len(nums)):
                        if nums[i] + nums[j] == target:
                            return [i, j]
                return []
    - name: One-Pass Hash Map (Optimal)
      time: $O(n)$
      space: $O(n)$
      notes: Single pass; check complement before insert prevents self-pairing.
      implementations:
        - lang: python
          title: One-Pass Complement Map
          code: |
            def two_sum(nums: list[int], target: int) -> list[int]:
                seen: dict[int, int] = {}
                for i, num in enumerate(nums):
                    comp = target - num
                    if comp in seen:
                        return [seen[comp], i]
                    seen[num] = i
                return []
  edge_cases:
    - Duplicate values forming the target (`[3, 3], target = 6` -> `[0, 1]`).
    - Negative numbers and zeros.
  pitfalls:
    - Inserting `seen[num] = i` before checking `comp in seen` pairs an element with itself.
  follow_ups:
    - "Two Sum II (sorted input): two pointers in $O(n)$ time and $O(1)$ space."
  extra: Overwriting duplicate keys is safe because the problem guarantees a unique solution.
```

#### 5. `code-output`

Predict the output of a code snippet, with an explanation and optional highlighted `gotcha`.

```yaml
- id: trace-aliasing
  type: code-output
  prompt: What does this snippet print?
  code:
    lang: python
    code: |
      buckets = [[]] * 3
      buckets[0].append(42)
      print(buckets)
  output: "[[42], [42], [42]]"
  explanation: List multiplication repeats references to the same inner `list` object.
  gotcha: Always allocate nested mutable lists via `[[] for _ in range(3)]`.
```

#### 6. `bug-hunt`

Displays buggy code on the Front; reveals the root cause, an **automatically generated unified diff**, fixed code, and explanation on the Back.

```yaml
- id: bug-hunt-self-pair
  type: bug-hunt
  prompt: Why does this fail on `[3, 2, 4], target = 6`?
  bad_code:
    lang: python
    code: |
      def two_sum(nums: list[int], target: int) -> list[int]:
          seen = {}
          for i, num in enumerate(nums):
              seen[num] = i
              if target - num in seen:
                  return [seen[target - num], i]
          return []
  good_code:
    lang: python
    code: |
      def two_sum(nums: list[int], target: int) -> list[int]:
          seen = {}
          for i, num in enumerate(nums):
              if target - num in seen:
                  return [seen[target - num], i]
              seen[num] = i
          return []
  bug: Inserting `seen[num] = i` before the lookup lets index `0` (`3`) pair with itself.
  explanation: Checking `target - num in seen` first guarantees `seen[comp] < i`.
```

#### 7. `api`

Documents a function, type, or CLI symbol with signature, usage guidance, examples, and alternatives. Set `bidirectional: true` to also generate a reverse recall card.

```yaml
- id: collections-counter
  type: api
  symbol: collections.Counter
  signature: Counter(iterable_or_mapping)
  summary: Dict subclass for counting hashable objects in $O(n)$ time.
  when_to_use:
    - Frequency counting for anagrams and top-k problems
    - Multiset intersection/union arithmetic
  code_examples:
    - lang: python
      code: |
        from collections import Counter
        counts = Counter("anagram")
  alternatives:
    - name: "[0] * 26 array"
      difference: Lower constant factor and $O(1)$ space when restricted to lowercase ASCII.
  bidirectional: true
```

#### 8. `comparison`

Renders a responsive side-by-side comparison table across `items` (columns) and `criteria` (rows). Each `criteria[].values` array must have the exact same length as `items`.

```yaml
- id: tradeoff
  type: comparison
  prompt: Compare approaches for Top K Frequent Elements.
  items:
    - Bucket Sort
    - Min-Heap (size $k$)
    - Quickselect
  criteria:
    - aspect: Time Complexity
      values: ['$O(n)$ worst-case', '$O(n \log k)$', '$O(n)$ avg / $O(n^2)$ worst']
    - aspect: Extra Space
      values: ['$O(n)$', '$O(n + k)$', '$O(n)$']
  explanation: Bucket sort guarantees $O(n)$ worst-case time because frequencies lie in $[1, n]$.
```

#### 9. `custom`

Maps arbitrary field names directly onto any custom Anki Note Type specified via `model` (or inherited `defaults.model`).

```yaml
- id: custom-card
  type: custom
  model: MyAnkiNoteType
  fields:
    Front: Custom front content
    Back: Custom back content
```

---

## Rich Content: Markdown, MathJax, Code Snippets & Media

### Markdown & Content Formats

Set `content_format` to `markdown` (default), `html`, or `plain`. Markdown supports CommonMark plus GFM tables, strikethrough, tasklists, and footnotes.

### MathJax

Enabled by default (`build.mathjax: true`). Both `$...$` / `$$...$$` and `\(...\)` / `\[...\]` delimiters are supported and normalized for Anki's MathJax renderer. Inline code spans (`` `$PATH` ``) and fenced code blocks are automatically shielded so literal `$` characters inside code are never misinterpreted as math.

### Inline vs. External Code Snippets

Every code field (`code`, `bad_code`, `good_code`, `code_examples[]`, `approaches[].implementations[]`) accepts **either** inline `code` **or** an external `file` path (relative to the YAML file):

```yaml
# Inline snippet
code:
  lang: python
  title: Optimal Solution
  code: |
    print("hello")
  notes: Runs in $O(1)$ time.
```

```yaml
# External file with line range (1-indexed, inclusive)
code:
  file: ./solutions/two_sum.py
  lines: "12-24"
```

```yaml
# External file with named region markers
# Supported comment prefixes: //, #, --, /*, <!--  (optional # before region/endregion)
code:
  file: ./solutions/two_sum.py
  region: optimal
```

Extracted snippets are automatically dedented and syntax-highlighted. By default, external paths cannot escape the workspace root unless `--allow-external-files` is passed.

### Media Assets & Custom CSS

- Attach images via `card.media` (`path`, `alt`, optional `occlusion: true`) or standard relative Markdown images (`![alt](./diagram.png)`). Local files are hashed and bundled deterministically into the `.apkg` archive; remote `http(s)://` URLs are left untouched.
- Customize card appearance via `build.custom_css_file: ./theme.css` (resolved relative to the YAML file that declares it).

---

## CLI Reference

### Global Options

| Flag | Description |
| :--- | :--- |
| `-c, --config <PATH>` | Path to `abrufen.toml` (auto-discovered upward if omitted; env `ABRUFEN_CONFIG`). |
| `--color <auto\|always\|never>` | ANSI color mode (default `auto`, respects `NO_COLOR`). |
| `-v, --verbose` | Increase diagnostic verbosity on `stderr` (shows `info` diagnostics like `W010`). |
| `-q, --quiet` | Suppress non-critical `stderr` output. |
| `-h, --help` / `-V, --version` | Show help or print version. |

### Exit Codes

| Code | Meaning |
| :--- | :--- |
| `0` | Success. |
| `1` | Runtime, I/O, packaging, or AnkiConnect error. |
| `2` | YAML syntax, JSON Schema (`E001`/`E002`), or lint failure. |
| `3` | CLI usage / invalid flag error. |

### Subcommands

#### `abrufen build <PATHS>...`
Compile topic YAML files or directories into a deterministic Anki `.apkg` package.

```bash
abrufen build decks/ -o dist/study.apkg --strict --deny-warnings
abrufen build decks/ --watch --include-drafts
abrufen build decks/ --timestamp now --print-output-path
```

Key flags: `-o/--output <PATH>`, `--timestamp <epoch|now>` (default `epoch` = `2020-01-01T00:00:00Z` for byte-identical builds), `--standalone`, `--include-drafts`, `--allow-external-files`, `--strict`, `--deny-warnings`, `--watch` (250ms debounce; ignores `.git`, `.abrufen-cache`, `dist`, `target`, `*.apkg`, and the output file), `--print-output-path`.

#### `abrufen lint <PATHS>...`
Validate YAML 1.2 syntax, JSON Schema v1 (with exact JSON Pointer violation paths), MCQ sanity, references, and cohesion rules.

```bash
abrufen lint --strict --deny-warnings decks/
abrufen lint decks/ --max-cards 50 --format json
abrufen lint decks/ --format sarif > abrufen.sarif
```

Key flags: `--strict`, `--deny-warnings`, `--max-cards <N>`, `--format <text|json|sarif>`, `--standalone`.

#### `abrufen inspect <PATHS>...`
Inspect resolved deck hierarchy, active/draft/suspended card counts, card-type breakdown, and `related` references.

```bash
abrufen inspect decks/
abrufen inspect decks/ --format json
abrufen inspect decks/ --format dot | dot -Tsvg -o graph.svg
```

Key flags: `--format <table|json|dot>`, `--standalone`.

#### `abrufen preview <PATHS>...`
Compile topics and preview generated Anki notes (deck, note type, canonical key, tags, and rendered fields) without writing an `.apkg` file.

```bash
abrufen preview decks/ --format text
abrufen preview decks/ --format json --include-drafts
abrufen preview decks/ --format html -o preview.html
```

Key flags: `--format <text|json|html>`, `-o/--output <PATH>`, `--standalone`, `--include-drafts`, `--allow-external-files`.

#### `abrufen sync <PATHS>...`
Compile and sync incremental updates directly to Anki Desktop via AnkiConnect.

```bash
abrufen sync decks/ --dry-run
abrufen sync decks/ --url http://127.0.0.1:8765
abrufen sync decks/ --prune --format json
```

Key flags: `--url <URL>`, `--dry-run`, `--prune` (deletes orphaned notes from Anki), `--include-drafts`, `--format <text|json>`.

#### `abrufen init [DIR]`
Scaffold a new deck repository (`abrufen.toml`, `decks/_deck.yaml`, `decks/starter.yaml`).

```bash
abrufen init my-decks --template leetcode   # general (default) | leetcode | minimal
```

#### `abrufen schema export`
Export the embedded JSON Schema Draft 2020-12 file (`-o/--output <PATH>`, or `stdout` if omitted).

#### `abrufen completions <SHELL>`
Generate shell completions for `bash`, `zsh`, `fish`, `powershell`, or `elvish`.

---

## Linter Rules Reference

Any rule can be overridden in `abrufen.toml` under `[lint.rules]` using its kebab-case **Rule Name** (`off`, `info`, `warning`, or `error`).

### Errors (Default: `error`, exit code `2`)

| Code | Rule Name | Description |
| :--- | :--- | :--- |
| `E001` | `yaml-syntax` | Invalid YAML 1.2 syntax or type mismatch. |
| `E002` | `schema-violation` | Fails Abrufen Schema v1 validation (reports exact JSON Pointer path and message) or wrong `kind`. |
| `E003` | `duplicate-topic-id` | Two loaded topic files declare the same `topic.id`. |
| `E004` | `duplicate-card-id` | Two cards in the same topic file share a local `card.id`. |
| `E005` | `missing-code-region` | External snippet `region` is missing, duplicated, or unclosed. |
| `E006` | `invalid-code-source` | External snippet `file` is missing, non-UTF-8, escapes workspace root, or has out-of-range `lines`. |
| `E007` | `missing-media-asset` | Referenced media asset or `custom_css_file` does not exist or escapes workspace root. |
| `E008` | `missing-card-type` | Card omits `type` and inherits no `defaults.type`. |
| `E009` | `comparison-arity-mismatch` | A `comparison` criterion's `values.len()` does not match `items.len()`. |
| `E010` | `mcq-single-multiple-correct` | Single-selection MCQ has more than one `correct: true` option. |
| `E011` | `mcq-no-correct-option` | MCQ has zero `correct: true` options. |
| `E012` | `mcq-too-few-options` | MCQ has fewer than 2 options. |
| `E013` | `mcq-duplicate-option` | MCQ contains duplicate option text (after whitespace normalization). |
| `E014` | `missing-custom-model` | `custom` card has neither `card.model` nor inherited `defaults.model`. |
| `E015` | `invalid-card-fields` | Resolved card is missing required type-specific fields or includes incompatible fields. |

### Warnings & Info (`W001`–`W010`)

| Code | Rule Name | Default | Description |
| :--- | :--- | :--- | :--- |
| `W001` | `mcq-positional-shuffle` | `warning` (`error` in `--strict`) | Shuffled MCQ option contains positional wording (`"all of the above"`, `"Option A"`, etc.). |
| `W002` | `cohesion-card-limit` | `warning` (opt-in / `--strict`) | Topic exceeds `max_cards_per_topic` (default: `100`). |
| `W003` | `cohesion-mixed-stacks` | `warning` (opt-in / `--strict`) | Topic mixes 2+ distinct card-level `stack` overrides. |
| `W004` | `unresolved-related-id` | `warning` | `related` references an unknown `topic.id` or `topic.id::card.id` (skipped under `--standalone`). |
| `W005` | `leetcode-missing-problem` | `warning` | `leetcode` card defines neither `card.problem` nor `topic.problem`. |
| `W006` | `missing-card-id` | `warning` | Card omits `id` (makes Anki GUIDs fragile if cards are reordered). |
| `W007` | `empty-topic-cards` | `warning` | Topic has an empty `cards` list. |
| `W008` | `mcq-multiple-single-correct` | `warning` | `selection: multiple` MCQ has only 1 correct option. |
| `W009` | `cloze-nonsequential-index` | `warning` | `cloze` card has non-contiguous deletion indices (e.g., `c1` and `c3` without `c2`). |
| `W010` | `draft-cards-present` | `info` | Topic contains `status: draft` cards (shown with `--verbose`). |

---

## Live Sync with Anki Desktop (AnkiConnect)

1. Install the **AnkiConnect** add-on in Anki Desktop (`Tools -> Add-ons -> Get Add-ons...`, code `2055492159`) and restart Anki.
2. Keep Anki Desktop open. If you configured an API key in AnkiConnect, export `ABRUFEN_ANKICONNECT_KEY`.
3. Preview the sync plan without modifying your collection:

   ```bash
   abrufen sync decks/ --dry-run
   ```

4. Apply incremental adds and updates (existing review scheduling is preserved as long as `topic.id` and `card.id` stay unchanged):

   ```bash
   abrufen sync decks/
   ```

5. Optionally remove notes that were deleted from your YAML files:

   ```bash
   abrufen sync decks/ --prune
   ```

---

## YAML Gotchas & Troubleshooting

- **Standalone `Yes` / `No`:** Always quote `"Yes"` and `"No"` in string fields (e.g., comparison cells), or YAML parsers may interpret them as booleans and trigger `E002`.
- **Scalars starting with backticks:** A plain YAML scalar cannot start with `` ` ``. Wrap inline code strings in single quotes (`why: '`set(nums)` runs in $O(1)$.'`) or use a block scalar (`|`).
- **Colons inside plain scalars:** A `: ` sequence inside an unquoted string is parsed as a nested mapping. Quote the string or use a block scalar (`|`).
- **MathJax backslashes (`\log`, `\times`, `\le`, `\neq`):** Never put LaTeX backslashes inside double-quoted YAML strings (`"..."`)—use block scalars (`|`) or single quotes (`'...'`) so YAML does not treat `\t`/`\n`/`\l` as escape sequences.
- **Debugging schema errors:** Run `abrufen lint decks/`—every `E002` error prints the exact JSON Pointer path (e.g., `/cards/2/options/0`) and constraint message.

---

## CI & Automation Examples

### GitHub Actions (Lint + SARIF Upload + Deterministic `.apkg` Artifact)

```yaml
name: Build Decks
on: [push, pull_request]

jobs:
  decks:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: cachix/install-nix-action@v30
      - name: Lint decks (SARIF)
        run: nix run . -- lint --strict --deny-warnings --format sarif decks/ > abrufen.sarif
      - name: Build deterministic .apkg
        run: nix run . -- build --strict --deny-warnings decks/ -o dist/all-decks.apkg
      - uses: actions/upload-artifact@v4
        with:
          name: anki-decks
          path: dist/all-decks.apkg
```
