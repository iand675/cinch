//! Framed JSON-RPC adapter from original syntax documents to the native Cinch LSP.
use crate::drive::{compiler, library_project};
use crate::engine::{utf16_offset, utf16_position, Engine, Expansion, Failure};
use cinch_bootstrap::json::{obj, parse, Json};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

fn failure(message: impl Into<String>) -> Failure {
    Failure::new(0, message)
}
fn string(value: impl Into<String>) -> Json {
    Json::Str(value.into())
}
fn integer(value: usize) -> Json {
    Json::Int(value as i128)
}
fn position(line: usize, character: usize) -> Json {
    obj([("line", integer(line)), ("character", integer(character))])
}
fn coordinates(value: &Json) -> (usize, usize) {
    (
        value.get("line").and_then(Json::as_usize).unwrap_or(0),
        value.get("character").and_then(Json::as_usize).unwrap_or(0),
    )
}
fn field<'a>(value: &'a Json, key: &str) -> Result<&'a Json, Failure> {
    value
        .get(key)
        .ok_or_else(|| failure(format!("missing LSP field {key}")))
}
fn text_field<'a>(value: &'a Json, key: &str) -> Result<&'a str, Failure> {
    field(value, key)?
        .as_str()
        .ok_or_else(|| failure(format!("LSP field {key} must be a string")))
}

pub fn read_frame(reader: &mut impl BufRead) -> Result<Option<Json>, Failure> {
    let mut length = None;
    let mut started = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return if started {
                Err(failure("incomplete LSP frame headers"))
            } else {
                Ok(None)
            };
        }
        started = true;
        if line == "\r\n" || line == "\n" {
            break;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| failure("invalid LSP frame header"))?;
        if name.eq_ignore_ascii_case("content-length") {
            length = Some(
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| failure("invalid LSP Content-Length"))?,
            );
        }
    }
    let mut bytes = vec![0; length.ok_or_else(|| failure("missing LSP Content-Length"))?];
    reader.read_exact(&mut bytes)?;
    let text = std::str::from_utf8(&bytes).map_err(|error| failure(error.to_string()))?;
    Ok(Some(parse(text)?))
}
pub fn write_frame(writer: &mut impl Write, message: &Json) -> Result<(), Failure> {
    let data = message.to_canonical();
    write!(writer, "Content-Length: {}\r\n\r\n", data.len())?;
    writer.write_all(data.as_bytes())?;
    writer.flush()?;
    Ok(())
}

pub fn path_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}
fn uri_path(uri: &str) -> Result<PathBuf, Failure> {
    let rest = uri
        .strip_prefix("file://")
        .ok_or_else(|| failure("expected a file URI"))?;
    let path = if rest.starts_with('/') {
        rest
    } else {
        rest.strip_prefix("localhost")
            .filter(|path| path.starts_with('/'))
            .ok_or_else(|| failure("non-local file URI"))?
    };
    let bytes = path.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let pair = bytes
                .get(i + 1..i + 3)
                .ok_or_else(|| failure("invalid file URI escape"))?;
            let pair = std::str::from_utf8(pair).map_err(|_| failure("invalid file URI escape"))?;
            decoded.push(
                u8::from_str_radix(pair, 16).map_err(|_| failure("invalid file URI escape"))?,
            );
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    Ok(PathBuf::from(
        String::from_utf8(decoded).map_err(|error| failure(error.to_string()))?,
    ))
}

// The native server reports Unicode-scalar columns, while the editor speaks UTF-16.
fn native_offset(text: &str, line: usize, column: usize) -> usize {
    let mut offset = 0;
    let mut current_line = 0;
    for character in text.chars() {
        if current_line == line {
            return offset + column;
        }
        offset += 1;
        if character == '\n' {
            current_line += 1;
        }
    }
    offset + column
}
fn native_position(text: &str, offset: usize) -> Json {
    let (mut line, mut column) = (0, 0);
    for character in text.chars().take(offset) {
        if character == '\n' {
            line += 1;
            column = 0;
        } else {
            column += 1;
        }
    }
    position(line, column)
}

static WORKSPACE_ID: AtomicU64 = AtomicU64::new(0);

pub struct Bridge {
    pub documents: BTreeMap<String, String>,
    pub generated: BTreeMap<String, String>,
    pub originals: BTreeMap<String, String>,
    pub expansions: BTreeMap<String, Expansion>,
    pub backend_versions: BTreeMap<String, usize>,
    /// Optional recording of messages actually forwarded to the child, including barriers.
    pub forwarded: Option<Vec<Json>>,
    root: PathBuf,
    here: PathBuf,
    server: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    serial: usize,
    document_serial: usize,
}
impl Bridge {
    pub fn new(here: &Path) -> Result<Self, Failure> {
        let root = loop {
            let serial = WORKSPACE_ID.fetch_add(1, Ordering::Relaxed);
            let candidate = std::env::temp_dir()
                .join(format!("cinch-syntax-lsp-{}-{serial}", std::process::id()));
            match fs::create_dir(&candidate) {
                Ok(()) => break candidate,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        };
        let launch = (|| -> Result<Child, Failure> {
            let stderr = File::create(root.join("native.stderr"))?;
            let repository = here
                .parent()
                .and_then(Path::parent)
                .ok_or_else(|| failure("syntax experiment has no repository root"))?;
            Ok(Command::new(compiler(repository)?)
                .arg("lsp")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::from(stderr))
                .spawn()?)
        })();
        let mut server = match launch {
            Ok(server) => server,
            Err(error) => {
                let _ = fs::remove_dir_all(&root);
                return Err(error);
            }
        };
        let input = server.stdin.take().expect("piped native stdin");
        let output = BufReader::new(server.stdout.take().expect("piped native stdout"));
        Ok(Self {
            documents: BTreeMap::new(),
            generated: BTreeMap::new(),
            originals: BTreeMap::new(),
            expansions: BTreeMap::new(),
            backend_versions: BTreeMap::new(),
            forwarded: None,
            root,
            here: here.to_owned(),
            server,
            input,
            output,
            serial: 0,
            document_serial: 0,
        })
    }
    fn send(&mut self, message: &Json) -> Result<(), Failure> {
        write_frame(&mut self.input, message)?;
        if let Some(recording) = &mut self.forwarded {
            recording.push(message.clone());
        }
        Ok(())
    }
    fn native(&mut self, message: Json, barrier: bool) -> Result<Vec<Json>, Failure> {
        self.send(&message)?;
        let target = if barrier {
            self.serial += 1;
            let target = string(format!("syntax-barrier-{}", self.serial));
            self.send(&obj([
                ("jsonrpc", string("2.0")),
                ("id", target.clone()),
                ("method", string("textDocument/hover")),
                (
                    "params",
                    obj([
                        (
                            "textDocument",
                            obj([("uri", string(path_uri(&self.root.join("__barrier.cinch"))))]),
                        ),
                        ("position", position(0, 0)),
                    ]),
                ),
            ]))?;
            target
        } else if let Some(id) = message.get("id") {
            id.clone()
        } else {
            return Ok(Vec::new());
        };
        let mut messages = Vec::new();
        loop {
            let response = read_frame(&mut self.output)?.ok_or_else(|| {
                let stderr =
                    fs::read_to_string(self.root.join("native.stderr")).unwrap_or_default();
                failure(format!("native Cinch LSP stopped: {stderr}"))
            })?;
            if response.get("id") == Some(&target) {
                if !barrier {
                    messages.push(response);
                }
                return Ok(messages);
            }
            messages.push(response);
        }
    }
    fn replace_document(&mut self, uri: &str, text: &str) -> Result<Vec<Json>, Failure> {
        let version = self.backend_versions.entry(uri.to_owned()).or_insert(0);
        *version += 1;
        let version = *version;
        let (method, params) = if version == 1 {
            (
                "textDocument/didOpen",
                obj([(
                    "textDocument",
                    obj([
                        ("uri", string(uri)),
                        ("languageId", string("cinch")),
                        ("version", integer(version)),
                        ("text", string(text)),
                    ]),
                )]),
            )
        } else {
            (
                "textDocument/didChange",
                obj([
                    (
                        "textDocument",
                        obj([("uri", string(uri)), ("version", integer(version))]),
                    ),
                    (
                        "contentChanges",
                        Json::Array(vec![obj([("text", string(text))])]),
                    ),
                ]),
            )
        };
        self.native(
            obj([
                ("jsonrpc", string("2.0")),
                ("method", string(method)),
                ("params", params),
            ]),
            true,
        )
    }
    fn close_document(&mut self, uri: &str) -> Result<Vec<Json>, Failure> {
        if self.backend_versions.remove(uri).is_none() {
            return Ok(Vec::new());
        }
        self.native(
            obj([
                ("jsonrpc", string("2.0")),
                ("method", string("textDocument/didClose")),
                (
                    "params",
                    obj([("textDocument", obj([("uri", string(uri))]))]),
                ),
            ]),
            true,
        )
    }
    fn map_position(&self, uri: Option<&str>, value: Json) -> Json {
        let expansion = uri
            .and_then(|uri| self.originals.get(uri))
            .and_then(|uri| self.expansions.get(uri));
        let Some(expansion) = expansion else {
            return value;
        };
        let (line, character) = coordinates(&value);
        let offset = native_offset(&expansion.fragment.text, line, character);
        let origins = &expansion.fragment.origins;
        let origin = if origins.is_empty() {
            0
        } else {
            origins[offset.min(origins.len() - 1)]
        };
        let (line, character) = utf16_position(&expansion.source, origin);
        position(line, character)
    }
    fn map_value(&self, value: Json, inherited_uri: Option<&str>) -> Json {
        match value {
            Json::Array(values) => Json::Array(
                values
                    .into_iter()
                    .map(|value| self.map_value(value, inherited_uri))
                    .collect(),
            ),
            Json::Object(values) => {
                let own_uri = values.get("uri").and_then(Json::as_str).map(str::to_owned);
                let uri = own_uri.as_deref().or(inherited_uri);
                let mut result = BTreeMap::new();
                for (key, child) in values {
                    let mapped = if key == "uri" {
                        match child {
                            Json::Str(uri) => {
                                string(self.originals.get(&uri).cloned().unwrap_or(uri))
                            }
                            other => other,
                        }
                    } else if (key == "start" || key == "end") && child.get("line").is_some() {
                        self.map_position(uri, child)
                    } else {
                        self.map_value(child, uri)
                    };
                    result.insert(key, mapped);
                }
                if let (Some(start), Some(end)) = (result.get("start"), result.get("end")) {
                    let (line, character) = coordinates(start);
                    if coordinates(end) <= (line, character) {
                        result.insert("end".into(), position(line, character + 1));
                    }
                }
                Json::Object(result)
            }
            other => other,
        }
    }
    fn semantic_tokens(&self, data: &Json, original: Option<&str>) -> Json {
        let mut tokens = BTreeMap::new();
        if let (Some(expansion), Some(data)) = (
            original.and_then(|uri| self.expansions.get(uri)),
            data.as_array(),
        ) {
            let (mut line, mut column) = (0, 0);
            for token in data.chunks_exact(5) {
                let numbers: [Option<usize>; 5] = std::array::from_fn(|i| token[i].as_usize());
                let [Some(dl), Some(dc), Some(length), Some(kind), Some(modifiers)] = numbers
                else {
                    continue;
                };
                line += dl;
                column = if dl == 0 { column + dc } else { dc };
                let start = native_offset(&expansion.fragment.text, line, column);
                let end = start.saturating_add(length);
                let Some(origins) = expansion.fragment.origins.get(start..end) else {
                    continue;
                };
                let Some(copied) = expansion.fragment.copied.get(start..end) else {
                    continue;
                };
                if origins.is_empty()
                    || !copied.iter().all(|value| *value)
                    || !origins
                        .iter()
                        .enumerate()
                        .all(|(i, origin)| *origin == origins[0] + i)
                {
                    continue;
                }
                let (sl, sc) = utf16_position(&expansion.source, origins[0]);
                let (el, ec) = utf16_position(&expansion.source, origins[origins.len() - 1] + 1);
                if sl == el {
                    tokens.insert((sl, sc, ec - sc), (kind, modifiers));
                }
            }
        }
        let (mut last_line, mut last_column) = (0, 0);
        let mut encoded = Vec::with_capacity(tokens.len() * 5);
        for ((line, column, length), (kind, modifiers)) in tokens {
            encoded.extend([
                integer(line - last_line),
                integer(if line == last_line {
                    column - last_column
                } else {
                    column
                }),
                integer(length),
                integer(kind),
                integer(modifiers),
            ]);
            last_line = line;
            last_column = column;
        }
        Json::Array(encoded)
    }
    fn mapped(&self, messages: Vec<Json>, original: Option<&str>, semantic: bool) -> Vec<Json> {
        messages
            .into_iter()
            .map(|mut message| {
                if semantic {
                    if let Some(result) = message
                        .as_object_mut()
                        .and_then(|message| message.get_mut("result"))
                        .and_then(Json::as_object_mut)
                    {
                        if let Some(data) = result.get("data") {
                            result.insert("data".into(), self.semantic_tokens(data, original));
                        }
                    }
                }
                self.map_value(
                    message,
                    original
                        .and_then(|uri| self.generated.get(uri))
                        .map(String::as_str),
                )
            })
            .collect()
    }
    pub fn handle(&mut self, mut message: Json) -> Result<Vec<Json>, Failure> {
        let method = message.get_str("method").unwrap_or("").to_owned();
        let request_id = message.get("id").cloned();
        let object = message
            .as_object_mut()
            .ok_or_else(|| failure("LSP request must be an object"))?;
        let mut params = object.remove("params").unwrap_or_else(|| obj([]));
        let params_object = params
            .as_object_mut()
            .ok_or_else(|| failure("LSP params must be an object"))?;
        if method == "initialize" {
            params_object.insert("rootUri".into(), string(path_uri(&self.root)));
        }
        let uri = params
            .get("textDocument")
            .and_then(|document| document.get_str("uri"))
            .map(str::to_owned);
        if method == "textDocument/didOpen" || method == "textDocument/didChange" {
            let uri = uri.ok_or_else(|| failure("document notification has no URI"))?;
            let source = if method == "textDocument/didOpen" {
                text_field(field(&params, "textDocument")?, "text")?
            } else {
                let changes = field(&params, "contentChanges")?
                    .as_array()
                    .ok_or_else(|| failure("contentChanges must be an array"))?;
                text_field(
                    changes
                        .last()
                        .ok_or_else(|| failure("empty contentChanges"))?,
                    "text",
                )?
            }
            .to_owned();
            self.documents.insert(uri.clone(), source.clone());
            let path = uri_path(&uri)?;
            let generated_uri = if let Some(generated) = self.generated.get(&uri) {
                generated.clone()
            } else {
                self.document_serial += 1;
                let name = path
                    .file_name()
                    .ok_or_else(|| failure("document URI has no filename"))?
                    .to_string_lossy();
                path_uri(
                    &self
                        .root
                        .join(format!("__document-{}-{name}", self.document_serial)),
                )
            };
            let generated_path = uri_path(&generated_uri)?;
            self.generated.insert(uri.clone(), generated_uri.clone());
            self.originals.insert(generated_uri.clone(), uri.clone());
            let expanded = (|| {
                let mut engine = Engine::new(source.clone(), &path)?;
                let expansion = engine.expand()?;
                let libraries = library_project(&self.here, &engine)?;
                Ok::<_, Failure>((expansion, libraries))
            })();
            let (expansion, libraries) = match expanded {
                Ok(expanded) => expanded,
                Err(error) => {
                    self.expansions.remove(&uri);
                    let notifications = self.close_document(&generated_uri)?;
                    let mut notifications = self.mapped(notifications, None, false);
                    let (line, character) = utf16_position(&source, error.position);
                    notifications.push(obj([
                        ("jsonrpc", string("2.0")),
                        ("method", string("textDocument/publishDiagnostics")),
                        (
                            "params",
                            obj([
                                ("uri", string(uri)),
                                (
                                    "diagnostics",
                                    Json::Array(vec![obj([
                                        (
                                            "range",
                                            obj([
                                                ("start", position(line, character)),
                                                ("end", position(line, character + 1)),
                                            ]),
                                        ),
                                        ("severity", integer(1)),
                                        ("source", string("cinch-syntax")),
                                        ("message", string(error.to_string())),
                                    ])]),
                                ),
                            ]),
                        ),
                    ]));
                    return Ok(notifications);
                }
            };
            let mut notifications = Vec::new();
            for (library, expansion) in libraries {
                let original = path_uri(&library);
                if self.expansions.contains_key(&original) || self.documents.contains_key(&original)
                {
                    continue;
                }
                let target_uri = if let Some(target) = self.generated.get(&original) {
                    target.clone()
                } else {
                    path_uri(
                        &self.root.join(
                            library
                                .file_name()
                                .ok_or_else(|| failure("library has no filename"))?,
                        ),
                    )
                };
                fs::write(uri_path(&target_uri)?, &expansion.fragment.text)?;
                self.originals.insert(target_uri.clone(), original.clone());
                self.generated.insert(original.clone(), target_uri.clone());
                notifications.extend(self.replace_document(&target_uri, &expansion.fragment.text)?);
                self.expansions.insert(original, expansion);
            }
            // Native notifications are mapped after all dependency origin maps are installed.
            fs::write(&generated_path, &expansion.fragment.text)?;
            notifications.extend(self.replace_document(&generated_uri, &expansion.fragment.text)?);
            self.expansions.insert(uri, expansion);
            return Ok(self.mapped(notifications, None, false));
        }
        if let Some(uri) = uri {
            let generated = self
                .generated
                .get(&uri)
                .cloned()
                .unwrap_or_else(|| uri.clone());
            if let Some(document) = params
                .as_object_mut()
                .and_then(|params| params.get_mut("textDocument"))
                .and_then(Json::as_object_mut)
            {
                document.insert("uri".into(), string(generated.clone()));
            }
            if let Some(value) = params.get("position") {
                let (line, character) = coordinates(value);
                let mapped = self.expansions.get(&uri).and_then(|expansion| {
                    expansion
                        .generated_position(line, character)
                        .map(|(line, character)| {
                            native_position(
                                &expansion.fragment.text,
                                utf16_offset(&expansion.fragment.text, line, character),
                            )
                        })
                });
                let Some(mapped) = mapped else {
                    return Ok(request_id
                        .map(|id| {
                            vec![obj([
                                ("jsonrpc", string("2.0")),
                                ("id", id),
                                ("result", Json::Null),
                            ])]
                        })
                        .unwrap_or_default());
                };
                params
                    .as_object_mut()
                    .expect("object params")
                    .insert("position".into(), mapped);
            }
            message
                .as_object_mut()
                .expect("object request")
                .insert("params".into(), params);
            let result = if method == "textDocument/didClose" {
                let result = self.close_document(&generated)?;
                self.expansions.remove(&uri);
                self.documents.remove(&uri);
                result
            } else {
                self.native(message, false)?
            };
            return Ok(self.mapped(
                result,
                Some(&uri),
                method == "textDocument/semanticTokens/full",
            ));
        }
        message
            .as_object_mut()
            .expect("object request")
            .insert("params".into(), params);
        self.native(message, false)
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn serve(here: &Path) -> Result<(), Failure> {
    let mut bridge = Bridge::new(here)?;
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();
    while let Some(message) = read_frame(&mut input)? {
        let exit = message.get_str("method") == Some("exit");
        for response in bridge.handle(message)? {
            write_frame(&mut output, &response)?;
        }
        if exit {
            break;
        }
    }
    Ok(())
}
