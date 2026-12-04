//! Executable integration cases against the real native Cinch language server.
use crate::engine::utf16_position;
use crate::lsp::{path_uri, read_frame, write_frame, Bridge};
use cinch_bootstrap::json::{obj, Json};
use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;
use std::path::Path;

const SOURCE: &str = "module Main where\n  import Ui\n  import syntax \"../syntax/html.syntax.json\" as html\n  greeting :: String\n  greeting = \"hello\"\n  person :: String -> Html\n  person name = html!{<p>🦊 {greeting}{name}</p>}\n  main :: Int\n  main = 0\n";
const CHECKOUT: &str = "module Main where\n  import Checkout\n  main :: Int\n  main = case send-Checkout-Buyer-Order (start-Checkout-Buyer ()) 21 of\n    (endpoint, packet) -> 0\n";
const TACTIC: &str = "module Main where\n  import syntax \"../syntax/by.syntax.json\" as by\n  bad :: (i :: Nat) -> (n :: Nat) -> Fin n\n  bad i n = Fin i (by!{ linear })\n  main :: Int\n  main = 0\n";
fn s(value: &str) -> Json {
    Json::Str(value.to_owned())
}
fn n(value: usize) -> Json {
    Json::Int(value as i128)
}
fn send(
    bridge: &mut Bridge,
    method: &str,
    params: Json,
    id: Option<usize>,
) -> Result<Vec<Json>, String> {
    let mut message = obj([
        ("jsonrpc", s("2.0")),
        ("method", s(method)),
        ("params", params),
    ]);
    if let Some(id) = id {
        message.as_object_mut().unwrap().insert("id".into(), n(id));
    }
    bridge
        .handle(message)
        .map_err(|error| format!("{method}: {error}"))
}
fn initialized(here: &Path) -> Result<Bridge, String> {
    let mut bridge = Bridge::new(here).map_err(|error| error.to_string())?;
    let messages = send(&mut bridge, "initialize", obj([]), Some(1))?;
    ensure(
        messages
            .iter()
            .any(|message| message.get("id") == Some(&n(1)) && message.get("result").is_some()),
        "native server did not answer initialize",
        &messages,
    )?;
    Ok(bridge)
}
fn open(
    bridge: &mut Bridge,
    versions: &mut BTreeMap<String, usize>,
    uri: &str,
    source: &str,
) -> Result<Vec<Json>, String> {
    let version = versions.entry(uri.to_owned()).or_insert(0);
    *version += 1;
    if bridge.documents.contains_key(uri) {
        send(
            bridge,
            "textDocument/didChange",
            obj([
                (
                    "textDocument",
                    obj([("uri", s(uri)), ("version", n(*version))]),
                ),
                (
                    "contentChanges",
                    Json::Array(vec![obj([("text", s(source))])]),
                ),
            ]),
            None,
        )
    } else {
        send(
            bridge,
            "textDocument/didOpen",
            obj([(
                "textDocument",
                obj([
                    ("uri", s(uri)),
                    ("languageId", s("cinch")),
                    ("version", n(*version)),
                    ("text", s(source)),
                ]),
            )]),
            None,
        )
    }
}
fn request(
    bridge: &mut Bridge,
    method: &str,
    uri: &str,
    source: &str,
    needle: &str,
) -> Result<Json, String> {
    let byte = source
        .find(needle)
        .ok_or_else(|| format!("test needle missing: {needle}"))?;
    let (line, character) = utf16_position(source, source[..byte].chars().count());
    let messages = send(
        bridge,
        method,
        obj([
            ("textDocument", obj([("uri", s(uri))])),
            (
                "position",
                obj([("line", n(line)), ("character", n(character))]),
            ),
        ]),
        Some(9),
    )?;
    response(messages, 9)
}
fn response(messages: Vec<Json>, id: usize) -> Result<Json, String> {
    let message = messages
        .iter()
        .find(|message| message.get("id") == Some(&n(id)))
        .ok_or_else(|| format!("no response for {id}: {messages:?}"))?;
    message
        .get("result")
        .cloned()
        .ok_or_else(|| format!("native request failed: {}", message.to_canonical()))
}
fn diagnostics<'a>(messages: &'a [Json], uri: Option<&str>, errors_only: bool) -> Vec<&'a Json> {
    messages
        .iter()
        .filter(|message| message.get_str("method") == Some("textDocument/publishDiagnostics"))
        .filter_map(|message| message.get("params"))
        .filter(|params| {
            uri.map(|uri| params.get_str("uri") == Some(uri))
                .unwrap_or(true)
        })
        .filter_map(|params| params.get("diagnostics").and_then(Json::as_array))
        .flat_map(|diagnostics| diagnostics.iter())
        .filter(|diagnostic| !errors_only || diagnostic.get_i64("severity") == Some(1))
        .collect()
}
fn ensure(condition: bool, reason: &str, actual: &impl std::fmt::Debug) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("{reason}: {actual:?}"))
    }
}
fn clean(messages: &[Json]) -> Result<(), String> {
    ensure(
        diagnostics(messages, None, true).is_empty(),
        "unexpected native error diagnostics",
        &messages,
    )
}
fn start(diagnostic: &Json) -> Result<&Json, String> {
    diagnostic
        .get("range")
        .and_then(|range| range.get("start"))
        .ok_or_else(|| format!("missing mapped range: {diagnostic:?}"))
}

pub fn run_tests(here: &Path) -> Result<usize, String> {
    let mut cases = 0;
    // Framing uses UTF-8 byte counts (not scalar or UTF-16 lengths), and supports adjacent frames.
    let wire = obj([
        ("jsonrpc", s("2.0")),
        ("id", n(23)),
        ("result", s("🦊 café")),
    ]);
    let mut bytes = Vec::new();
    write_frame(&mut bytes, &wire).map_err(|error| error.to_string())?;
    write_frame(&mut bytes, &Json::Null).map_err(|error| error.to_string())?;
    let mut input = Cursor::new(bytes);
    ensure(
        read_frame(&mut input).map_err(|error| error.to_string())? == Some(wire),
        "UTF-8 frame roundtrip",
        &input,
    )?;
    ensure(
        read_frame(&mut input).map_err(|error| error.to_string())? == Some(Json::Null),
        "adjacent frame roundtrip",
        &input,
    )?;
    ensure(
        read_frame(&mut input)
            .map_err(|error| error.to_string())?
            .is_none(),
        "clean frame EOF",
        &input,
    )?;
    ensure(
        read_frame(&mut Cursor::new(b"Content-Length: 4\r\n\r\n{")).is_err(),
        "truncated body accepted",
        &"truncated frame",
    )?;
    cases += 1;

    let mut bridge = initialized(here)?;
    let uri = path_uri(&here.join("examples/LspProbe.cinch"));
    let library = here.join("libraries/Checkout.cinch");
    let library_uri = path_uri(&library);
    let mut versions = BTreeMap::new();
    let notifications = open(&mut bridge, &mut versions, &uri, SOURCE)?;

    // 01: A clean expansion must produce actual native diagnostics, with no errors.
    ensure(
        notifications
            .iter()
            .any(|message| message.get_str("method") == Some("textDocument/publishDiagnostics")),
        "clean source received no native diagnostics",
        &notifications,
    )?;
    clean(&notifications)?;
    cases += 1;

    // 02: A supplementary-plane character before the hole must not shift native hover.
    let hover = request(
        &mut bridge,
        "textDocument/hover",
        &uri,
        SOURCE,
        "greeting}{name}",
    )?;
    ensure(
        !hover.is_null() && hover.to_canonical().contains("String"),
        "Unicode hole hover lost String",
        &hover,
    )?;
    cases += 1;

    // 03: Definition locations point to original files and original declaration lines.
    let definition = request(
        &mut bridge,
        "textDocument/definition",
        &uri,
        SOURCE,
        "greeting}{name}",
    )?;
    ensure(
        definition.get_str("uri") == Some(uri.as_str()),
        "definition URI is not original",
        &definition,
    )?;
    ensure(
        start(&definition)?.get_i64("line") == Some(3),
        "definition declaration line changed",
        &definition,
    )?;
    cases += 1;

    // 04: Only contiguous copied tokens survive; their coordinates are original UTF-16.
    let tokens = response(
        send(
            &mut bridge,
            "textDocument/semanticTokens/full",
            obj([("textDocument", obj([("uri", s(&uri))]))]),
            Some(10),
        )?,
        10,
    )?;
    let data = tokens
        .get("data")
        .and_then(Json::as_array)
        .ok_or_else(|| format!("missing native semantic tokens: {tokens:?}"))?;
    ensure(data.len() % 5 == 0, "invalid semantic token encoding", data)?;
    let byte = SOURCE.find("greeting}{name}").unwrap();
    let (wanted_line, wanted_character) = utf16_position(SOURCE, SOURCE[..byte].chars().count());
    let (mut line, mut character) = (0, 0);
    let mut found = false;
    for token in data.chunks_exact(5) {
        let delta_line = token[0].as_usize().ok_or("invalid semantic line")?;
        let delta_character = token[1].as_usize().ok_or("invalid semantic character")?;
        line += delta_line;
        character = if delta_line == 0 {
            character + delta_character
        } else {
            delta_character
        };
        found |= (line, character, token[2].as_usize()) == (wanted_line, wanted_character, Some(8));
    }
    ensure(
        found,
        "greeting token not at original UTF-16 position",
        &tokens,
    )?;
    cases += 1;

    // 05: Native type errors in copied host holes map to that original source line.
    let broken = SOURCE.replace("{name}", "{name + 1}");
    let notifications = open(&mut bridge, &mut versions, &uri, &broken)?;
    let errors = diagnostics(&notifications, Some(&uri), true);
    ensure(
        !errors.is_empty(),
        "host hole type error disappeared",
        &notifications,
    )?;
    ensure(
        start(errors[0])?.get_i64("line") == Some(6),
        "host type error line not mapped",
        &errors,
    )?;
    open(&mut bridge, &mut versions, &uri, SOURCE)?;
    cases += 1;

    // 06: Unfinished syntax closes the stale backend document and can be reopened.
    let notifications = open(
        &mut bridge,
        &mut versions,
        &uri,
        &SOURCE.replace("</p>}", ""),
    )?;
    ensure(
        diagnostics(&notifications, Some(&uri), false)
            .iter()
            .any(|diagnostic| diagnostic.get_str("source") == Some("cinch-syntax")),
        "unfinished markup did not report syntax diagnostic",
        &notifications,
    )?;
    open(&mut bridge, &mut versions, &uri, SOURCE)?;
    let hover = request(
        &mut bridge,
        "textDocument/hover",
        &uri,
        SOURCE,
        "greeting}{name}",
    )?;
    ensure(
        !hover.is_null(),
        "hover did not recover after malformed syntax",
        &hover,
    )?;
    cases += 1;

    // 07: Generated protocol API navigation goes to the source library, including reopen.
    let notifications = open(&mut bridge, &mut versions, &uri, CHECKOUT)?;
    clean(&notifications)?;
    let hover = request(
        &mut bridge,
        "textDocument/hover",
        &uri,
        CHECKOUT,
        "start-Checkout-Buyer",
    )?;
    ensure(
        hover.to_canonical().contains("CheckoutBuyerP0"),
        "generated library API hover missing endpoint type",
        &hover,
    )?;
    let definition = request(
        &mut bridge,
        "textDocument/definition",
        &uri,
        CHECKOUT,
        "start-Checkout-Buyer",
    )?;
    ensure(
        definition.get_str("uri") == Some(library_uri.as_str()),
        "generated library definition URI not original",
        &definition,
    )?;
    ensure(
        start(&definition)?.get_i64("line") == Some(3),
        "generated library definition line not original",
        &definition,
    )?;
    let original_target = bridge
        .generated
        .get(&library_uri)
        .cloned()
        .ok_or("missing generated library identity")?;
    let library_source = fs::read_to_string(&library).map_err(|error| error.to_string())?;
    let notifications = open(&mut bridge, &mut versions, &library_uri, &library_source)?;
    clean(&notifications)?;
    ensure(
        bridge.generated.get(&library_uri) == Some(&original_target),
        "reopened library changed shadow identity",
        &bridge.generated,
    )?;
    open(&mut bridge, &mut versions, &uri, SOURCE)?;
    cases += 1;

    // 08: Library-first/close/reload keeps one module and monotonic consumer versions.
    {
        let mut bridge = initialized(here)?;
        bridge.forwarded = Some(Vec::new());
        let mut versions = BTreeMap::new();
        clean(&open(
            &mut bridge,
            &mut versions,
            &library_uri,
            &library_source,
        )?)?;
        let original_target = bridge
            .generated
            .get(&library_uri)
            .cloned()
            .ok_or("missing library-first identity")?;
        clean(&open(&mut bridge, &mut versions, &uri, CHECKOUT)?)?;
        ensure(
            bridge.generated.get(&library_uri) == Some(&original_target),
            "consumer changed library-first identity",
            &bridge.generated,
        )?;
        send(
            &mut bridge,
            "textDocument/didClose",
            obj([("textDocument", obj([("uri", s(&library_uri))]))]),
            None,
        )?;
        clean(&open(&mut bridge, &mut versions, &uri, CHECKOUT)?)?;
        ensure(
            bridge.generated.get(&library_uri) == Some(&original_target),
            "reload changed closed library identity",
            &bridge.generated,
        )?;
        let main_target = bridge
            .generated
            .get(&uri)
            .ok_or("missing consumer shadow URI")?;
        let forwarded = bridge.forwarded.as_ref().unwrap();
        let main_messages: Vec<&Json> = forwarded
            .iter()
            .filter(|message| {
                message
                    .get("params")
                    .and_then(|params| params.get("textDocument"))
                    .and_then(|document| document.get_str("uri"))
                    == Some(main_target.as_str())
            })
            .collect();
        let methods: Vec<&str> = main_messages
            .iter()
            .filter_map(|message| message.get_str("method"))
            .collect();
        ensure(
            methods == ["textDocument/didOpen", "textDocument/didChange"],
            "consumer backend open/change sequence changed",
            &main_messages,
        )?;
        let backend_versions: Vec<Option<i64>> = main_messages
            .iter()
            .map(|message| {
                message
                    .get("params")
                    .and_then(|params| params.get("textDocument"))
                    .and_then(|document| document.get_i64("version"))
            })
            .collect();
        ensure(
            backend_versions == [Some(1), Some(2)],
            "consumer backend versions are not monotonic",
            &main_messages,
        )?;
    }
    cases += 1;

    // 09: Do not substitute a generic tactic error: preserve the real native goal.
    let notifications = open(&mut bridge, &mut versions, &uri, TACTIC)?;
    let errors = diagnostics(&notifications, Some(&uri), true);
    ensure(
        !errors.is_empty(),
        "failed tactic produced no native error",
        &notifications,
    )?;
    ensure(
        errors[0]
            .get_str("message")
            .unwrap_or("")
            .contains("could not prove `i < n`"),
        "native tactic failure no longer reports the expected real goal",
        &errors,
    )?;
    let start = start(errors[0])?;
    ensure(
        start.get_i64("line") == Some(3),
        "tactic failure line is not original",
        &errors,
    )?;
    let line = TACTIC.lines().nth(3).unwrap();
    let column = start
        .get("character")
        .and_then(Json::as_usize)
        .ok_or("missing tactic diagnostic character")?;
    ensure(
        column >= line.find("by!").unwrap() && column < line.find('}').unwrap() + 1,
        "tactic failure not mapped inside original notation",
        &errors,
    )?;
    open(&mut bridge, &mut versions, &uri, SOURCE)?;
    cases += 1;
    Ok(cases)
}
