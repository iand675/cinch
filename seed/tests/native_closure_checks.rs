//! Returned functions and lambda patterns use ordinary checked result types
//! and the same exhaustive pattern compiler as case/function equations.
use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use std::process::Command;

mod common;

#[test]
fn returned_functions_and_lambda_patterns_check_execute_and_reclaim() {
    std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(|| {
        let cases = [
            ("lambda-argument", "apply: (Int -> Int) -> Int -> Int\napply f x = f x\nmain: Int\nmain = if apply (\\x -> x + 1) 18446744073709551616 == 18446744073709551617 then 199 else 1\n", 199),
            ("escaping-capture", "make: Int -> Int -> Int\nmake x = \\y -> x + y\nmain: Int\nmain = if make 18446744073709551616 2 == 18446744073709551618 then 201 else 1\n", 201),
            ("shared-closure", "make: Int -> Int -> Int\nmake x = \\y -> x + y\nmain: Int\nmain = let f = make 18446744073709551616 in if f 2 == 18446744073709551618 && f 3 == 18446744073709551619 then 203 else 1\n", 203),
            ("global-function-value", "apply: (Int -> Int) -> Int -> Int\napply f x = f x\nbump: Int -> Int\nbump x = x + 1\nmain: Int\nmain = if apply bump 18446744073709551616 == 18446744073709551617 then 205 else 1\n", 205),
            ("partial-function", "add: Int -> Int -> Int\nadd x y = x + y\nmain: Int\nmain = let f = add 18446744073709551616 in if f 2 == 18446744073709551618 then 207 else 1\n", 207),
            ("dynamic-partial-application", "add: Int -> Int -> Int\nadd x y = x + y\ntwice: (Int -> Int -> Int) -> Int -> Int -> Int\ntwice f x y = let partial = f x in partial y\nmain: Int\nmain = if twice add 18446744073709551616 2 == 18446744073709551618 then 209 else 1\n", 209),
            ("partial-constructor", "data Pair a\n  | Pair: a -> a -> Pair a\nmakePair: Int -> Int -> Pair Int\nmakePair x = Pair x\nmain: Int\nmain = let huge = 18446744073709551616 in case makePair huge huge of Pair x y -> if x == y then 211 else 1\n", 211),
            ("nested-escaping-closures", "make: Int -> Int -> Int -> Int\nmake x = \\y -> \\z -> x + y + z\nmain: Int\nmain = if make 18446744073709551616 2 3 == 18446744073709551621 then 213 else 1\n", 213),
            ("unused-capture", "ignore: Int -> Int -> Int\nignore outer = \\inner -> inner\nmain: Int\nmain = if ignore 18446744073709551616 9 == 9 then 215 else 1\n", 215),
            ("shadowed-capture", "make: Int -> Int -> Int -> Int\nmake x = \\x -> let y = x + 1 in \\z -> y + z\nmain: Int\nmain = if make 18446744073709551616 2 3 == 6 then 217 else 1\n", 217),
            ("generic-capture-classes", "constant: forall a b. a -> b -> a\nconstant x = \\y -> x\nmain: Int\nmain = if constant True (18446744073709551616: Int) && constant 18446744073709551616 True == 18446744073709551616 then 219 else 1\n", 219),
            ("higher-order-generic-map", "data Seq a\n  | End: Seq a\n  | Link: a -> Seq a -> Seq a\nmapSeq: forall a b. (a -> b) -> Seq a -> Seq b\nmapSeq f End = End\nmapSeq f (Link x rest) = Link (f x) (mapSeq f rest)\ntotal: Seq Int -> Int\ntotal End = 0\ntotal (Link x rest) = x + total rest\nmain: Int\nmain = if total (mapSeq (\\x -> x + 18446744073709551616) (Link (2: Int) (Link 3 End))) == 36893488147419103237 then 221 else 1\n", 221),
            ("borrowed-field-capture", "data Box\n  | Box: Int -> Box\nget: Box -> Int -> Int\nget box = case box of Box n -> \\x -> n + x\nmain: Int\nmain = if get (Box 18446744073709551616) 3 == 18446744073709551619 then 223 else 1\n", 223),
            ("closure-constructor-field", "data Action\n  | Action: (Int -> Int) -> Action\nrun: Action -> Int -> Int\nrun (Action f) x = f x\nmain: Int\nmain = if run (Action (\\x -> x + 18446744073709551616)) 7 == 18446744073709551623 then 225 else 1\n", 225),
            ("branch-returned-closure", "pick: Bool -> Int -> Int\npick flag = if flag then (\\x -> x + 18446744073709551616) else (\\x -> x - 1)\nmain: Int\nmain = if pick True 2 == 18446744073709551618 && pick False 2 == 1 then 227 else 1\n", 227),
            ("generic-object-capture", "data Box\n  | Box: Int -> Box\nconstant: forall a b. a -> b -> a\nconstant x = \\y -> x\nmain: Int\nmain = case constant (Box 18446744073709551616) False of Box x -> if x == 18446744073709551616 then 229 else 1\n", 229),
            ("lambda-tuple-pattern", "run: (Int, Int) -> Int\nrun = \\(x, y) -> x + y\nmain: Int\nmain = if run (18446744073709551616, 2) == 18446744073709551618 then 231 else 1\n", 231),
            ("function-captures", "compose: (Int -> Int) -> (Int -> Int) -> Int -> Int\ncompose f g = \\x -> f (g x)\nbump: Int -> Int\nbump x = x + 1\nmain: Int\nmain = if compose bump bump 18446744073709551616 == 18446744073709551618 then 233 else 1\n", 233),
        ];
        for (index, (name, source, expected)) in cases.iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("cinch_native_closure_{}_{}", std::process::id(), index));
            std::fs::create_dir_all(&dir).unwrap();
            let input = dir.join("Main.cinch");
            std::fs::write(&input, source).unwrap();
            let output = dir.join("artifact");
            let profile = TargetProfile { reclaim: true, rc_debug: true, ..TargetProfile::native() };
            common::drive_with_profile(Mode::Build, StageMode::Refresh, &dir, "Main.cinch", Some(output.clone()), &profile)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            let ran = Command::new(&output).env("CINCH_HEAP_LIMIT", "32M").env("CINCH_LEAK_CHECK", "1").env("CINCH_RC_DEBUG", "1").output().unwrap();
            let stderr = String::from_utf8_lossy(&ran.stderr);
            assert_eq!(ran.status.code(), Some(*expected), "{name}: {stderr}");
            assert!(stderr.split_whitespace().any(|word| word == "leaked=0"), "{name}: {stderr}");
            println!("{name}: exit{expected}; {stderr}");
        }
        let negatives = [
            "bad: Bool -> Int\nbad = \\True -> 0\nmain: Int\nmain = 0\n",
            "bad: (Int, Int) -> Int\nbad = \\(x, x) -> x\nmain: Int\nmain = 0\n",
            "bad: Int -> Int -> Bool\nbad x = \\y -> x + y\nmain: Int\nmain = 0\n",
            "bad: Int -> Int\nbad x y = x\nmain: Int\nmain = 0\n",
        ];
        for (index, source) in negatives.iter().enumerate() {
            let dir = std::env::temp_dir().join(format!("cinch_native_closure_negative_{}_{}", std::process::id(), index));
            std::fs::create_dir_all(&dir).unwrap();
            let input = dir.join("Main.cinch");
            std::fs::write(&input, source).unwrap();
            let profile = TargetProfile::native();
            assert!(common::drive_with_profile(Mode::Check, StageMode::Refresh, &dir, "Main.cinch", None, &profile).is_err(), "negative{index} accepted");
        }
    }).unwrap().join().unwrap();
}
