# `cinch/web`

A high-throughput, formally verified, batteries-included web framework for **Cinch** combining **Webmachine** RFC 9110 resource decision graphs, **Akka-HTTP** composable directives with lexical capability injection, **Servant** API-as-data specifications, **Phoenix LiveView / HEEx** syntax islands with `U64` dirty-bitmask diffing, and share-nothing **2M-connection** WebSocket channel actors (`RawSlab` + `Engine.Reactor` + `CoreMesh` + ORSWOT `Presence`).

See the full architectural specification in [`design/web-framework.md`](../../design/web-framework.md).

---

## Quick start

Add `cinch/web` as a path dependency in your project's `.cinchpkg`:

```json
{
  "schema": 2,
  "name": "acme/my-web-app",
  "version": "0.1.0",
  "modules": [{ "name": "Main", "path": "Main.cinch" }],
  "order": ["Main"],
  "dependencies": [
    { "name": "cinch/web", "source": "path", "path": "../packages/web" }
  ]
}
```

### 1. HTML syntax island (`html.syntax.json`) + Directives + Lexical capabilities

```cinch
module App.Home where
  import Web
  import Web.Html as Html
  import syntax "../packages/web/syntax/html.syntax.json" as html

  render-greeting :: using (auth :: Principal) => String -> HtmlNode
  render-greeting subtitle = html!{
    <section class="hero">
      <h1>Welcome, #{auth.display-name}</h1>
      <p>{subtitle}</p>
      <input type="text" name="query" disabled>
      <button on:click={refresh-profile}>Refresh &amp; Sync</button>
    </section>
  }

  home-route :: using (signer :: SessionSigner) => Route {IO r}
  home-route =
    (dir-get <&> dir-path-exact "/" <&> dir-require-session)
      (\((), (), user) ->
        with (auth = user) in
        respond-html status-ok (render-greeting "All systems green."))
```

### 2. Typed Servant API-as-data (`Web.Api`)

```cinch
module App.Api where
  import Web

  get-user-ep :: ApiEndpoint UserId (Option String) UserDto
  get-user-ep =
    lit "users"
      (capture "id" path-u64
        (qparam "view" query-string
          (get-json status-ok user-codec user-schema)))

  -- One definition compiles to all four targets:
  --   1. Startup-frozen `Net.Http.Router.RouterFrozen` (`compile-api-router`)
  --   2. Typed internal `Href` links (`href-for get-user-ep uid (Some "full")`)
  --   3. OpenAPI 3.1 JSON (`api-to-openapi`)
  --   4. Typed `Effect.Http` client calls (`api-client`)
```

### 3. LiveView (`live.syntax.json` + `cinch-live.js`)

```cinch
module App.CounterLive where
  import Web
  import Web.Live.Template as Live
  import syntax "../packages/web/syntax/live.syntax.json" as live

  data CounterMsg where
    Inc :: CounterMsg
    Dec :: CounterMsg
    SetStep :: String -> CounterMsg

  render :: CounterState -> LiveNode
  render state = live!{
    <div class="counter" data-theme={state.theme}>
      <h2>Count: #{int-to-string state.count}</h2>
      <button phx-click={Dec} phx-throttle="100">-</button>
      <button phx-click={Inc} phx-throttle="100">+</button>
      <form phx-change={SetStep}>
        <input type="number" name="step" value={int-to-string state.step} phx-debounce="200">
      </form>
      @if {state.count > 10} {
        <p class="badge">Double digits!</p>
      } @else {
        <p class="muted">Keep clicking.</p>
      }
      <ul>
        @for entry in {state.history} {
          <li id={entry.id}>#{entry.label}</li>
        }
      </ul>
    </div>
  }
```

Include the zero-dependency ES2020 browser client in your document layout:

```html
<meta name="csrf-token" content="...">
<div id="counter" data-phx-main data-phx-session="..." data-phx-static="...">...</div>
<script defer src="/__cinch/cinch-live.js"></script>
<script>
  window.addEventListener("DOMContentLoaded", () => {
    const liveSocket = new CinchLiveSocket("/live", {
      params: () => ({ _csrf_token: document.querySelector('meta[name="csrf-token"]').content })
    });
    liveSocket.connect();
  });
</script>
```

*(Or add `data-auto-connect data-endpoint="/live"` to the `<script>` tag for zero-JS auto-bootstrap.)*

### 4. High-scale WebSocket channels & capacity preflight (`Web.Scale`)

```cinch
module App.Cluster where
  import Web

  preflight :: ScaleConfig ->{IO r} ScaleMemoryReport
  preflight cfg = do
    let report = scale-memory-budget cfg
    let plan   = scale-shard-plan cfg.target-conns cfg.core-count
    let _findings = scale-doctor cfg
    report
```

---

## Architecture & Module Catalog

| Layer | Module / Artifact | Purpose |
| --- | --- | --- |
| Foundation | `Web.Types` | Shared web types (`MediaType`, `ETag`, `SafeHtml`, `Href`, `Principal`, `CsrfToken`, `SignedToken`) over `Net.Http.Types`. |
| Codecs | `Web.Codec` | Typed `BodyDecoder`/`BodyEncoder`, `PathCodec`, `QueryCodec`, `HeaderCodec`, `JsonSchema` over `Text.{Json,Cookie,Uri,Multipart,Codec}`. |
| Markup | `Web.Html` | Pure DOM AST + SIMD HTML escaping (`Text.Html`) + hygienic `html-*` helpers. |
| Resource | `Web.Resource.Kernel` | Single-source-of-truth sans-I/O RFC 9110 Webmachine decision automaton + `by bv_decide` LRAT proofs. |
| Resource | `Web.Resource.Spec` | Compile-time `machine` / `refines` model (`WebResourceMachine` refines `AbstractHttpResource`, uncapped). |
| Resource | `Web.Resource.Machine` | RFC 9110 execution driver writing through `Net.Http.Types`'s `%1` linear `ResponseWriter`. |
| Directives | `Web.Directive` | Composable Akka-HTTP `Directive e a` (`<&>`, `<\|>`, `recover-rejections`) + `Rejection` algebra + lexical `using (...) =>` capabilities. |
| API-as-Data | `Web.Api` | Servant-style typed API AST compiling to `Net.Http.Router.RouterFrozen`, `Href`, OpenAPI 3.1 JSON, and `Effect.Http` clients. |
| LiveView | `Web.Live.Template` | Static/dynamic template baking (`static[]` coalescing + `U64` dirty-bitmask diffing + keyed loops) + hygienic `live-*` helpers. |
| LiveView | `Web.Live.View` | Server lifecycle (`mount`, `handle-params`, `handle-event`, `handle-info`, `render`) + HMAC-SHA256 CSRF/session tokens (`Crypto.Hmac`). |
| Channels | `Web.Channel.Kernel` | Sans-I/O channel lifecycle, bounded outbound watermarks, backpressure, and hibernation transitions + `by bv_decide` proofs. |
| Channels | `Web.Channel.Spec` | `ChannelMachine` (`machine` / `refines`) verified uncapped under `CINCH_MODEL_FAIL_ON_CAPPED=1`. |
| Channels | `Web.Channel.PubSub` | Per-core + cross-core fanout over `Net.Http.WebSocket.Hub` (`WsHub`) + `Engine.Ring.Spsc` (`CoreMesh`) + `#[no-alloc]` single-encode frames. |
| Presence | `Web.Channel.Presence` | Causal ORSWOT CRDT presence tracking (`presence_state` / `presence_diff`) over `Web.Channel.PubSub`. |
| Channels | `Web.Channel.Runtime` | 2M-connection stackless `RawSlab` 128B POD actors + `GenHandle`, per-core `Engine.Reactor` (`io_uring`/`kqueue`), `DmaPool`, `TimerWheel` hibernation. |
| Server | `Web.Server` | Multi-protocol server shell integrating `Net.Http.Server` (`ProtoAuto` H1/H2/H3/WebSocket/Static), `DosGuard`, `CoarseClockCache`, LiveView, & Channels. |
| Operations | `Web.Scale` | `scale-memory-budget`, `scale-shard-plan`, and `scale-doctor` OS/DMA capacity diagnostics. |
| Testing | `Web.Sim` | Zero-drift Deterministic Simulation Testing (`Engine.Sim.SimWorld r`) across HTTP, LiveView, Channels, and Presence. |
| Facade | `Web` | Re-exports the complete public `Web.*` API. |
| Syntax | [`syntax/html.syntax.json`](syntax/html.syntax.json) | v1 data-only HTML island (`html!{...}`) with void tags, entities, components, fragments, `on:*` events, and `${}`/`#{}`/`{}`/`@{}` splices. |
| Syntax | [`syntax/live.syntax.json`](syntax/live.syntax.json) | v1 data-only LiveView/HEEx island (`live!{...}`) adding static/dynamic separation, `phx-*` directives, `@if`/`@else`, and `@for` loops. |
| Client | [`client/cinch-live.js`](client/cinch-live.js) | ES2020 browser client (`CinchLiveSocket`, `CinchChannel`, `morphDOM`, focus/selection preservation, `phx-*` delegation, form serialization, heartbeat, backoff). |

---

## Syntax Island Helper Contract

Cinch restricts qualified symbols to 2 segments (`ModuleOrAlias.symbol`), so modules expanding `html!{...}` / `live!{...}` import `import Web.Html as Html` and `import Web.Live.Template as Live`.

### `syntax/html.syntax.json` -> `Web.Html` (`import Web.Html as Html`)

| Helper | Expected Type Signature |
| --- | --- |
| `Html.html-el` | `String -> List HtmlAttr -> List HtmlNode -> HtmlNode` |
| `Html.html-text` | `String -> HtmlNode` |
| `Html.html-raw` | `SafeHtml -> HtmlNode` |
| `Html.html-node` | `forall a. HtmlChild a => a -> HtmlNode` |
| `Html.html-frag` | `List HtmlNode -> HtmlNode` |
| `Html.html-comment` | `String -> HtmlNode` |
| `Html.html-attr` | `forall a. HtmlAttrValue a => String -> a -> HtmlAttr` |
| `Html.html-bool-attr` | `String -> HtmlAttr` |
| `Html.html-on` | `forall h. HtmlEventHandler h => String -> h -> HtmlAttr` |

### `syntax/live.syntax.json` -> `Web.Live.Template` (`import Web.Live.Template as Live`)

| Helper | Expected Type Signature |
| --- | --- |
| `Live.live-el` | `String -> List LiveAttr -> List LiveNode -> LiveNode` |
| `Live.live-text` | `String -> LiveNode` |
| `Live.live-dyn-text` | `forall a. LiveText a => a -> LiveNode` |
| `Live.live-raw` | `SafeHtml -> LiveNode` |
| `Live.live-node` | `forall a. LiveChild a => a -> LiveNode` |
| `Live.live-frag` | `List LiveNode -> LiveNode` |
| `Live.live-comment` | `String -> LiveNode` |
| `Live.live-attr` | `String -> String -> LiveAttr` |
| `Live.live-bool-attr` | `String -> LiveAttr` |
| `Live.live-dyn-attr` | `forall a. LiveAttrValue a => String -> a -> LiveAttr` |
| `Live.live-event` | `forall ev. LiveEventBinding ev => String -> ev -> LiveAttr` |
| `Live.live-when` | `Bool -> LiveNode -> LiveNode -> LiveNode` |
| `Live.live-each` | `forall a. List a -> (a -> LiveNode) -> LiveNode` |

---

## `cinch-live.js` Wire JSON Format

1. **Multiplexed Channel Frame (5-element array):**
   ```json
   [join_ref, ref, topic, event, payload]
   ```
   - Heartbeat: `[null, "1", "phoenix", "heartbeat", {}]`
   - LiveView join: `["1", "1", "lv:counter", "phx_join", { "url": "...", "session": "...", "static": "...", "params": { "_csrf_token": "..." } }]`
   - Join reply: `["1", "1", "lv:counter", "phx_reply", { "status": "ok", "response": { "rendered": { "s": ["<div>Count: ", "</div>"], "0": "0", "t": 12345 } } }]`
   - Client DOM event: `["1", "2", "lv:counter", "event", { "type": "click", "event": "inc", "value": {} }]`
   - Server incremental diff (omits cached `s`): `[null, null, "lv:counter", "diff", { "0": "1" }]`
   - Also accepts compact `[static[], dynamicSlots]` tuples (e.g., `[["<div>", "</div>"], ["0"]]` on mount and `[null, { "0": "1" }]` on diff).
   - Loops (`@for`): `{ "s": ["<li id=\"", "\">", "</li>"], "k": ["1", "2"], "d": [["1", "Ada"], ["2", "Grace"]] }`.

---

## Verification & Testing

### Syntax islands & Tree-sitter grammar generation

Validate `html.syntax.json` and `live.syntax.json` expansions with `tools/cinch-malleable`:

```sh
cargo run --manifest-path tools/cinch-malleable/Cargo.toml -- expand path/to/View.cinch
cargo test --manifest-path tools/cinch-malleable/Cargo.toml
```

### Browser client (`cinch-live.js`)

Run unit, diff-merging, form-serialization, heartbeat/reconnect, and DOM-morph checks in Node 22+:

```sh
node -e 'const live = require("./packages/web/client/cinch-live.js"); console.log(Object.keys(live));'
```

### Formal models, `#[no-alloc]` budgets, & DST (planned `.cinch` implementation gates)

Once the `.cinch` library modules (`Web.*`) are implemented alongside the package manifest:

```sh
# Uncapped compile-time TLA+-style model verification (Web.Resource.Spec, Web.Channel.Spec)
CINCH_MODEL_FAIL_ON_CAPPED=1 cinch check packages/web/Web.cinch

# Deterministic Simulation Testing & property suites
cinch run packages/web/tests/Main.cinch

# Stage 3 self-hosted parity verification
tooling/run-stage-targets.sh --stage 3 packages/web/tests/Main.cinch
```
