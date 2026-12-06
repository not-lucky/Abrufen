# DSA Topic Guide: Two Pointers & Sliding Window

Authoring guide for Two Pointers and Sliding Window decks (`decks/leetcode/02-two-pointers/`, `decks/leetcode/03-sliding-window/`). Focuses on pointer movement proofs, monotonicity invariants, duplicate skipping, and amortized linear-time analysis.

---

## 1. Core Patterns & Cue-to-Technique Mapping

| Problem Signal / Cue | Canonical Pattern | Typical Complexity | Canonical Problems |
| --- | --- | --- | --- |
| *"Sorted array, pair sum / palindrome / container area"* | **Opposite-Ends Two Pointers** (`l = 0, r = n - 1`) | $O(n)$ time, $O(1)$ space | Valid Palindrome (#125), Two Sum II (#167), Container With Most Water (#11), Trapping Rain Water (#42) |
| *"Unique triplets / $k$-tuples summing to target"* | **Sort + Anchor + Opposite-Ends + Duplicate Skipping** | $O(n^{k-1})$ time, $O(1)$–$O(n)$ aux space | 3Sum (#15), 4Sum (#18) |
| *"Cycle detection / midpoint / in-place dedup or partition"* | **Same-Direction Fast & Slow Pointers** | $O(n)$ time, $O(1)$ space | Linked List Cycle (#141), Remove Duplicates (#26), Move Zeroes (#283) |
| *"Subarray/substring of exact size $k$"* | **Fixed-Size Sliding Window** (add `r`, drop `r - k`) | $O(n)$ time, $O(k)$ or $O(1)$ space | Permutation in String (#567), Max Average Subarray (#643) |
| *"Longest / shortest contiguous subarray satisfying condition"* | **Variable-Size Sliding Window** (expand `r`, shrink `l`) | $O(n)$ amortized time, $O(|\Sigma|)$ space | Longest Substring Without Repeating (#3), Min Window Substring (#76), Longest Repeating Char Replacement (#424) |
| *"Max or min of every window of size $k$"* | **Monotonic Deque** (decreasing for max, increasing for min) | $O(n)$ amortized time, $O(k)$ space | Sliding Window Maximum (#239) |

---

## 2. Must-Cover Mechanisms & Invariants

### Opposite-Ends Sorted Scans & Greedy Pruning Proofs
- **Why moving only one pointer never misses the optimum:**
  - *Two Sum II:* If `nums[l] + nums[r] < target`, every pair `(l, j)` with `j < r` is even smaller, so `l` can be safely discarded (`l += 1`). Symmetrically for `> target` (`r -= 1`).
  - *Container With Most Water:* Area is `(r - l) * min(h[l], h[r])`. Moving the **taller** wall can only decrease width while keeping `min` capped at the shorter wall—so only moving the **shorter** wall can possibly improve area.
  - *Trapping Rain Water:* Water at a pointer is `max_side - h[ptr]` whenever that side's running max is the smaller of `(left_max, right_max)`, because the opposite side guarantees a wall at least as tall.

### Duplicate Skipping in 3Sum / kSum
- **Three distinct skip points** (critical `cloze` + `bug-hunt` material):
  1. **Outer anchor:** `if i > 0 and nums[i] == nums[i - 1]: continue` (use `i - 1`, never `i + 1`, or you skip valid triplets like `[-1, -1, 2]`).
  2. **Early termination:** Since `nums` is sorted, if `nums[i] > 0` (for target `0`), `break` immediately.
  3. **Inner pointers after a match:** Advance `l += 1` (and `r -= 1`), then skip duplicates: `while l < r and nums[l] == nums[l - 1]: l += 1`.

### Fast & Slow Pointers
- **Read/write partition invariant:** `slow` marks the end of the valid prefix `[0..slow-1]`; `fast` scans every element `0..n-1`. When `nums[fast]` qualifies, write `nums[slow] = nums[fast]; slow += 1`.
- **Floyd's Cycle Detection:** Fast moves 2 steps, slow moves 1. Once they meet inside a cycle of length $C$, resetting one pointer to `head` and advancing both 1 step at a time meets at the cycle entry because $d(\text{head}, \text{entry}) \equiv d(\text{meeting}, \text{entry}) \pmod C$.

### Fixed vs. Variable Sliding Window & Shrink-Until-Valid Invariant
- **Precondition for variable sliding window:** The validity predicate must be **monotonic** under expansion/contraction (e.g., all numbers non-negative for subarray sum $\ge S$, or character frequencies). If negative numbers are present in Subarray Sum Equals $K$ (#560), sliding window breaks—use **Prefix Sum + Hash Map** instead!
- **Two canonical variable-window templates** (drill the difference via `comparison` and `cloze`):
  - **Longest valid window:** Expand `r`; `while` window is **invalid**, shrink `l += 1`; update `ans = max(ans, r - l + 1)` *after* the `while` loop (when window is valid).
  - **Shortest valid window (e.g., Minimum Window Substring):** Expand `r`; `while` window is **valid**, update `ans = min(ans, r - l + 1)` *inside* the `while` loop, then shrink `l += 1`.
- **O(1) `have == need` counter trick:** Instead of scanning a 26/128-entry frequency map on every step ($O(|\Sigma| \cdot n)$), maintain `have` (number of distinct chars meeting their required count) and `need` (number of distinct required chars). Update `have` only when a char's count crosses the exact threshold `== req[c]` (on expand) or drops below `< req[c]` (on shrink).
- **Amortized $O(n)$ proof:** Both `l` and `r` move strictly rightward from `0` to `n - 1`. Each element enters the window once and leaves at most once → $\le 2n$ pointer moves despite the nested `while` loop.

### Monotonic Deque (Sliding Window Maximum)
- **Store indices, not values:** Storing indices lets you both compare `nums[dq[-1]] <= nums[r]` and evict expired front elements when `dq[0] <= r - k` (or `dq[0] < r - k + 1`).
- **Monotonic invariant:** `dq` holds indices in strictly increasing index order and strictly decreasing value order (`nums[dq[0]]` is always the window maximum). Any older element $\le \text{nums}[r]$ can never be the max of any future window containing `r`, so pop it from the back.
- **Amortized $O(n)$ proof:** Each index is appended once and popped at most once (from either front or back).

---

## 3. Classic `bug-hunt` Catalog

| Bug ID Pattern | Failing Code Pattern | Counterexample | Root Cause & Fix |
| --- | --- | --- | --- |
| `bug-3sum-skip-next` | `if nums[i] == nums[i + 1]: continue` | `[-1, -1, 2]` | Skips the first `-1`, missing `[-1, -1, 2]`. Fix: `if i > 0 and nums[i] == nums[i - 1]: continue`. |
| `bug-3sum-no-inner-advance` | Matching triplet records answer without advancing `l`/`r` | `[-1, 0, 1]` | Infinite loop. Fix: increment `l += 1` (and `r -= 1`), then skip duplicates while `l < r`. |
| `bug-window-negatives` | Variable sliding window for Subarray Sum $= k$ | `nums = [1, -1, 1], k = 1` | Negative values break monotonicity; shrinking `l` can *increase* sum. Fix: Prefix Sum + Hash Map. |
| `bug-min-window-update-outside` | Updating `best` *after* `while have == need:` | `s = "ADOBECODEBANC", t = "ABC"` | Window is already invalid once `while` exits. Fix: record `best` *inside* the `while` loop before shrinking `l`. |
| `bug-last-seen-backward-jump` | `l = last_seen[ch] + 1` without `max(l, ...)` | `s = "abba"` | At the second `'a'`, `last_seen['a'] + 1 == 1 < l == 2`, jumping `l` *backward* and including `"bb"`. Fix: `l = max(l, last_seen[ch] + 1)`. |
| `bug-deque-stores-values` | Storing `nums[r]` instead of index `r` in monotonic deque | `nums = [1, 3, 1, 2, 0, 5], k = 3` | Cannot reliably distinguish expired duplicate values at the window front. Fix: store indices and evict when `dq[0] <= r - k`. |
| `bug-char-replace-maxf-recompute` | Recomputing `max(count.values())` or failing to explain lazy `maxf` | `s = "AABABBA", k = 1` | Not a correctness bug if recomputed, but $O(26n)$ vs. lazy `maxf` $O(n)$—great `mcq` on *why* `maxf` never needs to decrease (window size only grows when a larger `maxf` is found). |

---

## 4. Recommended `comparison` & `mcq` Themes

- **Comparisons:**
  - Sliding Window vs. Prefix Sum + Hash Map (handles negatives?, space, problem types).
  - Longest-Valid Window vs. Shortest-Valid Window template (shrink condition, where `ans` updates, monotonic direction).
  - Sliding Window Max: Brute Force $O(nk)$ vs. Max-Heap with Lazy Deletion $O(n \log n)$ vs. Monotonic Deque $O(n)$.
- **MCQ Traps:**
  - *"Why doesn't `max_freq` need to be decremented when shrinking `l` in Longest Repeating Character Replacement (#424)?"*
  - *"Which problem CANNOT be solved with a variable sliding window and requires Prefix Sum + Hash Map?"* (Subarray sum with negative numbers).
  - *"In 3Sum, why is the optimal time $O(n^2)$ instead of $O(n \log n)$?"* (Sorting is $O(n \log n)$, dominated by $n$ opposite-ends linear scans).
