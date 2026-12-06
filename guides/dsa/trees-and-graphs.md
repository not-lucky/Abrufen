# DSA Topic Guide: Trees & Graphs

Authoring guide for Trees, Binary Search Trees, and Graphs decks (`decks/leetcode/07-trees/`, `decks/leetcode/11-graphs/`, `decks/leetcode/12-advanced-graphs/`). Covers traversal invariants, cycle detection, topological ordering, Disjoint Set Union (DSU), shortest paths, and minimum spanning trees.

---

## 1. Core Patterns & Cue-to-Technique Mapping

| Problem Signal / Cue | Canonical Pattern | Typical Complexity | Canonical Problems |
| --- | --- | --- | --- |
| *"Sorted order of BST / $k$-th smallest"* | **In-Order DFS** (Left → Node → Right) | $O(n)$ or $O(h + k)$ time, $O(h)$ space | Validate BST (#98), Kth Smallest in BST (#230) |
| *"Subtree height, diameter, max path sum, LCA"* | **Post-Order DFS** (aggregate children → return to parent) | $O(n)$ time, $O(h)$ space | Diameter (#543), Max Path Sum (#124), LCA (#236) |
| *"Level-by-level / right side view / min depth"* | **BFS with Level Snapshot** (`for _ in range(len(q))`) | $O(n)$ time, $O(w)$ space ($w \le n/2$) | Level Order (#102), Right Side View (#199) |
| *"Shortest path in unweighted graph / grid"* | **BFS** (mark visited **on enqueue**, not pop) | $O(V + E)$ time, $O(V)$ space | Word Ladder (#127), Rotting Oranges (#994) |
| *"Detect cycle in undirected graph / connected components"* | **DFS with `parent` check** or **Union-Find** | $O(V + E)$ or $O(E \cdot \alpha(V))$ | Graph Valid Tree (#261), Redundant Connection (#684) |
| *"Course prerequisites / detect cycle in directed graph"* | **Kahn's BFS (in-degree)** or **3-Color DFS** | $O(V + E)$ time, $O(V + E)$ space | Course Schedule (#207), Course Schedule II (#210) |
| *"Shortest path, non-negative edge weights"* | **Dijkstra's Algorithm** (min-heap + lazy stale skip) | $O((V + E) \log V)$ time, $O(V + E)$ space | Network Delay Time (#743) |
| *"Shortest path, negative weights or at most $k$ stops"* | **Bellman-Ford** (relax all edges $V-1$ or $k+1$ times) | $O(V \cdot E)$ or $O(k \cdot E)$ time | Cheapest Flights Within K Stops (#787) |
| *"Minimum cost to connect all nodes"* | **Kruskal's (Sort + DSU)** or **Prim's (Min-Heap)** | $O(E \log E)$ time | Min Cost to Connect All Points (#1584) |

---

## 2. Must-Cover Mechanisms & Invariants

### Tree DFS: Pre-Order, In-Order, Post-Order
- **Pre-order (Top-Down):** Pass accumulated state *down* to children (e.g., `low, high` bounds in Validate BST, path sum so far, tree serialization).
- **In-order:** Visits BST nodes in strictly non-decreasing order; iterative template uses an explicit stack (`while curr: push & go left; pop; visit; curr = curr.right`).
- **Post-order (Bottom-Up):** Children report local info *up* to parent. Always distinguish **return value to parent** (single downward branch, e.g., `node.val + max(left, right)`) from **global candidate updated at node** (split path passing through `node`, e.g., `node.val + left + right`).
- **Space complexity trap:** Recursive DFS uses $O(h)$ call-stack space, which is $O(\log n)$ for balanced trees and **$O(n)$ worst-case** for skewed trees.

### BFS: Level-Order & Unweighted Shortest Path
- **First-discovery optimality:** In an unweighted graph, BFS explores vertices in non-decreasing distance order from the source(s). The first time a node is enqueued is guaranteed to be via a shortest path.
- **Multi-source BFS:** Push *all* initial sources at distance `0` into the queue before starting (e.g., all rotting oranges or all gates in Walls and Gates) rather than running separate BFS per source ($O(V + E)$ vs. $O(S(V + E))$).
- **Mark visited on enqueue, NEVER on pop:** Marking on pop allows the same node to be enqueued multiple times by neighbors on the same frontier, causing duplicate work and exponential blowup on grids.

### Cycle Detection: Undirected vs. Directed Graphs
- **Undirected graph:** A back-edge to a visited neighbor `nbr != parent` indicates a cycle. (2-state `visited` set suffices.)
- **Directed graph:** A 2-state `visited` set **fails** on diamond DAGs (`A -> B`, `A -> C`, `B -> D`, `C -> D` visits `D` twice with no cycle). Must use **3-color DFS**:
  - `0` (White / unvisited)
  - `1` (Gray / currently on active recursion stack — encountering a Gray node = **cycle**)
  - `2` (Black / completely explored — encountering a Black node = safe cross/forward edge)

### Topological Sort: Kahn's Algorithm vs. 3-Color DFS
- **Kahn's (BFS):** Compute `indegree[v]` for all nodes, enqueue all nodes with `indegree == 0`, pop `u`, append to order, decrement `indegree[v]` for each neighbor `v`, enqueue when `indegree[v] == 0`. Cycle exists iff `len(order) < V`.
- **3-Color DFS:** Append `u` to `postorder` after exploring all neighbors (when marking Black); reverse `postorder` at the end.

### Union-Find (Disjoint Set Union)
- **Two optimizations required together for $O(\alpha(n))$ amortized:**
  1. **Path compression** in `find(x)`: `parent[x] = find(parent[x])` (or path halving iteratively).
  2. **Union by rank / size** in `union(a, b)`: attach smaller tree under larger tree's root.
- Path compression alone gives $O(\log n)$ amortized; union by rank alone gives $O(\log n)$ worst-case; **both together** give $O(\alpha(n))$ amortized per op (effectively constant, $\alpha(n) \le 4$).

### Shortest Paths & MST: Dijkstra vs. Bellman-Ford vs. Kruskal/Prim
- **Dijkstra's greedy invariant:** Once a vertex `u` is popped from the min-heap with its minimum distance `d`, no future path can shorten `dist[u]` **because all edge weights are $\ge 0$**. Negative edges break this invariant!
- **Lazy stale-entry check:** In Python (`heapq` has no decrease-key), push `(new_dist, v)` on relaxation and discard stale pops via `if d > dist[u]: continue`.
- **Bellman-Ford ($k$-stops nuance):** In Cheapest Flights Within $K$ Stops, relax into a **copy** `tmp = dist[:]` per round so a single round cannot chain multiple edges. Negative cycle exists iff an edge still relaxes on iteration $V$.
- **MST choice:** Kruskal's ($O(E \log E)$, sort edges + DSU) excels on sparse graphs; Prim's ($O(E \log V)$ with heap, $O(V^2)$ with array) excels on dense graphs ($E \approx V^2$).

---

## 3. Classic `bug-hunt` Catalog

| Bug ID Pattern | Failing Code Pattern | Counterexample | Root Cause & Fix |
| --- | --- | --- | --- |
| `bug-bst-local-check` | Checking only `node.left.val < node.val < node.right.val` | `[5, 1, 7, null, null, 3, 8]` | `3` is `< 7` locally but `< 5` in root's right subtree! Fix: pass `(low, high)` bounds top-down. |
| `bug-bfs-mark-on-pop` | Adding `node` to `visited` after `q.popleft()` | Grid with multiple paths to `(r, c)` | Same cell enqueued multiple times before first pop → TLE/MLE. Fix: mark `visited` immediately when enqueuing. |
| `bug-directed-2color` | Using single `visited` set for directed cycle detection | Diamond DAG `0->1, 0->2, 1->3, 2->3` | Reports false cycle when reaching `3` via `2`. Fix: 3-color states (`visiting` vs. `visited`). |
| `bug-dijkstra-negative` | Running Dijkstra on graph with negative edge | `0->1 (2), 0->2 (5), 2->1 (-4)` | Finalizes `dist[1] = 2` before exploring `0->2->1 = 1`. Fix: use Bellman-Ford. |
| `bug-bf-in-place-k-stops` | Updating `dist[v]` in-place during $k$-stops Bellman-Ford | `0->1->2`, `k = 0` (1 edge max) | Propagates 2 hops in round 1. Fix: read from `dist`, write into `tmp = dist[:]`, then swap. |
| `bug-max-path-returns-split` | Returning `node.val + left + right` to parent in Binary Tree Max Path Sum | Any branching tree | A path cannot fork at a child and continue to the parent. Fix: update global `best` with split, return `node.val + max(left, right)`. |
| `bug-dsu-missing-root-assign` | `parent[a] = b` instead of `parent[find(a)] = find(b)` | Union `(1,2)`, `(2,3)`, `(1,4)` | Detaches `a` from its existing root, corrupting components. Fix: always link roots `ra, rb = find(a), find(b)`. |

---

## 4. Recommended `comparison` & `mcq` Themes

- **Comparisons:**
  - DFS vs. BFS (data structure, shortest path?, space complexity on balanced tree vs. skewed tree, best use cases).
  - Undirected Cycle Detection (DFS + parent vs. DSU) vs. Directed Cycle Detection (Kahn's BFS vs. 3-Color DFS).
  - Shortest Path Algorithms: BFS vs. 0-1 BFS (deque) vs. Dijkstra vs. Bellman-Ford vs. Floyd-Warshall (weights, complexity, negative cycles).
  - Kruskal's vs. Prim's MST (strategy, data structure, sparse vs. dense complexity).
- **MCQ Traps:**
  - *"In a complete binary tree of $n$ nodes, what is the worst-case auxiliary space of BFS vs. recursive DFS?"* (BFS: $O(n)$ due to last level $\approx n/2$; DFS: $O(\log n)$).
  - *"What is the worst-case auxiliary space of recursive DFS on a general binary tree of $n$ nodes?"* ($O(n)$ on a degenerate/skewed tree).
  - *"In Dijkstra with a binary heap and lazy deletion, why is the complexity $O((V + E) \log V)$ instead of $O((V + E) \log E)$?"* (Since $E \le V^2$, $\log E \le 2 \log V = O(\log V)$).
