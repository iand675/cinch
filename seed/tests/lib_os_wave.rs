//! Integration tests for OS/Env/File/FilePath/Process additions:
//! `Effect.Env`, `Effect.File`, `Effect.FilePath`, `Effect.Process` (`child-pid`/`child-kill`),
//! and streaming `Effect.Zip` over real disk `Effect.File` handles.
mod common;

#[test]
fn os_wave_declarations_have_canonical_documentation() {
    common::assert_documented("Effect.Env", include_str!("../prelude/effect/env.cinch"));
    common::assert_documented("Effect.File", include_str!("../prelude/effect/file.cinch"));
    common::assert_documented("Effect.FilePath", include_str!("../prelude/effect/file-path.cinch"));
}

#[test]
fn env_streaming_files_filepath_and_process_pid_kill_work() {
    let dir = common::project(
        "os_wave",
        &[
            ("Effect.FileUtils.cinch", include_str!("../prelude/effect/file-utils.cinch")),
            ("Effect.Stream.cinch", include_str!("../prelude/effect/stream.cinch")),
            ("Effect.Stream.Section.cinch", include_str!("../prelude/effect/stream/section.cinch")),
            ("Text.Path.cinch", include_str!("../prelude/text/path.cinch")),
            ("Text.Builder.cinch", include_str!("../prelude/text/builder.cinch")),
            ("Effect.Env.cinch", include_str!("../prelude/effect/env.cinch")),
            ("Effect.File.cinch", include_str!("../prelude/effect/file.cinch")),
            ("Effect.FilePath.cinch", include_str!("../prelude/effect/file-path.cinch")),
            ("Data.Bytes.Build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("Text.Binary.cinch", include_str!("../prelude/text/binary.cinch")),
            ("Text.Adler32.cinch", include_str!("../prelude/text/adler32.cinch")),
            ("Text.Crc64.cinch", include_str!("../prelude/text/crc64.cinch")),
            ("Text.Checksum.cinch", include_str!("../prelude/text/checksum.cinch")),
            ("Text.Flate.cinch", include_str!("../prelude/text/flate.cinch")),
            ("Text.Zlib.cinch", include_str!("../prelude/text/zlib.cinch")),
            ("Text.Zip.cinch", include_str!("../prelude/text/zip.cinch")),
            ("Effect.Zip.cinch", include_str!("../prelude/effect/zip.cinch")),
            ("Main.cinch", MAIN_SRC),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 200);
    common::cleanup(&dir);
}

const MAIN_SRC: &str = r#"-- | End-to-end checks for Effect.Env, Effect.File, Effect.FilePath, and Effect.Process.
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Int
  import Data.List
  import Data.Machine
  import Data.Nat
  import Data.Option
  import Data.Path
  import Data.Result
  import Data.String
  import Effect.Env
  import Effect.File
  import Effect.FilePath
  import Effect.FileUtils
  import Effect.Fs
  import Effect.Process
  import Effect.Stream
  import Effect.Stream.Section
  import Effect.Zip
  import Text.Show
  import Text.Zip

  -- | Compare Bytes to a UTF-8 String.
  bytes-eq-str :: Bytes -> String -> Bool
  bytes-eq-str b s = eq-i64 (bytes-compare b (string-to-bytes s)) 0

  -- | Check whether `(key, val)` appears in an association list.
  has-pair :: List (String, String) -> String -> String -> Bool
  has-pair xs k v = case xs of
    Nil -> False
    Cons (a, b) rest -> if a == k && b == v then True else has-pair rest k v

  -- | Test Effect.Env set, lookup, get, get-or, environ, expand, and unset.
  check-env :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-env _ =
    case env-set "CINCH_OS_WAVE_VAR" "hello-wave" of
      Err _ -> False
      Ok _ ->
        let ok-get = (case env-get "CINCH_OS_WAVE_VAR" of Ok v -> v == "hello-wave"; Err _ -> False) in
        let ok-list = (case env-environ () of Ok pairs -> has-pair pairs "CINCH_OS_WAVE_VAR" "hello-wave"; Err _ -> False) in
        let ok-expand = (case env-expand "x=$CINCH_OS_WAVE_VAR:${CINCH_OS_WAVE_VAR}:$$" of Ok s -> s == "x=hello-wave:hello-wave:$"; Err _ -> False) in
        let ok-unset = (case env-unset "CINCH_OS_WAVE_VAR" of Ok _ -> (case env-lookup "CINCH_OS_WAVE_VAR" of Ok None -> True; other -> False); Err _ -> False) in
        let ok-default = (case env-get-or "CINCH_OS_WAVE_VAR" "fallback" of Ok s -> s == "fallback"; Err _ -> False) in
        let ok-bad = (case env-lookup "BAD=NAME" of Err EnvInvalidName -> True; other -> False) in
        ok-get && ok-list && ok-expand && ok-unset && ok-default && ok-bad

  -- | Test streaming read, write, seek, read-at, flush, truncate, close on a File handle.
  check-file-stream :: forall r. using (io :: Io r) => Path ->{IO r} Bool
  check-file-stream fp =
    case file-create fp of
      Err _ -> False
      Ok f ->
        case file-write f (string-to-bytes "0123456789") of
          Ok 10 -> case file-flush f of
            Ok _ -> case file-seek f SeekStart 3 of
              Ok 3 -> case file-read f 4 of
                Ok mid -> case file-read-at f 0 3 of
                  Ok head -> case file-read f 4 of
                    Ok tail -> case file-truncate f 6 of
                      Ok _ -> case file-close f of
                        Ok _ -> bytes-eq-str mid "3456" && bytes-eq-str head "012" && bytes-eq-str tail "789"
                        other -> False
                      other -> False
                    other -> False
                  other -> False
                other -> False
              other -> False
            other -> False
          other -> False

  -- | Test chmod, symlink, readlink, stat, lstat.
  check-file-meta :: forall r. using (io :: Io r) => Path -> Path ->{IO r} Bool
  check-file-meta fp linkp =
    case fs-chmod fp 384 of
      Err _ -> False
      Ok _ -> case fs-symlink fp linkp of
        Err _ -> False
        Ok _ -> case (fs-stat linkp, fs-lstat linkp, fs-readlink linkp) of
          (Ok st, Ok lst, Ok rl) ->
            not (file-stat-is-dir st)
              && file-stat-size st == 6
              && file-stat-mode st == 384
              && file-stat-is-symlink lst
              && path-to-string rl == path-to-string fp
          other -> False

  -- | Exact conversion from U64 to Nat for pre-M3 zip-stream-open adapter.
  u64-to-nat :: U64 -> Nat
  u64-to-nat w = case checked-u64-to-i64 w of
    Some i -> if 0 <= i then nat-from-i64 i else 0
    None ->
      let hi = u32-to-nat (wrapping-u64-to-u32 (wrapping-shr-u64 w 32)) in
      let lo = u32-to-nat (wrapping-u64-to-u32 w) in
      nat-add (nat-mul hi 4294967296) lo

  -- | Write a zip archive to disk via file-writer and read it back randomly via file-reader-at.
  check-disk-zip :: forall r. using (io :: Io r) => Path ->{IO r} Bool
  check-disk-zip zp =
    case file-create zp of
      Err _ -> False
      Ok wf ->
        let zw0 = zip-stream-writer (file-writer wf) in
        let entry = zip-file (string-to-bytes "note.txt") zip-deflate (string-to-bytes "stored on disk via Effect.File!") in
        case zip-stream-write-file zw0 entry of
          (Ok _, zw1) -> case zip-stream-close zw1 of
            (Ok _, _) ->
              let cl = file-close wf in
              case fs-stat zp of
                Err _ -> False
                Ok zst -> case file-open zp of
                  Err _ -> False
                  Ok rf ->
                    let res = (case zip-stream-open (file-reader-at rf) (u64-to-nat (file-stat-size zst)) of
                      Err _ -> False
                      Ok zr -> case zip-stream-entries zr of
                        Cons e Nil -> (case zip-stream-open-entry zr e of Ok body -> bytes-eq-str body "stored on disk via Effect.File!"; Err _ -> False)
                        other -> False) in
                    let cl2 = file-close rf in
                    res
            other -> False
          other -> False

  -- | Test Effect.FilePath abs, eval-symlinks, and glob.
  check-filepath :: forall r. using (io :: Io r) => String -> Path -> Path ->{IO r} Bool
  check-filepath root fp linkp =
    case (filepath-abs "rel/../x.txt", filepath-eval-symlinks (path-to-string linkp), filepath-glob (string-concat root "/*.txt")) of
      (Ok abs-p, Ok real-p, Ok matches) ->
        case fs-canonicalize fp of
          Ok canon-fp ->
            list-length matches == 2
              && real-p == path-to-string canon-fp
              && not (abs-p == "")
          Err _ -> False
      other -> False

  -- | Run all filesystem and filepath checks inside a scratch directory.
  check-file-and-filepath :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-file-and-filepath _ =
    let root = string-concat "/tmp/cinch_os_wave_test_" (nat-to-string 4201) in
    let r0 = rm-r (path-from-string root) in
    case mkdir-p (path-from-string root) of
      Err _ -> False
      Ok _ ->
        let fp = path-from-string (string-concat root "/data.txt") in
        let linkp = path-from-string (string-concat root "/link.txt") in
        let zp = path-from-string (string-concat root "/archive.zip") in
        let ok1 = check-file-stream fp in
        let ok2 = check-file-meta fp linkp in
        let ok3 = check-disk-zip zp in
        let ok4 = check-filepath root fp linkp in
        let r1 = rm-r (path-from-string root) in
        ok1 && ok2 && ok3 && ok4

  -- | Test Effect.Process child-pid and child-kill.
  check-process :: forall r. using (io :: Io r) => Unit ->{IO r} Bool
  check-process _ =
    case process-spawn None (command (path-from-string "/bin/cat") Nil) of
      Err _ -> False
      Ok ch ->
        let pid-ok = (case child-pid ch of Ok p -> p > 0; Err _ -> False) in
        let kill-ok = (case child-kill ch 9 of Ok _ -> True; Err _ -> False) in
        let wait-ok = (case child-wait ch of Ok code -> code == 137; Err _ -> False) in
        let cl = child-close ch in
        pid-ok && kill-ok && wait-ok

  -- | Entry point running all OS wave checks.
  main :: forall (r :: Region). Unit ->{IO r} Int
  main _ = with (io = newIO ()) in
    if not (check-env ()) then 1
    else if not (check-file-and-filepath ()) then 2
    else if not (check-process ()) then 3
    else 200
"#;
