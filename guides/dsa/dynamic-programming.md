# DSA Topic Guide: Dynamic Programming

Authoring guide for 1D DP, 2D DP, Knapsack, Interval DP, and Subsequence DP decks (`decks/leetcode/13-1d-dp/`, `decks/leetcode/14-2d-dp/`). Emphasizes the 5-step DP formulation discipline: state, recurrence, base cases, evaluation order, and space optimization.

---

## 1. Core Patterns & Cue-to-Technique Mapping

| Problem Signal / Cue | Canonical DP Family | Typical State & Complexity | Canonical Problems |
| --- | --- | --- | --- |
| *"Ways to reach step $n$ / max non-adjacent sum"* | **Linear 1D DP** | `dp[i]` from `dp[i-1]`, `dp[i-2]`; $O(n)$ time, $O(1)$ rolled space | Climbing Stairs (#70), House Robber (#198) |
| *"Pick subset of items (each $\le 1$ time) to hit capacity $W$"* | **0/1 Knapsack** | `dp[i][w]` or 1D `dp[w]` iterated **backward**; $O(nW)$ | Partition Equal Subset Sum (#416), Target Sum (#494) |
| *"Unlimited copies of items to make amount $W$"* | **Unbounded Knapsack** | 1D `dp[w]` iterated **forward**; $O(nW)$ | Coin Change (#322), Coin Change II (#518) |
| *"Compare/align two strings $s$ and $t$"* | **2D Grid / LCS / Edit Distance** | `dp[i][j]` over prefixes `s[:i], t[:j]`; $O(nm)$ time, $O(\min(n,m))$ rolled | LCS (#1143), Edit Distance (#72), Distinct Subsequences (#115) |
| *"Longest strictly increasing subsequence"* | **LIS DP** / **Patience Sorting** | $O(n^2)$ DP (`dp[i] = 1 + max dp[j]`) or $O(n \log n)$ tails + `bisect_left` | Longest Increasing Subsequence (#300) |
| *"Optimal split/merge of contiguous subarray `[l..r]`"* | **Interval DP** | `dp[l][r]` iterating by **length** `len = 2..n`; $O(n^3)$ time, $O(n^2)$ space | Burst Balloons (#312), Matrix Chain Mult. |
| *"Buy/sell stock with cooldown / $k$ transactions / fee"* | **State-Machine DP** | `dp[i][state]` (`hold`, `sold`, `rest`); $O(n)$ time, $O(1)$ space | Best Time to Buy & Sell with Cooldown (#309) |
| *"Subset / permutation over $n \le 20$ elements"* | **Bitmask DP** | `dp[mask][last]`; $O(2^n \cdot n^2)$ time | Traveling Salesman, Partition to K Equal Subsets (#698) |

---

## 2. Must-Cover Mechanisms & Invariants

### Identifying DP vs. Greedy vs. Divide & Conquer
- **Two mandatory DP properties** (drill via `basic` / `cloze`):
  1. **Optimal substructure:** An optimal solution to a problem can be constructed from optimal solutions to its subproblems.
  2. **Overlapping subproblems:** The naive recursion recomputes the same subproblem states exponentially many times (distinguishes DP from Divide & Conquer like Merge Sort, whose subproblems are disjoint).
- **DP vs. Greedy:** Greedy commits to a locally optimal choice without reconsidering; DP evaluates all choices when local optimality can fail (e.g., Coin Change with coins `[1, 3, 4]` and amount `6`: greedy picks `4+1+1` (3 coins), DP picks `3+3` (2 coins)).

### The 5-Step DP Formulation Framework
Every DP problem deck should explicitly test all five steps via dedicated cards:
1. **State Definition:** Exact English meaning of `dp[i]` or `dp[i][j]` (e.g., *"length of LCS of `s[:i]` and `t[:j]`"* or *"length of LIS **ending at** index `i`"*). Ambiguous state definitions are the #1 cause of broken recurrences.
2. **Transition Recurrence:** How `dp[state]` derives from strictly smaller subproblems (include/exclude, match/mismatch, split point `k`).
3. **Base Cases & Sentinel Values:** Empty prefix `dp[0][*]`, unreachable sentinel `float('inf')` (for min) vs. `float('-inf')` (for max) vs. `0` (for counts).
4. **Topological Evaluation Order:** Bottom-up loops must compute every dependency *before* it is read:
   - Prefix DP: `i` increasing, `j` increasing.
   - Suffix DP: `i` decreasing.
   - Interval DP: outer loop on interval length `L = 1..n` (or `l` decreasing, `r` increasing).
5. **Space Optimization (Rolling Array):** When `dp[i]` depends only on `dp[i-1]` (or `dp[i-1]` and `dp[i-2]`), reduce 2D $O(nm)$ → 1D $O(m)$ or 1D $O(n)$ → $O(1)$ scalars.

### Top-Down Memoization vs. Bottom-Up Tabulation
- **Top-Down (`@lru_cache` / `memo` dict):** Natural recursive translation, visits only reachable states, no manual topological order needed; risks Python recursion limit (`sys.getrecursionlimit() == 1000`) and function-call/hash overhead.
- **Bottom-Up (Iterative table):** No recursion-stack risk, cache-friendly contiguous arrays, enables rolling-array space optimization; computes all table states even if some are unreachable.

### Crucial Loop-Order Invariants (Knapsack & Combinations vs. Permutations)
These are gold-standard `cloze`, `code-output`, and `bug-hunt` cards:
- **0/1 Knapsack (1D space):** Inner capacity loop MUST run **backward** (`for w in range(W, weight - 1, -1)`). Iterating forward reuses the updated `dp[w - weight]` from the *current* item, silently turning 0/1 Knapsack into Unbounded Knapsack!
- **Unbounded Knapsack (1D space):** Inner capacity loop runs **forward** (`for w in range(weight, W + 1)`) so the current item *can* be reused.
- **Coin Change II (Combinations) vs. Combination Sum IV (Permutations):**
  - **Combinations (order doesn't matter, `[1, 2] == [2, 1]`):** Outer loop = `coins`, inner loop = `amount`.
  - **Permutations (order matters, `[1, 2] != [2, 1]`):** Outer loop = `amount`, inner loop = `coins`.

### LIS $O(n \log n)$ Patience Sorting Caveat
- The `tails` array maintains: `tails[k]` = smallest possible tail value of any strictly increasing subsequence of length `k + 1`.
- **Key trap:** `len(tails)` is the exact LIS length, **but `tails` itself is NOT necessarily a valid subsequence** (e.g., for `[10, 9, 2, 5, 3, 7, 101, 18]`, replacing `5` with `3` overwrites a later element's predecessor). Use `bisect_left` for strictly increasing (`<`) and `bisect_right` for non-decreasing (`<=`).

---

## 3. Classic `bug-hunt` Catalog

| Bug ID Pattern | Failing Code Pattern | Counterexample | Root Cause & Fix |
| --- | --- | --- | --- |
| `bug-01-knapsack-forward-loop` | `for w in range(num, target + 1): dp[w] \|= dp[w - num]` | `nums = [1, 2, 5], target = 4` | Forward loop reuses `2` twice (`2 + 2 = 4`), returning `True` when no subset sums to `4`. Fix: iterate `range(target, num - 1, -1)`. |
| `bug-coin-change-perm-vs-comb` | Outer loop `amount`, inner loop `coins` for Coin Change II | `coins = [1, 2], amount = 3` | Counts `[1, 2]` and `[2, 1]` separately (returns `3` instead of `2`). Fix: outer loop `coins`, inner loop `amount`. |
| `bug-lcs-rolled-diag-overwrite` | Updating `dp[j]` in 1D LCS without saving old `dp[j-1]` (`prev_diag`) | `s = "aaa", t = "aa"` | Reading overwritten `dp[j-1]` matches the same char twice in one row. Fix: track `prev_diag` before overwriting `dp[j]`. |
| `bug-interval-dp-wrong-order` | `for l in range(n): for r in range(l, n):` when `dp[l][r]` reads `dp[l+1][r-1]` | Any string length $\ge 3$ | `dp[l+1][r-1]` hasn't been computed yet (still `0`). Fix: loop by interval length `L = 2..n` or `l` descending. |
| `bug-lis-bisect-right` | Using `bisect_right` instead of `bisect_left` for strictly increasing LIS | `[2, 2, 2]` | Appends duplicate `2`s, returning `3` instead of `1`. Fix: `bisect_left` replaces equal elements. |
| `bug-memo-zero-falsy` | `if memo[i]: return memo[i]` when `0` is a valid answer | Coin Change / House Robber with `0`s | Recomputes states whose valid answer is `0`, degrading to exponential time! Fix: `if i in memo:` or initialize sentinel `-1`/`None`. |
| `bug-word-break-greedy` | Greedily matching longest/shortest prefix instead of DP | `s = "cars", wordDict = ["car", "ca", "rs"]` | Greedy takes `"car"`, gets stuck on `"s"`. Fix: `dp[i] = any(dp[j] and s[j:i] in word_set)`. |

---

## 4. Recommended `comparison` & `mcq` Themes

- **Comparisons:**
  - Top-Down Memoization vs. Bottom-Up Tabulation (stack risk, unreachable states, space optimization, debugging ease).
  - 0/1 Knapsack vs. Unbounded Knapsack (1D loop direction, item reuse, recurrence).
  - Coin Change II (Combinations) vs. Combination Sum IV (Permutations) (loop nesting order, example count on `coins=[1,2], amount=3`).
  - LIS $O(n^2)$ DP vs. $O(n \log n)$ Patience Sorting (time, space, reconstructing actual sequence).
- **MCQ Traps:**
  - *"Why does Coin Change with `[1, 3, 4]` and `amount = 6` defeat a greedy algorithm?"*
  - *"In 0/1 Knapsack with 1D space optimization, what happens if the inner capacity loop runs from `weight` up to `W`?"*
  - *"What is the exact meaning of `tails` in $O(n \log n)$ LIS, and why can't you simply return `tails` as the subsequence?"*
