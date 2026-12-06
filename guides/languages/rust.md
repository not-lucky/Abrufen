# Language Guide: Rust

Authoring guide for Rust language, ownership, traits, smart pointers, and concurrency decks (`decks/rust/<topic>.yaml`, `topic.id: rust.<slug>`). Rust decks should lean heavily on **`bug-hunt`** (borrow-checker & lifetime violations), **`code-output`** (move/drop order, pattern matching, interior mutability), **`api`** (stdlib combinators & smart pointers), and **`comparison`** (pointer/dispatch trade-offs).

---

## 1. Core Domains & Card Type Mapping

| Domain | High-Signal Concepts to Drill | Best Card Types |
| --- | --- | --- |
| **Ownership & Move Semantics** | Move vs. `Copy` vs. `Clone`, partial moves out of structs/tuples, RAII drop order (LIFO within scope; struct fields in declaration order) | `code-output`, `bug-hunt`, `cloze` |
| **Borrowing & Lifetimes** | Aliasing XOR Mutability (`&T` many OR `&mut T` one), Non-Lexical Lifetimes (NLL), reborrowing, lifetime elision rules (3 rules), `'static` vs. `T: 'static`, variance | `bug-hunt`, `cloze`, `mcq` |
| **`Option` & `Result` Error Handling** | `?` operator + `From` conversion, `map` vs. `and_then` vs. `unwrap_or_else` (lazy vs. eager!), `ok_or_else`, `thiserror` (libs) vs. `anyhow` (apps) | `api`, `bug-hunt`, `comparison` |
| **Traits, Generics & Dispatch** | Monomorphization (static dispatch `impl Trait` / `T: Trait`) vs. trait objects (`dyn Trait` vtable), object safety rules, orphan rule, associated types vs. generic type params | `comparison`, `mcq`, `basic` |
| **Smart Pointers & Interior Mutability** | `Box<T>`, `Rc<T>`, `Arc<T>`, `Cell<T>` (`Copy`), `RefCell<T>` (runtime borrow panic), `Mutex<T>` / `RwLock<T>`, `Weak<T>` breaking reference cycles | `comparison`, `bug-hunt`, `code-output` |
| **Iterators & Zero-Cost Abstractions** | Laziness (nothing runs without a consumer), `iter()` vs. `iter_mut()` vs. `into_iter()`, `collect::<Result<Vec<_>, _>>()`, `fold` vs. `reduce`, `flat_map` | `api`, `code-output`, `cloze` |
| **Concurrency, `Send`/`Sync` & Async** | `Send` (safe to transfer ownership across threads) vs. `Sync` (`&T: Send`), why `Rc` is `!Send` & `!Sync`, why `RefCell` is `Send` (if `T: Send`) but `!Sync`, holding `std::sync::MutexGuard` across `.await`, cancellation safety | `mcq`, `bug-hunt`, `comparison` |

---

## 2. Must-Cover Invariants & Subtle Distinctions

### Ownership, Borrowing & Drop Order
- **Drop order (`code-output` gold):**
  - Local variables drop in **reverse declaration order** (LIFO) at the end of their scope.
  - Struct fields and tuple elements drop in **declaration order** (top-to-bottom / left-to-right), *after* the struct's own `Drop::drop(&mut self)` runs.
  - Shadowed variables (`let x = ...; let x = ...;`) do **not** drop immediately on shadowing—they drop at scope exit!
- **Lifetime elision rules (`cloze`):**
  1. Each elided input reference gets its own distinct lifetime parameter.
  2. If there is exactly **one** input lifetime, it is assigned to all elided output lifetimes.
  3. If one input is `&self` or `&mut self`, `self`'s lifetime is assigned to all elided output lifetimes.
- **`T: 'static` misconception (`mcq` trap):** `T: 'static` does **not** mean "lives forever in read-only memory"—it means `T` contains **no non-`'static` borrowed references** (so an owned `String` or `Vec<i32>` satisfies `T: 'static`, whereas `&'a str` does not unless `'a = 'static`).

### Error Handling & Combinators
- **Eager vs. Lazy evaluation (`bug-hunt` / `code-output`):**
  - `opt.unwrap_or(expensive())` **always** calls `expensive()`, even when `opt` is `Some(...)`.
  - `opt.unwrap_or_else(|| expensive())` calls the closure **only** on `None`.
- **`map` vs. `and_then`:** Use `map` when the closure returns `U` (`Option<T> -> Option<U>`); use `and_then` (flatMap) when the closure itself returns `Option<U>` / `Result<U, E>` to avoid `Option<Option<U>>`.

### Static vs. Dynamic Dispatch & Object Safety
- **Trait object (`dyn Trait`) representation:** Fat pointer (2 `usize` words: data pointer + vtable pointer).
- **Object-safety blockers (`mcq`):** A trait cannot be made into `dyn Trait` if it has methods that: (a) return `Self` by value, (b) have generic type parameters (cannot put infinite monomorphizations into one vtable), or (c) require `Self: Sized` without a `where Self: Sized` bound on the method.

### `Send`, `Sync`, and Async Pitfalls
- **Exact definitions (`basic-reversed` / `cloze`):**
  - `T: Send` ⇔ ownership of `T` can be transferred to another thread.
  - `T: Sync` ⇔ `&T: Send` (immutable references to `T` can be safely shared across threads).
- **Classic trait matrix:**
  - `Rc<T>`: `!Send`, `!Sync` (non-atomic refcount).
  - `Cell<T>` / `RefCell<T>`: `Send` (if `T: Send`), **`!Sync`** (unsynchronized interior mutation).
  - `Mutex<T>`: `Send` and `Sync` whenever `T: Send` (mutex serializes access, upgrading `Send` to `Sync`!).
  - `Arc<T>`: `Send` and `Sync` iff `T: Send + Sync`.
- **Async deadlock / `!Send` future trap:** Holding a `std::sync::MutexGuard` across an `.await` point both makes the future `!Send` (fails in multi-threaded Tokio `tokio::spawn`) and risks deadlocking a worker thread. Fix: drop the guard in a tight block `{ let mut g = m.lock().unwrap(); ... }` *before* `.await`, or use `tokio::sync::Mutex` only when locking across `.await` is genuinely required.

---

## 3. Classic `bug-hunt` & `code-output` Catalog

| Card Type & ID | Snippet Pattern | Failure / Output | Root Cause & Fix |
| --- | --- | --- | --- |
| `bug-hunt` `bug-borrow-mutate-iter` | Iterating `for x in &v { v.push(*x); }` | Compile error `E0502` (mutable borrow while immutable borrow active) | `Vec::push` may reallocate, invalidating the iterator's pointer. Fix: collect indices or build a new `Vec` / `extend`. |
| `bug-hunt` `bug-refcell-double-borrow` | `let a = rc.borrow(); let b = rc.borrow_mut();` | **Compiles**, panics at runtime (`already borrowed: BorrowMutError`) | `RefCell` moves borrow checking from compile time to runtime. Fix: drop `a` in an inner scope before `borrow_mut()`. |
| `bug-hunt` `bug-rc-cycle-leak` | Doubly linked list / parent-child using `Rc<RefCell<Node>>` in both directions | Memory leak (strong count never reaches `0`) | Strong `Rc` cycle defeats reference counting. Fix: make back-pointer `Weak<RefCell<Node>>` and `.upgrade()`. |
| `bug-hunt` `bug-mutex-across-await` | `let g = std_mutex.lock().unwrap(); do_io().await; use(g);` | Compile error (`MutexGuard` is `!Send`) or executor deadlock | Guard lives across `.await` yield point. Fix: scope lock before `.await` so guard drops immediately. |
| `bug-hunt` `bug-dangling-lifetime` | Returning `&str` to a locally created `String` | Compile error `E0515` (returns reference to local data) | Local `String` drops at function exit. Fix: return owned `String`. |
| `bug-hunt` `bug-unwrap-or-eager` | `map.get(&k).copied().unwrap_or(compute_and_log())` | Side effect / expensive work runs even on cache hit | `unwrap_or` evaluates argument eagerly. Fix: `unwrap_or_else(\|\| compute_and_log())`. |
| `code-output` `trace-drop-order` | Struct with fields `a, b` + two locals `x, y` printing in `Drop` | Prints `y`, `x`, then struct's `drop`, then `a`, `b` | Locals drop LIFO; struct fields drop in declaration order after struct's `Drop`. |
| `code-output` `trace-lazy-iterator` | `let _ = vec![1, 2, 3].iter().map(\|x\| { println!("{x}"); x });` | Prints **nothing** (empty output) | Iterators are lazy; `.map()` builds an adapter without driving `.next()`. |

---

## 4. Recommended `comparison` Matrices

- **Smart Pointers:** `Box<T>` vs. `Rc<T>` vs. `Arc<T>` vs. `RefCell<T>` vs. `Mutex<T>` (ownership, thread safety, borrow-check timing, runtime cost, cycle risk).
- **String Types:** `String` vs. `&str` vs. `Cow<'a, str>` (heap allocation, mutability, ownership, when to accept in function signatures—prefer `&str` for read-only params).
- **Dispatch:** Static (`impl Trait` / generics) vs. Dynamic (`&dyn Trait` / `Box<dyn Trait>`) (inlining, binary size, heterogeneous collections, object-safety requirement).
- **Iterator Forms:** `.iter()` (`&T`) vs. `.iter_mut()` (`&mut T`) vs. `.into_iter()` (`T` owned) (ownership, mutability, reuse of collection afterward).
