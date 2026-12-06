# Verification, Runtime Testing & QA Playbook

Run every applicable check in this playbook after final deck edits before committing or reporting completion.

---

## 1. Core CLI & DevShell Commands

If `abrufen` is not already installed on `PATH`, **download the prebuilt release binary from GitHub Releases (`https://github.com/not-lucky/Abrufen/releases/`) into `~/.local/bin/abrufen` instead of compiling from source with `cargo`**:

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
  mkdir -p "$HOME/.cache/tmp" "$HOME/.local/bin"
  WORK_DIR="$(mktemp -d "$HOME/.cache/tmp/abrufen-dl.XXXXXX")"
  trap 'rm -rf "$WORK_DIR"' EXIT

  curl -fsSL -o "${WORK_DIR}/${ARCHIVE}" "${BASE_URL}/${ARCHIVE}"
  curl -fsSL -o "${WORK_DIR}/SHA256SUMS.txt" "${BASE_URL}/SHA256SUMS.txt"
  (cd "$WORK_DIR" && awk -v f="$ARCHIVE" '$2 == f' SHA256SUMS.txt | sha256sum -c -)
  tar -xzf "${WORK_DIR}/${ARCHIVE}" -C "$HOME/.local/bin" --strip-components=1 "${PKG}/abrufen"
  chmod +x "$HOME/.local/bin/abrufen"
)
export PATH="$HOME/.local/bin:$PATH"
```

Run `abrufen` directly from `~/.local/bin/abrufen` (or inside `nix develop -c ...` when using the Nix DevShell for `yamllint` and other tools):

```bash
# 1. Strict schema + lint validation across all decks (0 errors, 0 warnings)
nix develop -c ./target/debug/abrufen lint --strict --deny-warnings decks/

# 1b. Isolated single-file lint during parallel authoring (skips W004 cross-file links)
nix develop -c ./target/debug/abrufen lint --strict --deny-warnings --standalone decks/<path>/<file>.yaml

# 2. YAML 1.2 formatting lint (.yamllint.yml)
nix develop -c yamllint decks/

# 3. Inspect resolved Anki deck hierarchy, active/draft counts, and tags
nix develop -c ./target/debug/abrufen inspect decks/

# 4. Deterministic .apkg build (updates dist/all-decks.apkg)
nix develop -c ./target/debug/abrufen build --strict --deny-warnings decks/

# 5. Preview AnkiConnect sync plan without mutating Anki (optional)
nix develop -c ./target/debug/abrufen sync decks/ --dry-run
```

---

## 2. Automated Static Hygiene Checks

Run these quick checks across newly added or modified deck directories before committing:

```bash
# Catch literal double-quotes inside single-quoted YAML strings (e.g., '"Yes"' -> renders visible quotes)
grep -rn "'\"" decks/<subject>/ || echo "OK: no literal double-quotes in single-quoted scalars"

# Catch opening OR closing triple-brace cloze collisions (e.g., {{{c1::...}}} or {{c1::{ target }}})
grep -rnE "(\{\{\{c[0-9]|\}\}\})" decks/<subject>/ || echo "OK: no triple-brace cloze collisions"

# Catch empty cloze deletions (e.g., {{c2::}})
grep -rnE "\{\{c[0-9]+::\}\}" decks/<subject>/ || echo "OK: no empty cloze deletions"

# Catch quadrupled single quotes or escaped backticks inside literal block scalars
grep -rn "''''" decks/<subject>/ || echo "OK: no quadrupled quotes in block scalars"
grep -rn '\\`' decks/<subject>/ || echo "OK: no escaped backticks in block scalars"
```

Run this Python audit to catch dead `comparison` rows (identical values across all columns), cloze syntax traps, and skewed difficulty calibration:

```bash
python3 - << 'EOF'
import collections, glob, re, yaml

files = sorted(glob.glob("decks/<subject>/*/[0-9]*.yaml"))
diffs, dead_rows, cloze_bugs = collections.Counter(), [], []
for path in files:
    data = yaml.safe_load(open(path))
    default_d = data.get("defaults", {}).get("difficulty", "medium")
    for c in data["cards"]:
        cid = f"{path}::{c['id']}"
        diffs[c.get("difficulty", default_d)] += 1
        if c["type"] == "comparison":
            for r in c["criteria"]:
                if len(set(r["values"])) == 1:
                    dead_rows.append(f"{cid} -> {r['aspect']}")
        if c["type"] == "cloze":
            t = c["text"]
            if re.search(r"\{\{c\d+::\}\}", t) or "}}}" in t or "{{{c" in t:
                cloze_bugs.append(cid)

print("Difficulties:", dict(diffs.most_common()))
print("Dead comparison rows:", dead_rows)
print("Cloze rendering bugs:", cloze_bugs)
assert not dead_rows and not cloze_bugs
EOF
```

---

## 3. Runtime Code Verification Scripts

### JavaScript / Node.js (`code-output` verification)
Run standalone JS `code-output` snippets through `node` and verify exact stdout (or expected thrown error):

```bash
python3 - << 'EOF'
import glob, subprocess, yaml

files = sorted(glob.glob("decks/<subject>/*/[0-9]*.yaml"))
skip = ["import ", "require(", "useState", "useEffect", "axios", "express", "mongoose", "app.", "res.", "req.", "<div", "<li", "<form", "<p", "<h1", "document.", "window.", "fetch(", "XMLHttpRequest", "ReactDOM"]

tested, passed = 0, 0
for path in files:
    data = yaml.safe_load(open(path))
    for c in data["cards"]:
        if c.get("type") == "code-output" and c["code"].get("lang") == "javascript":
            code = c["code"].get("code", "")
            if "console.log" in code and not any(tok in code for tok in skip):
                tested += 1
                res = subprocess.run(["node", "-e", code], capture_output=True, text=True, timeout=5)
                actual = res.stdout.strip()
                expected = str(c["output"]).strip()
                if res.returncode == 0 and actual == expected:
                    passed += 1
                else:
                    print(f"CHECK {path}::{c['id']}\n  expected: {expected!r}\n  stdout:   {actual!r}\n  stderr:   {res.stderr.splitlines()[-1] if res.stderr else ''!r}")
print(f"Verified {passed}/{tested} standalone JS snippets")
EOF
```

### Python (`leetcode`, `code-output`, and `bug-hunt` verification)
For Python decks (e.g., `decks/leetcode/`), execute:
1. Every `approaches[].implementations` snippet against `topic.problem.io_examples` plus edge cases (empty/single/duplicate/negative inputs).
2. Every `code-output` snippet verifying `stdout` matches `output` verbatim.
3. Every `bug-hunt` snippet verifying `bad_code` reproduces the stated failure on a concrete input while `good_code` passes.

---

## 4. Fast Remediation Playbook (`E001`–`W013`)

| Code | Typical Cause | Fix |
| --- | --- | --- |
| `E001` | Unquoted `: `, leading `` ` ``/`#`, or `\t`/`\l` inside `"..."` | Switch to literal block `|` or `'...'` |
| `E002` | Unknown field (`additionalProperties: false`) or bad ID/tag regex | Check `schemas/abrufen.schema.json`; remove whitespace from tags |
| `E003` / `E004` | Duplicate `topic.id` or `card.id` | Make IDs globally/locally unique without renaming pre-existing synced IDs |
| `E009` | `comparison` row has wrong number of values | Match `criteria[].values.length == items.length` |
| `E015` | Foreign field on wrong card type (e.g., `front` on `mcq`) | Keep only schema-permitted fields for that `type` |
| `W001` | `"All of the above"` / `"Option B"` in shuffled `mcq` | Rewrite option as self-contained statement (or set `shuffle: false` only if order is intrinsic) |
| `W002` | `> 100` cards in one topic file | Split into two cohesive subtopic files under the same `_deck.yaml` |
| `W003` | `>= 2` distinct card-level `stack` overrides in one file | Hoist shared `stack` to `_deck.yaml` or `topic.stack` |
| `W004` | Broken `related` ID | Verify target `topic.id` exists across `decks/` |
| `W009` / `W012` | Gap in cloze indices or `> 5` distinct clozes | Renumber sequentially `c1..cN` and cap at 1–3 coupled deletions per card |
| `W011` | Near-duplicate prompt (`>= 0.85` Jaccard) in same topic | Merge duplicates or sharpen each prompt's distinct angle |
| `W013` | Unrecognized `CodeSnippet.lang` token | Use standard `syntect` token (`javascript`, `python`, `rust`, `bash`, `json`, `css`, `html`, `http`, `toml`) |

---

## 5. Incremental Git & Spiegel Sync Hygiene

When working in a Git-synced workspace (e.g., `spiegel` with `git_sync=true`):
1. Commit `_deck.yaml` manifests and each completed subpart (or part) as small, discrete local commits.
2. Push immediately after each commit (`spiegel push-commits`) instead of batching all changes until the end.
3. Verify `git status` is clean and `dist/all-decks.apkg` builds cleanly after the final edit.
