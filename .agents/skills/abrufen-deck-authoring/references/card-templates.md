# Abrufen Card Templates (All 10 Types)

Copy-pasteable, schema-valid YAML 1.2 templates for every card type in `schemas/abrufen.schema.json` (Schema v1), plus common anti-patterns to avoid.

---

## 1. `basic`
Best for conceptual "why/when/how" recall, edge-case behavior, and architecture trade-offs.

```yaml
  - id: useeffect-empty-deps-meaning
    type: basic
    difficulty: easy
    tags:
      - topic::hooks
    front: |
      In React, what does passing an empty dependency array `[]` as the second argument to `useEffect` guarantee?
    back: |
      The effect runs **only once after the component's initial render** (plus a dev-only double invocation under `<React.StrictMode>`), and does not re-run on subsequent state or prop updates.
    extra: |
      Omitting the second argument entirely causes the effect to run after **every** render.
```

---

## 2. `basic-reversed`
Generates two Anki cards (front → back and back → front). Use only when **both** directions have a crisp, unambiguous cue.

```yaml
  - id: http-status-201-created
    type: basic-reversed
    difficulty: easy
    tags:
      - topic::http
    front: |
      HTTP status code `201 Created`
    back: |
      Indicates a `POST` request succeeded and created a new resource on the server (commonly returned with the newly created JSON object).
```

---

## 3. `cloze`
Best for exact syntax, formulas, invariants, CLI commands, and ordered call sequences.
- Use sequential `c1`, `c2`, `c3` with `::hint` (`W009` flags gaps; `W012` flags `> 5` distinct indices).
- Add spaces around JSX braces next to cloze delimiters: `{ {{c1::...}} }`, never `{{{c1::...}}}`.

```yaml
  - id: express-static-and-json-order-cloze
    type: cloze
    difficulty: medium
    tags:
      - topic::middleware
    text: |
      In Express, register `app.use({{c1::express.static('dist')::serve frontend build}})` and `app.use({{c2::express.json()::parse JSON body}})` **before** route handlers, and register the 4-parameter `{{c3::errorHandler::error middleware}}` as the **very last** middleware.
```

---

## 4. `mcq`
Best for discrimination under pressure and common misconceptions.
- Include `why:` on **every** option (both correct and incorrect).
- Never use positional text (`"All of the above"`, `"Option A"`, `"Both A and B"`) when `shuffle: true` (`W001`, error in `--strict`).
- For `selection: multiple`, include at least **2** `correct: true` options (`W008`).

```yaml
  - id: express-error-middleware-signature-mcq
    type: mcq
    difficulty: medium
    tags:
      - topic::error-handling
    prompt: |
      Why does an Express error-handling middleware fail to catch `next(error)` calls if you omit the unused `next` parameter from `(error, request, response, next)`?
    options:
      - text: Express inspects `fn.length` and only treats a middleware with 4 parameters as an error handler.
        correct: true
        why: Express routes `next(error)` exclusively to middleware functions whose declared arity (`Function.length`) is 4.
      - text: JavaScript throws a `ReferenceError` whenever an arrow function has fewer than 4 arguments.
        correct: false
        why: JavaScript allows any parameter count; the behavior is specific to Express's arity check.
      - text: Express requires `next()` to be invoked synchronously on every error response.
        correct: false
        why: Once `response.status(...).json(...)` sends a reply, you do not need to call `next()`.
      - text: Omitting `next` disables `express.json()` parsing for that route.
        correct: false
        why: Body parsing happens earlier in the middleware pipeline and is unrelated to error-handler arity.
    explanation: |
      Always declare all four parameters `(error, request, response, next)` even if `next` is only called for unhandled error branches.
```

---

## 5. `code-output`
Best for mental execution traces: async/event-loop ordering, closures, scoping, mutation/aliasing, and dry-run traces.
- Standalone snippets must be executable in their target runtime (`node`, `python3`) and match `output` verbatim.

```yaml
  - id: trace-var-vs-let-block-scope
    type: code-output
    difficulty: easy
    tags:
      - topic::scope
    prompt: |
      What does this JavaScript snippet log (and throw) when executed in Node.js?
    code:
      lang: javascript
      code: |
        if (true) {
          var a = 1
          let b = 2
        }
        console.log(a)
        console.log(b)
    output: |
      1
      ReferenceError: b is not defined
    explanation: |
      `var` is function-scoped (or global outside a function), so `a` leaks out of the `if` block. `let` is block-scoped, so `b` does not exist outside `{ ... }`.
    gotcha: |
      Prefer `const` by default and `let` only for reassignment; avoid `var` in modern JavaScript.
```

---

## 6. `bug-hunt`
Best for real semantic, runtime, async, state, or configuration bugs—never syntax typos.
- Verify that `prompt`, `bug`, `bad_code`, and `good_code` refer to the **exact same** rule/symbol/failure mode.

```yaml
  - id: bug-eslint-global-ignores-combined
    type: bug-hunt
    difficulty: hard
    tags:
      - topic::eslint
    prompt: |
      ESLint 9 still lints bundled files inside `dist/` even though `ignores: ['dist/**']` is configured. Find and fix the bug.
    bad_code:
      lang: javascript
      code: |
        export default [
          {
            files: ['**/*.js'],
            ignores: ['dist/**'],
            rules: { eqeqeq: 'error' },
          },
        ]
    good_code:
      lang: javascript
      code: |
        export default [
          {
            ignores: ['dist/**'],
          },
          {
            files: ['**/*.js'],
            rules: { eqeqeq: 'error' },
          },
        ]
    bug: |
      In ESLint 9 flat config, `ignores` only acts as a **global ignore** when placed in its own standalone config object containing *only* `ignores`. Combining it with `files` or `rules` scopes the ignore to that single object.
    explanation: |
      Other config objects (such as `js.configs.recommended`) will still lint `dist/**` unless `{ ignores: ['dist/**'] }` is isolated in its own entry.
```

---

## 7. `comparison`
Best for 2–5 item side-by-side trade-off tables.
- Every `criterion.values` array **must** have length equal to `items.length` (`E009`).
- Quote `"Yes"`/`"No"` as plain double-quoted strings (NEVER `'"Yes"'`).
- Every row should differentiate the items—delete any row that repeats the exact same value across all columns.

```yaml
  - id: put-vs-patch-comparison
    type: comparison
    difficulty: medium
    tags:
      - topic::rest
    prompt: |
      Compare `PUT` and `PATCH` in REST APIs.
    items:
      - "`PUT`"
      - "`PATCH`"
    criteria:
      - aspect: Update semantics
        values:
          - Replaces the entire target resource
          - Applies a partial modification to specific fields
      - aspect: Idempotent?
        values:
          - "Yes"
          - "No (depends on patch operation, e.g., increment)"
      - aspect: Risk if fields are omitted
        values:
          - Omitted fields are overwritten or erased
          - Omitted fields remain unchanged
    explanation: |
      When using `axios.put`, spread the existing object (`{ ...existing, number: newNumber }`) so omitted fields are not wiped out on the server.
```

---

## 8. `api`
Best for idiomatic language, library, framework, or CLI APIs. Always include `signature`, `when_to_use` (list), `code_examples`, `alternatives`, and `bidirectional: true`.

```yaml
  - id: api-mongoose-find-by-id
    type: api
    difficulty: easy
    tags:
      - topic::mongoose
    symbol: Model.findById(id)
    signature: "Model.findById(id, projection?, options?) -> Query<Document | null>"
    summary: Queries a MongoDB collection for a single document matching its `_id` field, returning `null` if no document matches.
    when_to_use:
      - Handling `GET /api/<resource>/:id` or loading a document before modifying and calling `.save()`.
      - When you want Mongoose to cast a string ID into an `ObjectId` automatically (throwing `CastError` on malformed IDs).
    code_examples:
      - lang: javascript
        title: Fetch note by route parameter
        code: |
          Note.findById(request.params.id)
            .then(note => {
              if (note) {
                response.json(note)
              } else {
                response.status(404).end()
              }
            })
            .catch(error => next(error))
    alternatives:
      - name: Model.findOne({ _id: id })
        difference: Equivalent query, but `findById` is shorter and handles `undefined` as `{ _id: null }`.
      - name: Model.findByIdAndDelete(id)
        difference: Finds and removes the matching document in a single database operation.
    bidirectional: true
```

---

## 9. `leetcode`
Used as the `core` card of a LeetCode problem file (alongside `topic.problem` to avoid `W005`).

```yaml
  - id: core
    type: leetcode
    patterns:
      - hash-map
    intuition: |
      Store each visited value's index in a hash map so the complement `target - x` can be looked up in $O(1)$ average time before inserting `x` (preventing self-reuse).
    approaches:
      - name: Brute Force
        time: '$O(n^2)$'
        space: '$O(1)$'
        implementations:
          - lang: python
            code: |
              def two_sum(nums: list[int], target: int) -> list[int]:
                  for i in range(len(nums)):
                      for j in range(i + 1, len(nums)):
                          if nums[i] + nums[j] == target:
                              return [i, j]
                  return []
      - name: One-Pass Hash Map
        time: '$O(n)$'
        space: '$O(n)$'
        implementations:
          - lang: python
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
      - Negative numbers and zeros (e.g., `[-3, 4, 3, 90]`, `target = 0`)
      - Duplicate values forming the sum (`[3, 3]`, `target = 6` — must look up before inserting)
    pitfalls:
      - Inserting `seen[num] = i` before checking `target - num in seen` causes self-reuse on `2 * num == target`.
    follow_ups:
      - If the input is sorted, use opposite-end two pointers for $O(1)$ extra space (LeetCode 167).
```

---

## 10. `custom`
For specialized Anki note types outside Abrufen's built-in models. Must set `model` (or inherit `defaults.model`, else `E014`) and a non-empty `fields` map.

```yaml
  - id: custom-diagram-example
    type: custom
    model: AbrufenCustomDiagram
    tags:
      - topic::architecture
    fields:
      Prompt: Explain the request lifecycle from Vite dev proxy to Express.
      Answer: Browser → Vite (`:5173/api/*`) → Express (`:3001/api/*`) → MongoDB.
```
