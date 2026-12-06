# DSA Topic Guide: Arrays & Hashing

Authoring guide for `decks/leetcode/01-arrays-and-hashing/` and related hashing/array problem decks. Covers the core techniques, invariants, complexity traps, and high-value card patterns for this topic.

---

## 1. Core Patterns & Cue-to-Technique Mapping

Use this table to drive `basic-reversed` cue cards and section overview `comparison` matrices:

| Problem Signal / Cue | Canonical Pattern | Typical Complexity | Canonical Problems |
| --- | --- | --- | --- |
| *"Any duplicate exists?"* / membership test | **Hash Set** (`seen = set()`) | $O(n)$ time, $O(n)$ space | Contains Duplicate (#217) |
| *"Two elements sum to target"* (unsorted) | **One-Pass Complement Hash Map** (`val -> idx`) | $O(n)$ time, $O(n)$ space | Two Sum (#1) |
| *"Same character counts"* (lowercase ASCII) | **Fixed-Size 26-Slot Frequency Array** | $O(n)$ time, $O(1)$ space | Valid Anagram (#242) |
| *"Same character counts"* (Unicode / arbitrary) | **Dynamic Hash Map / `Counter`** | $O(n)$ time, $O(k)$ space ($k$ distinct) | Valid Anagram follow-up |
| *"Group equivalent items"* | **Canonical Key Hash Map** (`tuple(counts)` or `sorted`) | $O(n \cdot m)$ (count) vs. $O(n \cdot m \log m)$ (sort) | Group Anagrams (#49) |
| *"Top $k$ most frequent"* without $O(n \log n)$ sort | **Frequency Bucket Array** (`buckets[freq]`) | $O(n)$ time, $O(n)$ space | Top K Frequent Elements (#347) |
| *"Lossless encode/decode arbitrary strings"* | **Length-Prefix Framing** (`f"{len(s)}#{s}"`) | $O(L)$ time, $O(L)$ space | Encode and Decode Strings (#271) |
| *"Product/aggregate excluding self, no division"* | **Prefix & Suffix Two-Pass Accumulation** | $O(n)$ time, $O(1)$ aux space | Product of Array Except Self (#238) |
| *"Validate 2D rows, cols, and sub-boxes"* | **Box Index `(r // 3) * 3 + (c // 3)`** + Sets or Bitmasks | $O(N^2)$ time, $O(N)$–$O(N^2)$ space | Valid Sudoku (#36) |
| *"Longest consecutive run in unsorted array"* | **Hash Set + Sequence-Start Guard (`x - 1 not in s`)** | $O(n)$ amortized time, $O(n)$ space | Longest Consecutive Sequence (#128) |

---

## 2. Must-Cover Mechanisms & Invariants

Every Arrays & Hashing deck should drill these non-obvious invariants via `cloze` and `basic` cards:

### Hash Sets & Complement Maps
- **Insert-after-lookup invariant:** In One-Pass Two Sum, check `target - num in seen` *before* writing `seen[num] = i`. This guarantees distinct indices (`j < i`), preventing self-reuse on `target = 2 * num` while still matching duplicate values at distinct indices (`[3, 3], target = 6`).
- **Hash table complexity nuance:** Average lookup/insert is $O(1)$, but worst-case under adversarial collisions is $O(n)$ per operation ($O(n^2)$ total). Python mitigates hash-flooding via randomized `PYTHONHASHSEED` (SipHash for strings/bytes).

### Canonical Keys & Fixed-Alphabet vs. Unicode
- **Tuple-of-26-counts vs. sorted string:** For $n$ strings of max length $m$ over `'a'..'z'`, `tuple(count)` builds a key in $O(m)$ time (total $O(n \cdot m)$), beating `''.join(sorted(s))` at $O(n \cdot m \log m)$.
- **Hashability rule in Python:** Dict keys must be immutable/hashable (`tuple`, `str`, `frozenset`), never `list` or `dict`.
- **Fixed alphabet vs. Unicode:** A 26-int array is $O(1)$ auxiliary space *only* when the alphabet is bounded (lowercase ASCII). For full Unicode, switch to `Counter` / `dict` with $O(\min(n, |\Sigma|))$ space.

### Frequency Buckets (Bucket Sort by Count)
- **Bound invariant:** In an array of length $n$, no element's frequency can exceed $n$. Allocate `buckets = [[] for _ in range(n + 1)]` (size $n + 1$, indices `0..n`), place each unique value into `buckets[freq]`, and scan from `n` down to `1` until $k$ elements are collected.
- **Why it beats a heap:** Min-heap of size $k$ takes $O(n \log k)$; frequency buckets take strict $O(n)$ time because the sum of bucket lengths across all indices is $u \le n$.

### Length-Prefix Framing
- **Why delimiter escaping is fragile:** Splitting on `,` or `#` fails when strings contain the delimiter or are empty (`""`). Prefixing each string with `<length>#<payload>` (e.g., `0#` for `""`, `3#a#b` for `"a#b"`) makes decoding unambiguous in one pass: read digits until `#`, parse `length`, slice `s[j+1 : j+1+length]`, and jump the cursor past the payload.

### Prefix & Suffix Passes
- **Zero-handling without division:** Division (`total_prod // nums[i]`) breaks when `nums` contains one `0` (special case) or two+ `0`s (all zeros). Prefix/suffix passes naturally produce exact products for 0, 1, or many zeros without branching.
- **$O(1)$ auxiliary space trick:** Store prefix products directly in the output array `res`, then sweep right-to-left with a single scalar `suffix = 1`, updating `res[i] *= suffix; suffix *= nums[i]`. (Always clarify: output array does not count as auxiliary space per standard LeetCode convention, though total space is $O(n)$.)

### 2D Box Indexing & Bitmasks
- **3×3 Sudoku box formula:** `box_id = (r // 3) * 3 + (c // 3)` (maps `(r, c)` to `0..8`) or tuple key `(r // 3, c // 3)`.
- **Bitmask optimization:** Represent digits `1..9` as bits `1 << (d - 1)` in three 9-element integer arrays (`rows[9]`, `cols[9]`, `boxes[9]`). Duplicate check is `(mask & bit) != 0`; mark with `mask |= bit`. Cuts per-cell overhead to constant-time bitwise ops.

### Sequence-Start Amortized $O(n)$
- **Invariant:** Convert `nums` to `num_set = set(nums)`. Only start counting upward (`while curr + 1 in num_set`) when **`num - 1 not in num_set`** (i.e., `num` is the true start of a maximal consecutive run).
- **Amortized proof:** Every element in `num_set` is visited at most **twice**—once by the outer loop over `num_set`, and at most once by the inner `while` loop (only when its run's unique starter triggers). Total work is $O(n)$, not $O(n^2)$.

---

## 3. Classic `bug-hunt` Catalog for Arrays & Hashing

Prioritize these proven, high-frequency failure modes:

| Bug ID Pattern | Failing Code Pattern | Concrete Counterexample | Root Cause & Fix |
| --- | --- | --- | --- |
| `bug-shallow-buckets` | `buckets = [[]] * (n + 1)` | `nums = [1, 1, 2], k = 1` | All `n + 1` slots alias the **same** list object; appending to `buckets[2]` mutates every bucket. Fix: `[[] for _ in range(n + 1)]`. |
| `bug-iter-nums-not-set` | `for num in nums:` in Longest Consecutive Sequence | `nums = [0]*10000 + [1, 2, ..., 10000]` | Duplicate sequence starts re-trigger the inner `while` loop, degrading $O(n)$ to $O(n^2)$! Fix: iterate `for num in num_set:`. |
| `bug-self-reuse` | `seen[num] = i` *before* `if target - num in seen:` | `nums = [3, 2, 4], target = 6` | Returns `[0, 0]` because `3` matches itself. Fix: check complement before inserting. |
| `bug-unhashable-key` | `groups[count].append(s)` where `count = [0] * 26` | `strs = ["eat", "tea"]` | `TypeError: unhashable type: 'list'`. Fix: `groups[tuple(count)].append(s)`. |
| `bug-single-digit-len` | `length = int(s[i])` in Decode Strings | `["abcdefghij"]` (length 10) | Fails for strings with length $\ge 10$ (multi-digit length prefix). Fix: scan `j` until `s[j] == '#'` and parse `int(s[i:j])`. |
| `bug-prefix-overwrite` | Updating `nums[i]` in-place during prefix pass | `[1, 2, 3, 4]` | Corrupts original values needed for the suffix pass. Fix: write prefixes into separate `res` array while reading untouched `nums`. |
| `bug-box-formula` | `(r // 3) + (c // 3)` instead of `(r // 3) * 3 + (c // 3)` | Cells `(0, 3)` and `(3, 0)` | Maps distinct boxes `(0, 1)` and `(1, 0)` to the same ID `1`, causing false duplicate conflicts. |
| `bug-bucket-off-by-one` | `buckets = [[] for _ in range(n)]` | `nums = [5, 5, 5], k = 1` | `freq == n == 3` raises `IndexError`. Fix: allocate `n + 1` buckets. |

---

## 4. Recommended `comparison` & `mcq` Themes

- **Comparisons:**
  - Sorting vs. Hash Set vs. Fixed-Size Array (time, auxiliary space, mutates input?, Unicode support).
  - Top-$k$ Frequent: Full Sort $O(n \log n)$ vs. Min-Heap $O(n \log k)$ vs. Quickselect $O(n)$ avg / $O(n^2)$ worst vs. Bucket Sort $O(n)$ worst.
  - Group Anagrams: Sorted-String Key $O(n \cdot m \log m)$ vs. 26-Count Tuple Key $O(n \cdot m)$.
- **MCQ Complexity Traps:**
  - *"Why is Longest Consecutive Sequence $O(n)$ despite a `while` loop nested inside a `for` loop?"*
  - *"What is the time complexity of `tuple(count)` over 26 letters across $n$ strings of max length $m$?"* ($O(n \cdot (m + 26)) = O(n \cdot m)$, not $O(n \cdot m \log m)$).
  - *"Why does `len(nums) != len(set(nums))` have the same worst-case time as an early-exit loop, yet worse best-case performance?"* (Builds the full set even when `nums[0] == nums[1]`).
