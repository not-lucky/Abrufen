# Language Guide: Python

Authoring guide for Python internals, data model, standard library, and concurrency decks (`decks/python/<topic>.yaml`, `topic.id: py.<slug>`). Python looks deceptively simple on the surface, so high-signal decks target **aliasing/mutability traps, exact CPython complexities, late-binding closures, generator semantics, and GIL vs. `asyncio` vs. multiprocessing**.

---

## 1. Core Domains & Card Type Mapping

| Domain | High-Signal Concepts to Drill | Best Card Types |
| --- | --- | --- |
| **Object Model, Mutability & Aliasing** | Names bind to objects (pass-by-object-reference), `is` vs. `==`, mutable default arguments, shallow copy (`list.copy()`, `[:]`, `[[]] * n`) vs. `copy.deepcopy`, `+=` on `list` (in-place `__iadd__`) vs. `tuple` (rebind) | `code-output`, `bug-hunt`, `basic` |
| **Hashing & `dict`/`set` Internals** | Open addressing + compact dict (insertion-ordered since Python 3.7), hashability contract (`a == b => hash(a) == hash(b)`), `True == 1` / `1 == 1.0` key collision, why mutating a key breaks lookup | `code-output`, `mcq`, `cloze` |
| **Stdlib Complexities (`collections`, `heapq`, `bisect`, `itertools`)** | `list` vs. `deque` (`pop(0)` $O(n)$ vs. `popleft()` $O(1)$), `heapq` (min-heap only, `heapify` $O(n)$ vs. $n$ pushes $O(n \log n)$), `bisect_left` vs. `bisect_right`, `Counter.most_common(k)` $O(n \log k)$, `defaultdict` vs. `dict.setdefault` | `api`, `comparison`, `mcq` |
| **Generators & Lazy Evaluation** | `yield` / `yield from`, generator exhaustion (single-use!), generator expressions vs. list comprehensions (memory $O(1)$ vs. $O(n)$), `itertools.islice` / `chain` / `groupby` (requires pre-sorted input!) | `code-output`, `bug-hunt`, `comparison` |
| **Closures & Scoping (LEGB)** | LEGB lookup (Local → Enclosing → Global → Built-in), `UnboundLocalError` on assignment in inner scope, `nonlocal` vs. `global`, **late-binding closure trap** in loops | `code-output`, `bug-hunt`, `cloze` |
| **Decorators & Context Managers** | `@functools.wraps(fn)` preserving `__name__`/`__doc__`, parameterized decorators (3 nested levels), `__enter__`/`__exit__` (returning truthy suppresses exceptions!), `@contextlib.contextmanager` (`try/finally` around `yield`) | `bug-hunt`, `code-output`, `api` |
| **Concurrency: GIL vs. `asyncio` vs. Multiprocessing** | CPython GIL (1 thread executes Python bytecode at a time; released on I/O & C extensions like NumPy), `threading` (I/O-bound) vs. `asyncio` (high-concurrency cooperative I/O) vs. `multiprocessing` (CPU-bound), blocking event loop with `time.sleep` | `comparison`, `mcq`, `bug-hunt` |

---

## 2. Must-Cover Mechanisms & Complexities

### CPython Container Complexities (`cloze` & `mcq` anchors)
- `list`: index/append/pop-end $O(1)$ amortized; `insert(0, x)` / `pop(0)` / `x in list` **$O(n)$**; slice `a[i:j]` $O(j - i)$.
- `collections.deque`: `append`, `appendleft`, `pop`, `popleft` **$O(1)$**; random index `dq[i]` **$O(n)$** (doubly linked list of blocks).
- `dict` / `set`: lookup, insert, delete **$O(1)$ average**, $O(n)$ worst-case; insertion order preserved in `dict` (guaranteed by language spec since 3.7), **not** guaranteed in `set`.
- `heapq`: `heappush` / `heappop` $O(\log n)$; **`heapify(xs)` is $O(n)$** (Floyd's bottom-up sift-down), NOT $O(n \log n)$; `nlargest(k, xs)` is $O(n \log k)$.
- `str` concatenation: `s += ch` in a loop is $O(n^2)$ worst-case (immutable strings); use `''.join(parts)` for guaranteed $O(n)$.

### Hashing Contract & Surprising Key Collisions
- **Contract:** If `a == b`, then `hash(a) == hash(b)` MUST hold (contrapositive: different hashes guarantee inequality, same hash triggers `==` check).
- **Numeric/bool collision (`code-output`):** `{True: "a", 1: "b", 1.0: "c"}` has length **1** and evaluates to `{True: "c"}` because `True == 1 == 1.0` and `hash(True) == hash(1) == hash(1.0) == 1` (dict keeps the *first* key object and overwrites the *value*).
- **Custom class trap:** Defining `__eq__` on a class automatically sets `__hash__ = None` (making instances unhashable) unless you explicitly define `__hash__`.

### Closures & Late Binding
- Python closures capture **variables (cells) by reference**, not values at function-definition time:
  ```python
  funcs = [lambda: i for i in range(3)]
  [f() for f in funcs]  # [2, 2, 2], NOT [0, 1, 2]!
  ```
- **Fix:** Bind current value via default argument `lambda i=i: i` or `functools.partial`.

### `itertools.groupby` Trap
- Unlike SQL `GROUP BY`, `itertools.groupby(iterable, key=...)` only groups **consecutive** equal keys! Always sort by `key` first if you want global grouping.

### Concurrency Decision Rules
- **CPU-bound pure Python:** `multiprocessing` (or `ProcessPoolExecutor`, or C/Rust extension releasing the GIL). `threading` and `asyncio` do **not** speed up pure-Python CPU loops under the GIL.
- **I/O-bound (tens to hundreds of blocking calls / sync libraries):** `threading` (`ThreadPoolExecutor`) — GIL is released during socket/file I/O.
- **High-concurrency I/O (thousands of sockets/HTTP streams with async libraries):** `asyncio` — single-threaded cooperative multitasking, low per-task memory, zero race conditions between `await` points, but **one blocking call (`time.sleep`, sync DB driver) stalls the entire event loop**.

---

## 3. Classic `bug-hunt` & `code-output` Catalog

| Card Type & ID | Failing / Tricky Pattern | Concrete Output / Failure | Root Cause & Fix |
| --- | --- | --- | --- |
| `bug-hunt` `bug-mutable-default` | `def add(x, acc=[]): acc.append(x); return acc` | `add(1) -> [1]`, `add(2) -> [1, 2]` | Default argument is evaluated **once** at `def` time, shared across calls. Fix: `acc=None` → `if acc is None: acc = []`. |
| `bug-hunt` `bug-shallow-matrix` | `grid = [[0] * 3] * 3; grid[0][0] = 1` | `[[1, 0, 0], [1, 0, 0], [1, 0, 0]]` | Outer `* 3` copies references to the same inner list. Fix: `[[0] * 3 for _ in range(3)]`. |
| `bug-hunt` `bug-late-binding` | `callbacks = [lambda: i for i in range(4)]` | All callbacks return `3` | Closures look up `i` when called, after loop ends. Fix: `lambda i=i: i`. |
| `bug-hunt` `bug-mutate-while-iter` | `for x in nums: if x % 2 == 0: nums.remove(x)` | On `[2, 4, 6]`, skips `4` and leaves `[4]` | Removing shifts subsequent elements left while index advances. Fix: list comprehension `[x for x in nums if x % 2 != 0]`. |
| `bug-hunt` `bug-asyncio-blocking-sleep` | `async def worker(): time.sleep(1)` inside `asyncio.gather(...)` | Runs sequentially (3s for 3 tasks instead of 1s) | `time.sleep` blocks the event-loop thread. Fix: `await asyncio.sleep(1)` (or `asyncio.to_thread`). |
| `bug-hunt` `bug-groupby-unsorted` | `groupby(['a', 'b', 'a'])` | Produces **3** groups (`'a'`, `'b'`, `'a'`) instead of 2 | `groupby` only collapses adjacent runs. Fix: sort first or use `defaultdict(list)`. |
| `code-output` `trace-tuple-iadd` | `t = ([1],); t[0] += [2]` | Raises `TypeError`, **yet `t` is now `([1, 2],)`!** | `list.__iadd__` mutates `[1]` in place, then tuple item assignment fails. |
| `code-output` `trace-gen-exhaustion` | `g = (x * 2 for x in range(3)); list(g), list(g)` | `([0, 2, 4], [])` | Generators are single-pass iterators; second consumption yields empty. |
| `code-output` `trace-dict-bool-int` | `len({True: 1, 1: 2, 1.0: 3})` | `1` (key stays `True`, value becomes `3`) | `True == 1 == 1.0` and all share hash `1`. |
| `code-output` `trace-int-div-neg` | `-7 // 2` vs. `int(-7 / 2)` | `-4` vs. `-3` | Python `//` floors toward $-\infty$; `int(a / b)` truncates toward `0` (critical in LeetCode Eval RPN #150!). |

---

## 4. Recommended `comparison` Matrices

- **`list` vs. `tuple` vs. `deque` vs. `set`:** Mutability, hashability, `pop(0)` / `popleft()`, membership `x in c`, memory overhead.
- **`threading` vs. `asyncio` vs. `multiprocessing`:** Affected by GIL?, concurrency model, memory overhead, best workload, biggest pitfall.
- **Generator Expression vs. List Comprehension:** Evaluation strategy, memory usage, reusable?, supports indexing/`len()`?
- **`defaultdict(list)` vs. `dict.setdefault(k, [])`:** Allocates unused `[]` on every hit? (Yes for `setdefault`!), mutates dict on read? (Yes for `defaultdict` on `d[missing]`!).
