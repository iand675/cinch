# Web framework architecture (`cinch/web`)

This document specifies the architecture of Cinch's batteries-included web framework (`packages/web/`, package name `cinch/web`). The design unifies five proven architectural traditions—**Webmachine** RFC 9110 resource decision graphs, **Akka-HTTP** composable directives with Cinch lexical capabilities, **Servant** API-as-data specifications, **Phoenix LiveView / HEEx** syntax islands with static/dynamic template diffing, and **Phoenix Channels** share-nothing 2M-connection actor slabs—directly over Cinch's existing `#[no-alloc]` engine (`Engine.*`), multi-protocol server (`Net.Http.*`), cryptography (`Crypto.*`), formal kernel verification (`by bv_decide` + `machine`/`refines`), and deterministic simulation (`Engine.Sim`) stack.

---

## 1. Design goals and non-goals

### Goals

1. **Zero-allocation Tier-1 hot paths where the domain permits:** Static routes (`Net.Http.Router.RouterFrozen`), HTTP/1.1/2/3 protocol framing (`Net.Http.Server`), WebSocket frame parsing/broadcast (`Net.Http.WebSocket.{Frame,Hub}`), and steady-state channel actors (`Web.Channel.Runtime`) execute with `#[no-alloc]` and zero atomic reference-counting traffic.
2. **Single-source-of-truth formal verification:** Both RFC 9110 HTTP resource decisions (`Web.Resource.Kernel`) and bounded WebSocket channel backpressure/lifecycle transitions (`Web.Channel.Kernel`) extract their state-transition logic into pure, total sans-I/O kernels shared directly by runtime execution AND compile-time `by bv_decide` bit-vector proofs + uncapped `machine`/`refines` models (`Web.Resource.Spec`, `Web.Channel.Spec`).
3. **Compile-time safety across HTML, routing, links, and forms:** HTML/HEEx syntax islands (`packages/web/syntax/{html,live}.syntax.json`) expand via data-only grammars (`tools/cinch-malleable/src/engine.rs`) into strongly typed Cinch AST constructors with automatic context-aware HTML escaping, `SafeHtml` unescaped boundaries, typed internal `Href` links, and HMAC-SHA256 signed CSRF/session tokens.
4. **Linear & region safety for request-scoped authority:** Lexical capabilities (`using (...) => ...`) and `%1` linear/region handles (`Io r`, `Mut r`, `DmaBufHandle`, `ResponseWriter`) prevent request-scoped DB/arena/socket handles from leaking beyond the request lifetime.
5. **WebSocket scale beyond stackful fiber ceilings:** Replace per-connection stackful fibers (8 MiB virtual stack reserve each) with stackless 128-byte POD actors in page-aligned `Engine.Mem.Slab.RawSlab` slabs, per-core `Engine.Reactor` (`io_uring`/`kqueue`) sharding, and lock-free `Engine.Ring.Spsc.CoreMesh` cross-core fanout—targeting 2,000,000+ concurrent WebSocket connections per host.
6. **Zero-drift Deterministic Simulation Testing (DST):** Every HTTP resource, directive, LiveView session, channel actor, pub/sub broadcast, and ORSWOT presence merge runs identically over `Engine.Sim.SimWorld r` and live OS reactors via `Engine.Types.{ReactorOps, ClockOps, EntropyOps}`.

### Non-goals

- **No runtime reflection or dynamic code loading:** APIs, routes, templates, and syntax islands are static at compile/startup freeze time.
- **No stackful fiber per WebSocket connection:** Fibers (`seed/runtime/src/sched.rs`) remain available for bounded CPU/blocking tasks (`withScope`, `spawn`), never for 10⁵–10⁶ long-lived WebSocket connections.
- **No magic implicit global state:** Request context, auth principals, DB pools, clock, entropy, and session signers flow explicitly through `Web.Directive` and lexical `using` capabilities.

---

## 2. Architecture layering and module map

`cinch/web` is structured in strict dependency layers so pure codecs, formal kernels, and template compilers compile cleanly even on headless/Wasm targets while OS reactors and multi-core channel sharding bind at the runtime layer:

```text
+-----------------------------------------------------------------------------+
|  Facade: Web                                                                |
+-----------------------------------------------------------------------------+
|  App & Server: Web.Server      |  Capacity: Web.Scale     |  DST: Web.Sim   |
+--------------------------------+--------------------------+-----------------+
|  Real-time & LiveView:                                                      |
|    Web.Live.View (sessions, CSRF, diffs)  <->  client/cinch-live.js         |
|    Web.Live.Template (static/dyn U64 mask) <-> syntax/live.syntax.json      |
|    Web.Channel.Presence (ORSWOT CRDT)                                       |
|    Web.Channel.PubSub (WsHub + CoreMesh)                                    |
|    Web.Channel.Runtime (RawSlab 128B actors + Reactor + TimerWheel)         |
|    Web.Channel.Kernel  <--->  Web.Channel.Spec (machine / refines)          |
+-----------------------------------------------------------------------------+
|  HTTP Surface:                                                              |
|    Web.Api (Servant API-as-data -> RouterFrozen, Href, OpenAPI, Client)     |
|    Web.Directive (Akka-HTTP directives, Rejection algebra, using caps)      |
|    Web.Resource.Machine (RFC 9110 driver)                                   |
|    Web.Resource.Kernel <--->  Web.Resource.Spec (machine / refines)         |
+-----------------------------------------------------------------------------+
|  Representation & Markup:                                                   |
|    Web.Html (HtmlNode, SafeHtml, SIMD escape) <-> syntax/html.syntax.json   |
|    Web.Codec (Json, Form, Query, Path, Cookie, Multipart)                   |
|    Web.Types (RequestCtx, ResponseSpec, MediaType, ETag, Principal, Href)   |
+-----------------------------------------------------------------------------+
|  Cinch Stdlib Foundations:                                                  |
|    Net.Http.{Types,Router,Server,Static,V1,V2,V3,WebSocket.{Frame,Hub,Spec}}|
|    Engine.{Types,Reactor,Timer,Sim}, Engine.Mem.{Slab,DmaPool},             |
|    Engine.Ring.Spsc, Engine.Security.Dos, Crypto.{Hmac,ConstantTime},       |
|    Text.{Html,Json,Cookie,Uri,Base64,Multipart}, Effect.{Http,Test.Property}|
+-----------------------------------------------------------------------------+
```

### Complete module catalog

| Layer | Module | Responsibility & Key Stdlib Backing |
| --- | --- | --- |
| Foundation | `Web.Types` | Canonical HTTP/WebSocket web types (`MediaType`, `ETag`, `SafeHtml`, `Href`, `SignedToken`, `Principal`, `SessionId`, `CsrfToken`, `ContentNegotiation`), wrapping `Net.Http.Types` (`HttpMethod`, `HttpStatus`, `RequestHead`, `KnownHeader`). |
| Foundation | `Web.Codec` | Typed request/response codecs (`BodyDecoder`, `BodyEncoder`, `QueryCodec`, `PathPiece`, `HeaderCodec`, `JsonSchema`) layered over `Text.Codec`, `Text.Json`, `Text.Uri`, `Text.Cookie`, and `Text.Multipart`. |
| Markup | `Web.Html` | Pure immutable DOM AST (`HtmlNode`, `HtmlAttr`, `SafeHtml`), SIMD-escaped string/BytesBuilder rendering (`Text.Html`), void-tag handling, and hygienic syntax-island helpers (`html-el`, `html-text`, `html-raw`, `html-node`, `html-frag`, `html-comment`, `html-attr`, `html-bool-attr`, `html-on`). |
| Resource | `Web.Resource.Kernel` | Single-source-of-truth sans-I/O RFC 9110 Webmachine decision kernel (`resource-kernel-step`, bit-packed `U16` outcome) + `by bv_decide` bit-vector proofs. |
| Resource | `Web.Resource.Spec` | Compile-time formal model (`WebResourceMachine` refines `AbstractHttpResource`) importing `Web.Resource.Kernel` directly; uncapped under `CINCH_MODEL_FAIL_ON_CAPPED=1`. |
| Resource | `Web.Resource.Machine` | Executable RFC 9110 resource engine executing `Web.Resource.Kernel` step-by-step against `ResourceCallbacks` and streaming out via `Net.Http.Types`'s linear `%1` `ResponseWriter`. |
| Routing | `Web.Directive` | Composable Akka-HTTP-style `Directive e a` combinators (`<&>`, `<\|>`, `map`, `bind`, `provide`), explicit `Rejection` algebra, and lexical `using (...) =>` capability injection (`with (cap = ...) in ...`). |
| API-as-Data | `Web.Api` | Servant-style typed API AST (`Capture`, `QueryParam`, `Header`, `ReqBody`, `Verb`, `:<\|>`) compiling to `Net.Http.Router.RouterFrozen`, typed `Href` links, OpenAPI 3.1 `Text.Json`, and `Effect.Http` typed clients. |
| LiveView | `Web.Live.Template` | Static/dynamic template compiler (`LiveNode`, `LiveAttr`, `LiveTemplate`, `U64` dirty-bitmask slot diffing, keyed comprehensions) + hygienic helpers matching `packages/web/syntax/live.syntax.json`. |
| LiveView | `Web.Live.View` | LiveView server runtime (`mount`, `handle-params`, `handle-event`, `handle-info`, `render`), HMAC-SHA256 CSRF & signed session tokens (`Crypto.Hmac`), and sparse `[static[], dynamicSlots]` / `{ s, "0": ... }` channel diffs. |
| Channels | `Web.Channel.Kernel` | Single-source-of-truth sans-I/O channel lifecycle, bounded outbound queue watermarks, backpressure pause/resume, and hibernation state transitions + `by bv_decide` proofs. |
| Channels | `Web.Channel.Spec` | Compile-time formal model (`ChannelMachine` refines `AbstractBoundedChannel`) verified uncapped across safety, stability, deadlock-freedom, and `leads_to` liveness. |
| Channels | `Web.Channel.PubSub` | Share-nothing topic fanout wrapping `Net.Http.WebSocket.Hub.WsHub` and `Engine.Ring.Spsc.CoreMesh` with single-encode `#[no-alloc]` frame sharing. |
| Channels | `Web.Channel.Presence` | Causal ORSWOT CRDT presence tracking over `Web.Channel.PubSub` with delta `presence_state` / `presence_diff` broadcasts. |
| Channels | `Web.Channel.Runtime` | 2M-connection stackless actor engine: 128-byte POD `RawSlab` slots + `GenHandle`, per-core `Engine.Reactor` (`io_uring`/`kqueue`), `DmaPool` buffer rings, and `Engine.Timer.TimerWheel` hibernation. |
| Server | `Web.Server` | Top-level server builder & worker loop uniting `Net.Http.Server` (`ProtoAuto` H1/H2/H3/WebSocket/Static), `RouterFrozen`, `DosGuard`, `CoarseClockCache`, `Web.Live.View`, and `Web.Channel.Runtime`. |
| Operations | `Web.Scale` | Startup & preflight capacity planner (`scale-memory-budget`, `scale-shard-plan`, `scale-doctor`) checking memory, VMA count, `RLIMIT_NOFILE`, `somaxconn`, and `io_uring` readiness. |
| Testing | `Web.Sim` | Deterministic Simulation Testing harness running the complete server, router, resource machine, LiveView, channels, and presence over `Engine.Sim.SimWorld r`. |
| Facade | `Web` | Umbrella module re-exporting the public `Web.*` surface. |

---

## 3. Syntax islands (`html.syntax.json` and `live.syntax.json`)

Both `packages/web/syntax/html.syntax.json` and `packages/web/syntax/live.syntax.json` conform strictly to the v1 data-only grammar specification implemented by `tools/cinch-malleable/src/engine.rs` and `lexer.rs`, as well as Tree-sitter editor grammar generation in `tools/cinch-malleable/src/editor.rs`.

### Invocation and hygiene rules

A Cinch module opts into markup islands explicitly per file:

```cinch
module App.Pages where
  import Web.Html as Html
  import Web.Live.Template as Live
  import syntax "../packages/web/syntax/html.syntax.json" as html
  import syntax "../packages/web/syntax/live.syntax.json" as live
```

Key design invariants enforced by `engine.rs` and the Cinch parser:

1. **Explicit scope, no ambient syntax:** Grammars never apply globally; `Engine::new` restricts `import syntax` to one module per source file and rejects expansion under `#[no-macros]` or `#[profile("jpl")]`.
2. **Two-segment module qualification + hygienic prefixes:** Cinch's parser restricts qualified symbols to 2 segments (`ModuleOrAlias.symbol`, never `Web.Html.html-el`), so call sites import `Web.Html as Html` and `Web.Live.Template as Live`. All `"helpers"` entries emit 2-segment module-aliased names (`Html.html-*` and `Live.live-*`) with hygienic prefixes (`html-el`, `html-text`, `html-on`, `live-el`, `live-dyn-text`, etc.) so local user bindings such as `text`, `on`, `el`, `attr`, `node`, or `event` are never shadowed.
3. **Host-expression boundary (`host: true`) and Tree-sitter `text-tag-code`:** Embedded `{expr}` blocks balance `()`, `[]`, `{}` while skipping Cinch strings, character literals, and nested `{- ... -}` / `--` comments; nested `html!{...}` / `live!{...}` invocations inside `{expr}` expand recursively; unmatched quotes or apostrophes inside HTML text (`Don't`) never confuse either the expander or Tree-sitter's `text-tag-code` scanner.
4. **Scalar origin mapping:** Every generated node records `origins` and `copied` arrays so compiler type errors inside `{expr}` or on `on:click={badHandler}` map back to the exact line and UTF-16 column in the original `.cinch` file.
5. **Bounded regular lexical subset (`lexer.rs`):** All regexes use at most one `*`/`+` per `|` alternative without groups or lookarounds, ensuring linear-time tokenization and conflict-free LR(1) Tree-sitter parser generation.

### Static HTML island (`packages/web/syntax/html.syntax.json`)

- **Elements & HTML5 void tags:** Supports paired `<tag ...>...</tag>` (checked via `"equal": [["tag", "end"]]`), self-closing `<tag .../>`, and bare HTML5 void tags (`area`, `base`, `br`, `col`, `embed`, `hr`, `img`, `input`, `link`, `meta`, `param`, `source`, `track`, `wbr`—using whitespace-gated `void-attribute` matching so `<colgroup>` never misparses as `<col>` + `group`).
- **Typed components:** PascalCase tags `<Card title="Hi" disabled>...</Card>` expand to `(component-Card (CardProps { title = ("Hi"), disabled = True }) [...])`, statically type-checking prop names and types against Cinch record definitions.
- **Attributes & events:**
  - `on:<event>={handler}` and `on-<event>={handler}` -> `(Html.html-on "<event>" (handler))`
  - `name="lit"` / `name='lit'` (HTML5 entity-decoded at expansion time) and `name={expr}` -> `(Html.html-attr "name" (...))`
  - Boolean `disabled` -> `(Html.html-bool-attr "disabled")`
- **Text, entities, fragments, comments, and splices:**
  - Static text & HTML5 entities (`&amp;`, `&#128;`, `&#x1f98a;`, legacy semicolon-free names via vendored WHATWG `html-entities.json`) -> `(Html.html-text "...")`
  - `#{expr}` / `${expr}` -> `(Html.html-text (expr))` (string interpolation, escaped on render)
  - `{expr}` -> `(Html.html-node (expr))` (polymorphic `HtmlChild` splice: `HtmlNode`, `List HtmlNode`, `String`, `Option HtmlNode`, `Nat`, `Int`)
  - `@{expr}` -> `(Html.html-raw (expr))` (expects `SafeHtml`—prevents accidental raw XSS)
  - `<!-- ... -->` -> `(Html.html-comment "...")`
  - `<>...</>` and multi-node roots -> `(Html.html-frag [...])`

### LiveView / HEEx island (`packages/web/syntax/live.syntax.json`)

Extends the HTML grammar with static/dynamic separation and Phoenix LiveView directives:

- **Static vs dynamic separation at syntax expansion time:**
  - Static text -> `Live.live-text` (coalesced into `static[]` `s` chunks)
  - Dynamic `#{expr}` / `${expr}` -> `Live.live-dyn-text` (allocates a `U64` dirty-bitmask slot)
  - Dynamic `{expr}` -> `Live.live-node`, `@{expr}` -> `Live.live-raw`
  - Static attributes `name="lit"` -> `Live.live-attr`, boolean `disabled` -> `Live.live-bool-attr`
  - Dynamic attributes `name={expr}` -> `Live.live-dyn-attr` (allocates a `U64` dirty-bitmask slot)
- **LiveView event & modifier bindings:**
  - `phx-{click,click-away,change,submit,blur,focus,keydown,keyup,window-keydown,window-keyup,window-focus,window-blur,viewport-top,viewport-bottom,mounted,updated,remove}={event}` (or string `"..."`, or `on:<ev>={...}`) -> `(Live.live-event "<ev>" (...))`
  - `phx-debounce="..."`, `phx-throttle="..."`, `phx-hook="..."`, `phx-value-*="..."` / `{expr}`, `phx-target={...}`, `phx-update="..."`, `phx-disable-with="..."`, `phx-key="..."`, `phx-track-static` compile via `live-attr` / `live-dyn-attr` / `live-bool-attr`.
- **Control-flow & comprehension blocks:**
  - `@if {cond} { ... }` with optional `@else { ... }` -> `(Live.live-when (cond) (Live.live-frag [...]) (Live.live-frag [...]))`
  - `@for item in {items} { ... }` -> `(Live.live-each (items) (\item -> (Live.live-frag [...])))`

---

## 4. Webmachine RFC 9110 decision graph (`Web.Resource.*`)

Instead of ad-hoc handler code that forgets `405 Allow`, misorders `401` vs `415`, or gets `If-None-Match` vs `If-Match` precedence wrong on unsafe methods, `Web.Resource` models every HTTP resource as a structured **RFC 9110 decision automaton** driven by a single verified kernel.

### Single source of truth: `Web.Resource.Kernel`

`Web.Resource.Kernel` contains zero I/O and operates on a compact POD bit-packed input descriptor (`ResourceInput`, encoding method flags `is-safe`/`is-idempotent`, `service-available`, `known-method`, `uri-too-long`, `method-allowed`, `malformed`, `authorized`, `forbidden`, `valid-content-headers`, `known-content-type`, `valid-entity-length`, `is-options`, `accept-ok`, `lang-ok`, `charset-ok`, `encoding-ok`, `resource-exists`, `has-if-match`, `if-match-ok`, `has-if-unmod-since`, `if-unmod-since-ok`, `has-if-none-match`, `if-none-match-matches`, `has-if-mod-since`, `if-mod-since-modified`, `previously-existed`, `moved-permanently`, `moved-temporarily`, `post-to-missing-allowed`, `new-resource-created`, `accepted-async`, `has-response-entity`):

```text
B13 service-available? ──F──> 503
 │T
B12 known-method? ───────F──> 501
 │T
B11 uri-too-long? ───────T──> 414
 │F
B10 method-allowed? ─────F──> 405 (+ Allow header)
 │T
B9  malformed? ──────────T──> 400
 │F
B8  authorized? ─────────F──> 401 (+ WWW-Authenticate)
 │T
B7  forbidden? ──────────T──> 403
 │F
B6  valid-content-hdrs? ─F──> 501
 │T
B5  known-content-type? ─F──> 415
 │T
B4  valid-entity-len? ───F──> 413
 │T
B3  OPTIONS? ────────────T──> 200
 │F
C3..F7 Content Negotiation (Accept / Language / Charset / Encoding) ──F──> 406
 │T
G7  resource-exists?
 ├──T──> G8 If-Match? -> mismatch -> 412
 │       G9 If-Unmodified-Since? -> modified -> 412
 │       G11 If-None-Match? -> matches -> (GET/HEAD ? 304 : 412)
 │       H10 If-Modified-Since? -> not-modified (GET/HEAD) -> 304
 │       DELETE/PUT/POST/GET dispatch -> 200 / 201 / 202 / 204 / 303
 └──F──> H7 If-Match "*" -> 412
         I7 PUT? -> (If-None-Match "*" conflict ? 412 : create 201 / 200 / 204)
         K7..M5 previously-existed? -> 301 / 307 / 410 / 404 (or POST -> 200/201/202/204)
```

`resource-kernel-step` returns a packed `U16` `(terminal_status :: U10, phase_code :: U4, allow_mutation :: U1, cache_revalidated :: U1)`.

#### Bit-vector proofs (`by bv_decide`)

`Web.Resource.Kernel` attaches kernel-checked LRAT proofs directly over the shipped decision function:

```cinch
-- Proof R1: Unauthenticated requests (authorized == 0) after B13..B9 NEVER allow
-- resource mutation and NEVER return 2xx (always short-circuit in {503,501,414,405,400,401}).
proof resource-auth-before-mutation ::
  (in-word :: U32) ->
  (h :: Eq (res-flag-authorized in-word) 0) ->
  Eq (res-allow-mutation (resource-kernel-step in-word)) 0
proof resource-auth-before-mutation in-word h = by bv_decide

-- Proof R2: RFC 9110 §13.1.2 — matching If-None-Match on GET/HEAD yields 304 Not Modified,
-- whereas on unsafe methods (PUT/POST/DELETE/PATCH) it yields 412 Precondition Failed!
proof resource-if-none-match-method-rule ::
  (in-word :: U32) ->
  (h-pre :: Eq (res-reached-g11 in-word) 1) ->
  (h-hit :: Eq (res-flag-inm-matches in-word) 1) ->
  Eq (res-status (resource-kernel-step in-word))
     (if eq-u8 (res-flag-safe-method in-word) 1 then 304 else 412)
proof resource-if-none-match-method-rule in-word h-pre h-hit = by bv_decide

-- Proof R3: Failed strong If-Match ALWAYS rejects with 412 and NEVER mutates state.
proof resource-if-match-412-no-mutation ::
  (in-word :: U32) ->
  (h-pre :: Eq (res-reached-g8 in-word) 1) ->
  (h-miss :: Eq (res-flag-if-match-ok in-word) 0) ->
  Eq (res-status (resource-kernel-step in-word)) 412
  && Eq (res-allow-mutation (resource-kernel-step in-word)) 0
proof resource-if-match-412-no-mutation in-word h-pre h-miss = by bv_decide
```

### Formal state machine & refinement (`Web.Resource.Spec`)

`Web.Resource.Spec` steps every phase of an active HTTP exchange (`RInit -> RPrechecks -> RNeg -> RPrecond -> RMutate -> RRespond`) through `Web.Resource.Kernel.resource-kernel-step`:

- `machine WebResourceMachine` (`max_states = 4096`, `capped: false`, verified under `CINCH_MODEL_FAIL_ON_CAPPED=1`)
- `contract safety`: no state mutation occurs if any guard `B13..G11` failed; `405` always emits non-empty `Allow` methods; `304`/`204` never emit a response body.
- `contract stability`: terminal response phases are absorbing.
- `contract liveness`: every admitted request `leads_to` a terminal RFC 9110 status code (`status >= 200`).
- `refines WebResourceMachine AbstractHttpResource`: stuttering refinement mapping concrete decision steps to an abstract atomic `(Method, Precondition, State -> (Status, NewState))` contract.

### Linear emission via `Net.Http.Types.ResponseWriter` (`Web.Resource.Machine`)

`Web.Resource.Machine` lazily evaluates only the resource callbacks reached on the active decision path (skipping body/auth/ETag computation on `503`/`405`/`400`), appends `Vary` headers automatically for every content-negotiation header inspected (`C3..F7`), and writes status, headers, and body through `Net.Http.Types`'s `%1` linear `ResponseHeadPending -> ResponseBodyOpen -> ResponseClosed` state machine (`response-begin`, `response-write-status`, `response-write-header-known`, `response-finish-head`, `response-write-body`, `response-end`).

---

## 5. Akka-HTTP directives, rejection algebra, and lexical capabilities (`Web.Directive`)

Where `Web.Resource` governs a single REST resource's full RFC 9110 lifecycle, `Web.Directive` provides an **Akka-HTTP-inspired composable routing and middleware algebra** built natively on Cinch's **lexical capabilities** (`using (...) =>`) and **region-checked borrows**.

### Core directive type and rejection algebra

```cinch
data Rejection where
  MethodRejection          :: List HttpMethod -> Rejection
  MissingHeaderRejection   :: String -> Rejection
  MalformedHeaderRejection :: String -> String -> Rejection
  MissingQueryRejection    :: String -> Rejection
  MalformedQueryRejection  :: String -> String -> Rejection
  ValidationRejection      :: String -> Rejection
  AuthRejection            :: AuthChallenge -> Rejection
  UnsupportedMediaRejection :: List MediaType -> Rejection
  ContentTooLargeRejection :: U64 -> Rejection
  NotFoundRejection        :: Rejection
  CustomRejection          :: HttpStatus -> String -> Rejection

data RouteResult where
  RouteComplete :: ResponseSpec -> RouteResult
  RouteRejected :: List Rejection -> RouteResult

-- A Directive wraps an inner continuation receiving extracted values/capabilities.
-- Type: Directive {e} a = (a -> RequestCtx ->{e} RouteResult) -> RequestCtx ->{e} RouteResult
record Directive (e :: Row) (a :: Type) where
  run-directive :: (a -> RequestCtx ->{e} RouteResult) -> RequestCtx ->{e} RouteResult
```

#### Compositional combinators

- **Conjunction (`<&>` / `dir-and`):** Composes extractions sequentially; accumulates product tuples/records (`path-param "id" <&> query-param "page" <&> header-bearer-auth`).
- **Disjunction (`<|>` / `dir-or`):** Tries the left branch; if it yields `RouteRejected r1`, tries the right branch and merges rejections (`RouteRejected (r1 ++ r2)`) unless the right branch completes.
- **Rejection consolidation (`seal-route`):** Reduces accumulated `List Rejection` deterministically into one canonical HTTP error response (e.g., merging multiple `MethodRejection`s on the same path into a single `405 Method Not Allowed` with combined `Allow:` header; prioritizing `AuthRejection` `401`/`403` and `UnsupportedMediaRejection` `415` over `NotFoundRejection` `404`, matching Akka-HTTP's `RejectionHandler` rules).
- **Explicit recovery (`recover-rejections`):** Customizes rejection-to-response mapping (e.g., RFC 9457 `application/problem+json` error payloads).

### Lexical capability injection (`using (...) =>`)

Unlike dynamically typed middleware bags (`req.locals` / `ContextMap`) that fail at runtime when a middleware is forgotten, `Web.Directive` bridges HTTP extraction directly into Cinch's lexical `using (...) =>` capability bindings:

```cinch
-- Require an authenticated Principal and a DB read capability lexically:
get-invoice :: using (auth :: AuthUser, db :: DbRead r) => InvoiceId ->{IO r, Throw AppErr} Invoice

-- Directive bridges extraction into `with (auth = ...) in ...` at compile time:
invoice-route :: using (db :: DbRead r) => Route {IO r}
invoice-route =
  (dir-get <&> dir-path-prefix "invoices" <&> dir-path-param decode-invoice-id <&> dir-require-auth)
    (\((), (), inv-id, user) ->
      with (auth = user) in
      handle-json-result (get-invoice inv-id))
```

Because `DbRead r` and `Io r` carry region-scoped runtime identity `r` and Cinch enforces lexical capability resolution at compile time:
- Calling `get-invoice` in a route that omitted `dir-require-auth` is a **compile-time missing capability error**, never a runtime `NullPointerException` or `500`.
- Request-scoped linear buffers (`DmaBufHandle`) or region borrows (`Ref r a` / `Mut r a`) **cannot escape** the directive scope into background tasks or global caches.

---

## 6. Servant API-as-data single source of truth (`Web.Api`)

`Web.Api` implements Haskell **Servant-style API-as-data** in Cinch so a single declarative API specification serves as the authoritative source for server routing, compile-checked internal links, OpenAPI 3.1 documentation, and typed client generation—eliminating route/schema drift by construction.

### Declarative API AST

```cinch
-- Typed API combinators (data-level specification, inspectable across all backends)
data ApiNode (r :: Type) where
  ApiEmpty   :: ApiNode Unit
  ApiLit     :: String -> ApiNode sub -> ApiNode sub
  ApiCapture :: (name :: String) -> PathCodec a -> ApiNode sub -> ApiNode (a, sub)
  ApiQuery   :: (name :: String) -> QueryCodec a -> ApiNode sub -> ApiNode (Option a, sub)
  ApiQueryReq :: (name :: String) -> QueryCodec a -> ApiNode sub -> ApiNode (a, sub)
  ApiHeader  :: (name :: String) -> HeaderCodec a -> ApiNode sub -> ApiNode (Option a, sub)
  ApiReqBody :: MediaType -> JsonCodec a -> JsonSchema a -> ApiNode sub -> ApiNode (a, sub)
  ApiVerb    :: HttpMethod -> HttpStatus -> MediaType -> JsonCodec res -> JsonSchema res -> ApiNode res
  ApiAlt     :: ApiNode a -> ApiNode b -> ApiNode (Either a b)
```

Convenience builders (`lit`, `capture`, `qparam`, `header`, `req-body`, `get-json`, `post-json`, `put-json`, `delete-no-content`, `:<|>`) preserve clean surface ergonomics without requiring runtime reflection.

### Four deterministic projections from one API value

Given one definition `users-api :: ApiNode UsersRoutes`:

1. **Startup-frozen `Net.Http.Router.RouterFrozen` (`compile-api-router`):**
   - Walks the `ApiNode` tree, validates `<= 8` path parameters per endpoint (enforced by `Net.Http.Router`), registers every `(method, pattern, handler-id)` into `router-builder-new` / `router-add`, and calls `router-freeze` to produce a single 4 KiB-aligned DMA `RouterFrozen` slab.
   - At request time, `router-match-dma` resolves static routes `<= 16` bytes in **1 cache-line load** and extracts up to 8 `ParamSpan` offsets in `#[no-alloc]` scratch memory before decoding typed captures (`PathCodec`) for the matched handler!
2. **Typed internal links (`href-for`):**
   - A `RouteKey` / typed endpoint handle derived from `ApiNode` constructs a checked `Href` (`href-for get-user-ep user-id (Some "summary") -> Href "/users/42?view=summary"`), guaranteeing every `<a href={href-to-string link}>` or `live_patch` target in `html!{...}` / `live!{...}` matches a real declared route and encodes path/query segments safely (`Text.Uri`).
3. **OpenAPI 3.1 JSON (`api-to-openapi`):**
   - Traverses the exact same `ApiNode` tree and emits a deterministic canonical `Text.Json` OpenAPI 3.1.0 document (`openapi: "3.1.0"`, `paths`, `parameters`, `requestBody`, `responses`, and `components.schemas` derived from each endpoint's `JsonSchema`).
4. **Typed HTTP client (`api-client`):**
   - Binds each endpoint in `ApiNode` to an `Effect.Http` client call (`http-send`) that validates headers/path against CRLF injection, serializes `ReqBody`, invokes the configured base URL + `HttpClientOptions`, and decodes the response through the exact paired `JsonCodec res`.

---

## 7. Phoenix LiveView, `U64` dirty-bitmask diffing, and `cinch-live.js` (`Web.Live.*`)

LiveView provides server-rendered, stateful, low-latency interactive UIs over a single persistent WebSocket (`Web.Channel.Runtime`), sending minimal structural diffs instead of re-sending static HTML markup.

### Static / dynamic separation and `U64` dirty-bitmask diffing (`Web.Live.Template`)

When `live.syntax.json` expands a template, static markup (`live-el` tags, `live-text`, `live-attr`, `live-bool-attr`) is cleanly separated from dynamic slots (`live-dyn-text`, `live-dyn-attr`, `live-raw`, `live-node`, `live-when`, `live-each`):

1. **Template baking (`bake-live-template`):**
   - Coalesces adjacent static `live-text` chunks into one contiguous HTML fragment.
   - Produces a flat `static :: Array String` of `K + 1` static slices alongside `K` indexed dynamic slots (`0..K-1`).
   - Computes a 64-bit structural `fingerprint :: U64` (`Fnv`/`XxHash` over the static slices).
   - If a template node contains `<= 64` dynamic slots, its state is tracked by a single unboxed **`U64` dirty bitmask** (`bit-or-u64`, `bit-and-u64`, `trailing-zeros-u64`!). Templates exceeding 64 dynamic slots nest child `LiveTemplate` sub-blocks, each carrying its own `U64` mask.
2. **Dirty-bitmask diffing (`diff-live-slots`):**
   - Each live view session retains the prior slot hash vector (`Array U64`) or previous `LiveAssigns` epoch vector.
   - On state update, `diff-live-slots` compares new vs previous slot hashes/epochs, sets bit `i` in `dirty-mask :: U64` ONLY for slots whose value changed, and walks set bits in O(popcount(`dirty-mask`)) via `trailing-zeros-u64`!
   - **Zero unchanged serialization:** Unchanged slots are never HTML-escaped, formatted, or transmitted; `static[]` (`"s"`) is sent **once** on mount (or when an `@if` branch flips / `fingerprint` changes).
3. **Wire payload shapes:**
   - **Mount (`phx_reply` `{ status: "ok", response: { rendered: ... } }`):**
     - Object form: `{ "s": ["<div class=\"card\">Count: ", "</div>"], "0": "0", "t": 9823412 }`
     - Or compact tuple form: `[["<div class=\"card\">Count: ", "</div>"], ["0"]]`
   - **Incremental update (`"diff"` event):**
     - Sparse object: `{ "0": "1" }` (omits `"s"` completely!)
     - Or compact tuple diff: `[null, { "0": "1" }]`
   - **Conditionals (`@if` / `@else`):** Nested `RenderedNode` in the parent slot. Same branch updates emit only inner dirty indices (`{ "1": { "0": "new text" } }`); branch flips emit the new branch's `"s"` + initial slots (`{ "1": { "s": ["<p>", "</p>"], "0": "Loading" } }`).
   - **Loops (`@for`):** Emits comprehension `{ "s": ["<li id=\"", "\">", "</li>"], "k": ["row-1", "row-2"], "d": [["row-1", "Ada"], ["row-2", "Grace"]] }`, sharing `"s"` across all `N` rows!

### CSRF, origin validation, and signed session tokens (`Web.Live.View`)

LiveView upgrades must resist Cross-Site WebSocket Hijacking (CSWSH) and session tampering:

1. **Initial SSR HTML render:**
   - Generates a per-session random secret/salt via `Engine.Types.EntropyOps` (`engine-entropy-next-u64`).
   - Signs `<meta name="csrf-token" content="...">`, `data-phx-session` (encrypted/authenticated serialized initial mount params + principal + issued-at timestamp), and `data-phx-static` (HMAC-protected static metadata / view module ID) using `Crypto.Hmac` (`hmac-key HmacSha256 server-secret`, `hmac-tag`, URL-safe `Text.Base64`) alongside an `HttpOnly`, `SameSiteLax` session cookie (`Text.Cookie`).
2. **WebSocket upgrade & `phx_join` verification:**
   - Enforces strict `Origin` header allowlist verification during the HTTP/1.1 `101 Switching Protocols` (`Net.Http.WebSocket.Frame.ws-handshake-validate-h1-key-dma`) or RFC 8441 Extended `CONNECT` (`ws-rfc8441-validate-connect-dma`) handshake.
   - Inside `phx_join`, verifies the client-supplied `_csrf_token`, `session`, and `static` MAC tags using constant-time equality (`Crypto.Hmac.hmac-verify` -> `Crypto.ConstantTime.constant-bytes-equal`) and checks token TTL against `Engine.Types.ClockOps` (`engine-clock-wall-ns`) BEFORE invoking `View.mount`.

### Browser runtime (`packages/web/client/cinch-live.js`)

The self-contained ES2020 browser client provides:
- **`CinchLiveSocket` & `CinchChannel`:** Multiplexes all LiveView mounts (`lv:<id>`) and user pub/sub channels over one WebSocket using Phoenix-v2-compatible 5-element JSON frames `[join_ref, ref, topic, event, payload]`, with `phoenix` heartbeat ACK timeout detection (`4000`) and jittered exponential reconnect backoff (`10ms .. 10s`), `online`/`visibilitychange` recovery, and `popstate` navigation handling.
- **Template cache & `<template>` DOM morpher (`morphDOM`):** Merges sparse diffs (`mergeDiff`) against cached `s` chunks, renders via inert `<template>` fragment parsing, matches children by key (`data-phx-key`, `phx-key`, `data-cinch-key`, `id`) before falling back to positional tag matching, preserves focus + `selectionStart`/`selectionEnd`/`selectionDirection` + scroll offsets across reorders/updates, skips `phx-update="ignore"` subtrees, supports `phx-update="append"|"prepend"` streams, and guards active dirty form inputs from clobbering mid-keystroke.
- **Delegated `phx-*` / `data-cinch-*` events & hooks:** Single root delegation for `click`, `input`/`change`, `submit`, `focusin`/`focusout`, `keydown`/`keyup`, `window-*` events, `phx-key` filtering, `phx-debounce` (`ms` or `"blur"`, flushed on form submit), `phx-throttle`, `phx-value-*` extraction, `phx-disable-with` button locking, `FormData` serialization (with `_target`, `[]` arrays, checkbox hidden pairs), and `phx-hook` (`mounted`, `beforeUpdate`, `updated`, `destroyed`, `disconnected`, `reconnected`).

---

## 8. The Road to 2 Million Connections (`Web.Channel.*`, `Web.Scale`)

Phoenix's landmark benchmark (*"The Road to 2 Million WebSocket Connections"*) demonstrated that reaching 2,000,000 concurrent connections on a single server fails on conventional runtimes due to per-connection stack/heap footprints, shared scheduler/ETS lock contention, process/socket memory bloat, and OS kernel limits—long before CPU or NIC bandwidth saturates.

### Why stackful fibers hit a hard ceiling at WebSocket scale

As documented in [`design/effects-and-concurrency.md`](effects-and-concurrency.md), Cinch's structured green-thread fibers (`seed/runtime/src/sched.rs`) reserve an **8 MiB virtual stack** with a **64 KiB guard band** (`mprotect(PROT_NONE)`) per fiber:

| Resource (at 2,000,000 connections) | Stackful Fiber-per-Conn | Stackless `RawSlab` Actor (`Web.Channel.Runtime`) |
| --- | --- | --- |
| Virtual address space (stacks) | `2M × 8 MiB = 16 TiB` (exceeds 47-bit user VA space on some configs / huge page-table bloat) | **0 bytes** of per-connection call stacks (single reactor stack per OS core) |
| OS VMA mappings (`mmap` + `mprotect` guard) | `>= 2,000,000` VMAs (**30× over** Linux default `vm.max_map_count = 65,530`) | **~4 VMAs per core** (~128 VMAs total on 32 cores) |
| Physical RAM (conservative 64 KiB stack faulted + frame) | `>= 128 GiB` before socket or app buffers | **272 MB** connection slab (`128B` slot + `8B` meta per conn) |
| Cross-thread work stealing & RC atomics | Shared mutex run-queue + `cinch_mark_mt` atomic RC | Share-nothing per-core loop, **0 atomic RC**, `Engine.Ring.Spsc` lock-free rings |
| Idle read buffer pinning | 1 pinned recv buffer per parked `read` fiber (`2M × 4 KiB = 8 GiB`) | **0 pinned recv buffers** on idle conns (`io_uring` `IORING_REGISTER_PBUF_RING` shared pool) |

Stackful fibers remain the right abstraction for structured short-lived parallel workloads (`withScope`, blocking FFI, multi-step `Effect.Net` clients), whereas 10⁵–10⁶ persistent WebSocket connections demand **stackless, share-nothing event-loop actors**.

### Stackless 128-byte POD connection actors (`Web.Channel.Runtime`)

Every worker core `0 .. C-1` runs pinned (`Engine.Types.engine-spawn-pinned`) on its own OS thread, owning one contiguous 4 KiB-aligned `Engine.Mem.Slab.RawSlab` (`conn-slab`) of **128-byte fixed-stride POD slots** indexed by stale-proof 64-bit `Engine.Types.GenHandle` (`(gen << 32) | idx`, where `slab-next-gen` skips `0`):

```text
Offset   Size  Field                Description
------   ----  -------------------  ------------------------------------------------------
+0       4     fd :: I32            Kernel socket fd / fixed-file index (or Sim fd)
+4       2     core-id :: U16       Owning shard CoreId
+6       1     phase :: U8          ChIdle / ChJoining / ChJoined / ChHibernated / ChBackpressured / ChDraining / ChClosed
+7       1     flags :: U8          TLS/kTLS active, hibernated bit, read-paused bit, LiveView bit
+8       8     self-handle :: U64   GenHandle of this slot (ABA guard)
+16      8     hub-conn :: U64      GenHandle inside Net.Http.WebSocket.Hub (`WsHub`)
+24      8     ws-parser :: U64     Packed WsParserState (RFC 6455 incremental DFA + frag state)
+32      8     kernel-word :: U64   Packed Web.Channel.Kernel state (queue depth, watermarks, tokens)
+40      8     tx-head-off :: U64   Outbound ring/queue head pointer or DMA buffer handle
+48      8     tx-tail-off :: U64   Outbound ring/queue tail pointer
+56      4     tx-queued-bytes::U32 Pending outbound bytes against high-watermark
+60      4     rx-rate-tokens::U32  GCRA / token-bucket inbound message budget
+64      8     last-active-ns::U64  Monotonic timestamp for idle hibernation & heartbeat
+72      8     timer-handle :: U64  GenHandle in Engine.Timer.TimerWheel (hibernate/ping timer)
+80      8     app-slot :: U64      GenHandle into per-core LiveView / Channel app state slab
+88      8     principal-id :: U64  Authenticated principal / user ID hash
+96      8     frames-in :: U64     Telemetry counter
+104     8     frames-out :: U64    Telemetry counter
+112     8     drops-or-shed::U64   Bounded queue shed/backpressure counter
+120     8     reserved :: U64      Cache-line alignment padding (total = 128 bytes = 2x64B CL)
```

Notice the properties of this layout:
- **O(1) stale-handle immunity:** Any `TimerWheel` expiry, `io_uring` `IoToken` CQE, or `CoreMesh` message carrying an obsolete `GenHandle` fails `raw-slab-is-live conn-slab h` in 3 instructions with zero pointer chasing and zero use-after-free.
- **Per-core share-nothing I/O:**
  - On **Linux**, each core owns an `Engine.Reactor.Linux.LinuxReactor` (`IORING_SETUP_SINGLE_ISSUER | IORING_SETUP_DEFER_TASKRUN | IORING_SETUP_COOP_TASKRUN`), `SO_REUSEPORT` listener (`linux-tcp-listen-reuseport`), multishot `accept` (`linux-sqe-prep-accept-multishot`), registered fixed file descriptors (`linux-reactor-register-files`), and multishot `recv` (`linux-sqe-prep-recv-multishot`) pulling buffers dynamically from `IORING_REGISTER_PBUF_RING` (`Engine.Mem.DmaPool.dma-pool-fill-pbuf-ring`) so idle sockets hold zero buffer RAM. Outbound large frames use `IORING_OP_SEND_ZC` (`linux-sqe-prep-send-zc`).
  - On **macOS / Darwin**, each core owns an `Engine.Reactor.Darwin.DarwinReactor` (`kqueue` `EV_CLEAR` edge-triggered polling + `darwin-writev-dma` scatter-gather writes).
  - Inside **DST**, each core binds `Engine.Sim.sim-reactor-ops`.

### Cross-core fanout & `#[no-alloc]` hot broadcast encoding (`Web.Channel.PubSub`)

When a connection on Core `A` publishes a message to topic `T`:

1. **Single-encode broadcast (`#[no-alloc]`):** The publisher encodes the RFC 6455 WebSocket frame **once** into a page-aligned DMA buffer from `Engine.Mem.DmaPool` using `Net.Http.WebSocket.Frame.ws-frame-encode-headroom-raw` (writing the 2–10 byte WebSocket frame header into reserved headroom with zero payload copy!). For 10,000 subscribers, we allocate/format **1** frame buffer, not 10,000.
2. **Local O(K) fanout:** `Net.Http.WebSocket.Hub.ws-hub-publish` walks Core `A`'s intrusive doubly-linked topic subscriber list (`hub-subs`, 40-byte stride) in `O(K_local)` and queues the shared DMA slice onto each live local subscriber whose `Web.Channel.Kernel` outbound queue is below `high-watermark`.
3. **Lock-free cross-core fanout:** `ws-hub-publish` pushes **one** 64-byte `Engine.Types.MsgEnvelope` (`ws-msg-kind-publish`, carrying `topic-id`, shared payload DMA address/length, generation/epoch refcount token, and publish timestamp) into each peer core `B != A` through the `C × (C - 1)` `Engine.Ring.Spsc.CoreMesh` (`spsc-try-push-batch` over 128-byte cache-line-isolated `SpscRingHeader`).
4. **Peer drain:** Each peer core drains `ws-hub-drain-remote` on every reactor tick (`linux-reactor-tick` / `darwin-reactor-poll`), delivering locally in `O(K_peer)` with zero mutex contention and zero cross-core reference-counting traffic on individual subscriber slots; the shared DMA payload buffer releases deterministically once the last core decrements its shard ref-bit/counter.

### Idle hibernation

Connections sitting idle longer than `hibernate-after-ms` (default 30s, tracked via O(1) `Engine.Timer.TimerWheel` 32-byte intrusive nodes) transition `ChJoined -> ChHibernated`:
- Transient per-connection LiveView dynamic slot string caches and zlib/permessage-deflate scratch states are freed back to the pool immediately.
- Only the 128-byte `RawSlab` actor slot, topic memberships in `WsHub`, and compact state digest/fingerprint remain resident.
- On the next incoming WebSocket frame or `CoreMesh` topic publish, the actor promotes back to `ChJoined` in O(1) without re-running HTTP handshakes or re-joining topics.

### Bounded backpressure (`Web.Channel.Kernel` & `Web.Channel.Spec`)

Slow consumers cannot OOM the server or stall fast topic publishers:
- `Web.Channel.Kernel` defines a pure sans-I/O state machine tracking `phase` (`ChIdle`, `ChJoining`, `ChJoined`, `ChHibernated`, `ChBackpressured`, `ChDraining`, `ChClosed`), `queued-bytes`, `low-watermark`, `high-watermark`, `max-queue-depth`, and `inbound-tokens`:
  - Crossing `high-watermark` transitions `ChJoined -> ChBackpressured`, signaling the reactor to disarm `recv` (`darwin-reactor-disarm-read` / skip re-arm) and apply TCP backpressure.
  - Draining below `low-watermark` restores `ChBackpressured -> ChJoined` and resumes reads.
  - Exceeding `max-queue-depth` deterministically sheds/closes slow consumers (`1008 Policy Violation` / `ChDraining -> ChClosed`) rather than queuing unboundedly.
- `Web.Channel.Kernel` proves via `by bv_decide` that `queued-bytes <= max-queue-depth` is inductive across all enqueue/drain/drop/close events and `ChClosed` never enqueues or sends frames.
- `Web.Channel.Spec` verifies `ChannelMachine` refines `AbstractBoundedChannel` uncapped under `CINCH_MODEL_FAIL_ON_CAPPED=1` (`safety`, `stability`, `deadlock_free`, and `leads_to` drain/close liveness).

### ORSWOT Presence (`Web.Channel.Presence`)

`Web.Channel.Presence` tracks distributed online members and metadata per topic using an **Observed-Remove Set Without Tombstones (ORSWOT)** CRDT replicated over `Web.Channel.PubSub`:
- Each track entry is tagged `(topic, key, meta, tag = (core_or_node_id, lamport_seq))`, backed by a per-shard causal `VersionVector` (`Map NodeId U64`).
- Removing a key observes only the tags currently known in the local causal context—concurrent adds on other cores/nodes survive merge deterministically, eliminating lost updates and unbounded tombstones.
- Emits minimal delta `presence_diff` (`{ "joins": {...}, "leaves": {...} }`) and full `presence_state` payloads compatible with `CinchChannel` in `cinch-live.js`.
- Verified with `Effect.Test.Property` algebraic laws (commutativity, associativity, idempotence, and causal convergence across arbitrary out-of-order network partitions in `Web.Sim`).

### Quantitative memory budget & `Web.Scale`

For a target of **2,000,000 concurrent connections** across **32 cores** (`62,500` connections/core, `16,384` topics, avg `1.5` topic subscriptions/conn):

| Component | Sizing Formula | Per Core (32 cores) | Total (2M Conns) |
| --- | --- | --- | --- |
| `Web.Channel.Runtime` `conn-slab` (`RawSlab`, 128B stride + 8B meta) | `62,500 × 136 B` | ~8.5 MiB | ~272 MiB |
| `WsHub` `hub-conns` (`RawSlab`, 64B stride + 8B meta) | `62,500 × 72 B` | ~4.5 MiB | ~144 MiB |
| `WsHub` `hub-subs` (`RawSlab`, 40B stride + 8B meta, 1.5× conns) | `93,750 × 48 B` | ~4.5 MiB | ~144 MiB |
| `WsHub` `topics` slab (`64B hdr + 16,384 × 16B`) | `262 KiB` | ~0.26 MiB | ~8.4 MiB |
| `Engine.Timer.TimerWheel` (1 timer/conn, 32B node + 8 KiB buckets) | `62,500 × 32 B` | ~2.0 MiB | ~64 MiB |
| `Engine.Mem.DmaPool` (`IORING_REGISTER_PBUF_RING`, 4,096 × 4 KiB/core) | `4,096 × 4 KiB` | ~16.0 MiB | ~512 MiB |
| `Engine.Ring.Spsc.CoreMesh` (`32 × 31` rings × `1024 × 64B`) | `31 × 64.4 KiB` | ~2.0 MiB | ~64 MiB |
| `Engine.Security.Dos.DosGuard` + `RouterFrozen` | fixed per core | ~2.0 MiB | ~64 MiB |
| **Total Cinch user-space slabs** | | **~39.8 MiB / core** | **~1.27 GiB total** |

*(Note: OS kernel TCP socket structs and receive/send skb budgets scale separately—on Linux with tuned `tcp_rmem`/`tcp_wmem` `4096 16384 65536`, 2M mostly-idle sockets occupy ~6–10 GiB kernel memory, fitting comfortably inside a standard 32–64 GiB host).*

`Web.Scale` exposes three operational tools callable at server boot or via CLI diagnostics:
- **`scale-memory-budget :: ScaleConfig -> ScaleMemoryReport`**: computes exact per-core and cluster slab byte totals, `mmap` VMA count, and estimated kernel `tcp_mem` footprint before allocating anything.
- **`scale-shard-plan :: U32 -> U32 -> ShardPlan`**: maps target connection capacity and physical CPU cores into pinned `CoreId` assignments, `SO_REUSEPORT` listener counts, `DmaPool` ring depths, and `CoreMesh` SPSC ring capacities (always power-of-two).
- **`scale-doctor :: ScaleConfig ->{IO r} List ScaleFinding`**: inspects live OS limits (`RLIMIT_NOFILE`, Linux `/proc/sys/vm/max_map_count`, `net.core.somaxconn`, `net.ipv4.tcp_max_syn_backlog`, `net.ipv4.ip_local_port_range`, `net.core.rmem_max`/`wmem_max`, `io_uring` `SINGLE_ISSUER` capability, and `ulimit -l` memlock), reporting `Pass` / `Warn` / `Fail` findings with exact remediation thresholds before accepting traffic.

---

## 9. Unified Server (`Web.Server`) and Deterministic Simulation (`Web.Sim`)

### `Web.Server`

`Web.Server` composes `Net.Http.Server` (`ProtoAuto` single-port TCP+UDP auto-detection for HTTP/1.1, H2C/H2, QUIC HTTP/3, gRPC, Static files, and RFC 6455 / RFC 8441 WebSockets) with `Web.Api`, `Web.Directive`, `Web.Resource.Machine`, `Web.Live.View`, and `Web.Channel.Runtime`:

- **Tier-1 fast path (`#[no-alloc]`):** Static JSON/plaintext API endpoints, `Net.Http.Static` assets (`.zst`/`.br`/`.gz` negotiation, `ETag` `304`, `sendfile`), and steady-state `Web.Channel.Runtime` WebSocket broadcasts stay 100% inside DMA slabs with zero heap allocations.
- **Tier-2 dynamic path:** Directives, `Web.Resource.Machine` callbacks, JSON/Multipart decoding, HTML/LiveView rendering, and LiveView diff serialization execute per request/event with region-scoped safety and bounded DoS deadlines (`Engine.Security.Dos`).
- **Graceful shutdown:** Marks listeners draining, sends HTTP/2 `GOAWAY` / HTTP/3 `GOAWAY` and WebSocket `1001 Going Away` close frames (`ws-encode-close-dma`), drains in-flight requests within `shutdown-grace-ms`, and releases every DMA slab cleanly.

### `Web.Sim`

`Web.Sim` binds `Web.Server` directly to `Engine.Sim` (`sim-reactor-ops`, `sim-clock-ops`, `sim-entropy-ops`) so full end-to-end tests run deterministically in a single process with zero wall-clock sleeps:

- Exercises HTTP/1.1, HTTP/2, HTTP/3, and WebSocket upgrades across `sim-tcp-pair` and `sim-udp-bind` with injected packet drops, reordering, RSTs (`sim-tcp-inject-rst`), partial writes, and slowloris stalls.
- Verifies LiveView mount, CSRF rejection on forged origins/tokens, `U64` dirty-bitmask diff correctness, and reconnect state recovery across simulated network partitions (`sim-world-block-link` / `sim-world-heal-link`).
- Verifies multi-core `Web.Channel.PubSub`, bounded backpressure shedding under slow readers, idle hibernation wakeups, and ORSWOT `Web.Channel.Presence` convergence via `sim-world-trace-hash`.

---

## 10. Verification strategy

`cinch/web` enforces four complementary verification layers:

1. **Syntax island & editor verification:** `tools/cinch-malleable` runs all inline `"tests"` in `packages/web/syntax/html.syntax.json` and `packages/web/syntax/live.syntax.json`, verifies negative syntax errors, generates Tree-sitter grammars (`tree-sitter generate` + `parse`), and checks LSP origin round-tripping.
2. **Bit-vector & model-checked kernels:** `Web.Resource.Kernel` + `Web.Resource.Spec` and `Web.Channel.Kernel` + `Web.Channel.Spec` discharge `by bv_decide` LRAT proofs and uncapped `machine` / `refines` obligations (`CINCH_MODEL_FAIL_ON_CAPPED=1`) on both the Rust seed and Stage 3 self-hosted compiler.
3. **Zero-alloc hot-path assertions:** `Engine.Types.engine-thread-alloc-count` and `engine-thread-atomic-rc-count` assert **0 allocations** and **0 atomic RC operations** across steady-state `Web.Api` `RouterFrozen` dispatch, `Web.Channel.PubSub` cross-core fanout, and `Web.Channel.Runtime` actor ticks.
4. **Property & DST suites:** `Effect.Test.Property` tests HTML escaping round-trips, `Web.Api` `Href` ↔ `RouterFrozen` consistency, and ORSWOT CRDT lattice laws; `Web.Sim` runs deterministic multi-node fault-injection scenarios; Node/browser tests verify `packages/web/client/cinch-live.js` wire framing, diff merging, keyed DOM morphing, focus/selection preservation, and reconnect behavior.
