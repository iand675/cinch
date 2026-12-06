#[path = "common/mod.rs"]
mod common;

use cinch::core::TargetProfile;
use cinch::driver::{Mode, StageMode};

const WEB_RESOURCE_KERNEL_SRC: &str =
    include_str!("../../packages/web/src/Web/Resource/Kernel.cinch");
const WEB_RESOURCE_SPEC_SRC: &str =
    include_str!("../../packages/web/src/Web/Resource/Spec.cinch");
const WEB_CHANNEL_KERNEL_SRC: &str =
    include_str!("../../packages/web/src/Web/Channel/Kernel.cinch");
const WEB_CHANNEL_SPEC_SRC: &str =
    include_str!("../../packages/web/src/Web/Channel/Spec.cinch");

fn assert_uncapped_manifest(manifest: &str, machines: &[&str], contracts: &[&str]) {
    assert!(
        !manifest.contains("\"capped\":true") && !manifest.contains("\"capped\": true"),
        "machine exploration unexpectedly hit max_states cap:\n{manifest}"
    );
    assert!(
        manifest.contains("0 violations"),
        "expected `0 violations` in manifest:\n{manifest}"
    );
    assert!(
        !manifest.contains("\"status\":\"failed\"") && !manifest.contains("\"status\": \"failed\""),
        "expected zero failed formal artifacts in manifest:\n{manifest}"
    );
    for machine in machines {
        let needle_compact = format!("\"machine\":\"{machine}\"");
        let needle_pretty = format!("\"machine\": \"{machine}\"");
        assert!(
            manifest.contains(&needle_compact)
                || manifest.contains(&needle_pretty)
                || manifest.contains(machine),
            "expected verified machine `{machine}` in manifest:\n{manifest}"
        );
    }
    for contract in contracts {
        let needle_compact = format!("\"contract\":\"{contract}\"");
        let needle_pretty = format!("\"contract\": \"{contract}\"");
        assert!(
            manifest.contains(&needle_compact)
                || manifest.contains(&needle_pretty)
                || manifest.contains(contract),
            "expected verified contract `{contract}` in manifest:\n{manifest}"
        );
    }
}

#[test]
fn web_resource_kernel_and_spec_uncapped_zero_violations() {
    std::env::set_var("CINCH_MODEL_FAIL_ON_CAPPED", "1");

    let main_src = "\
module Main where
  import Web.Resource.Kernel
  import Web.Resource.Spec

  main :: Int
  main = 0
";
    let dir = common::project(
        "web_resource_formal",
        &[
            ("Web.Resource.Kernel.cinch", WEB_RESOURCE_KERNEL_SRC),
            ("Web.Resource.Spec.cinch", WEB_RESOURCE_SPEC_SRC),
            ("Main.cinch", main_src),
        ],
    );
    let result = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    );
    assert_eq!(
        result.map_err(|e| e.to_string()),
        Ok(0),
        "Web.Resource.Kernel + Web.Resource.Spec failed formal check"
    );

    let manifest_path = dir.join("build").join("Main.manifest.json");
    let manifest = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));
    assert_uncapped_manifest(
        &manifest,
        &["AbstractHttpResource", "WebResourceMachine"],
        &[
            "noUnsafeMutationWithoutAuth",
            "safeMethodsNeverMutate",
            "terminalCoherence",
            "respondedTerminal",
            "webResDeadlockFree",
            "webResCompletes",
        ],
    );

    common::cleanup(&dir);
}

#[test]
fn web_channel_kernel_and_spec_uncapped_zero_violations() {
    std::env::set_var("CINCH_MODEL_FAIL_ON_CAPPED", "1");

    let main_src = "\
module Main where
  import Web.Channel.Kernel
  import Web.Channel.Spec

  main :: Int
  main = 0
";
    let dir = common::project(
        "web_channel_formal",
        &[
            ("Web.Channel.Kernel.cinch", WEB_CHANNEL_KERNEL_SRC),
            ("Web.Channel.Spec.cinch", WEB_CHANNEL_SPEC_SRC),
            ("Main.cinch", main_src),
        ],
    );
    let result = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    );
    assert_eq!(
        result.map_err(|e| e.to_string()),
        Ok(0),
        "Web.Channel.Kernel + Web.Channel.Spec failed formal check"
    );

    let manifest_path = dir.join("build").join("Main.manifest.json");
    let manifest = std::fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));
    assert_uncapped_manifest(
        &manifest,
        &["AbstractChannelConn", "ChannelConnMachine", "BackpressureMachine"],
        &[
            "noPushUnlessJoined",
            "unauthNeverJoined",
            "closedAbsorbing",
            "deadlockFree",
            "closedStable",
            "eventuallyCloses",
            "bpDisconnectSafety",
            "bpDeadlockFree",
            "bpDisconnectAbsorbing",
            "bpNeverStaysAboveCap",
        ],
    );

    common::cleanup(&dir);
}

#[test]
fn web_kernel_negative_mutations_fail_compilation() {
    std::env::set_var("CINCH_MODEL_FAIL_ON_CAPPED", "1");

    // Tamper 1: weaken the authorization guard inside the real Web.Resource.Kernel module
    // so unsafe requests bypass 401 rejection.
    let res_auth_guard = "    -- B8: Authorized?\n    else if eq-u8 (res-flag-authorized inp) 0 then\n      res-outcome-pack 401 res-phase-prechecks 0 0";
    let res_auth_tampered = "    -- B8: Authorized? (tampered)\n    else if eq-u8 1 0 then\n      res-outcome-pack 401 res-phase-prechecks 0 0";
    assert!(
        WEB_RESOURCE_KERNEL_SRC.contains(res_auth_guard),
        "expected real Web.Resource.Kernel B8 authorization guard to be present"
    );
    let tampered_res_kernel =
        WEB_RESOURCE_KERNEL_SRC.replacen(res_auth_guard, res_auth_tampered, 1);

    let res_main = "\
module Main where
  import Web.Resource.Kernel
  import Web.Resource.Spec

  main :: Int
  main = 0
";
    let res_dir = common::project(
        "web_resource_tamper",
        &[
            ("Web.Resource.Kernel.cinch", &tampered_res_kernel),
            ("Web.Resource.Spec.cinch", WEB_RESOURCE_SPEC_SRC),
            ("Main.cinch", res_main),
        ],
    );
    let res_check = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &res_dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    );
    assert!(
        res_check.is_err(),
        "tampering Web.Resource.Kernel auth guard must fail proof / model checking"
    );
    common::cleanup(&res_dir);

    // Tamper 2: remove `&& eq-u8 authed 1` from Web.Channel.Kernel's join guard
    // so unauthenticated connections can transition to `chan-state-joined`.
    let chan_join_guard =
        "if eq-u8 evt chan-evt-join && eq-u8 authed 1 then chan-pack chan-state-joined 1";
    let chan_join_tampered =
        "if eq-u8 evt chan-evt-join then chan-pack chan-state-joined 1";
    assert!(
        WEB_CHANNEL_KERNEL_SRC.contains(chan_join_guard),
        "expected real Web.Channel.Kernel join auth guard to be present"
    );
    let tampered_chan_kernel =
        WEB_CHANNEL_KERNEL_SRC.replacen(chan_join_guard, chan_join_tampered, 1);

    let chan_main = "\
module Main where
  import Web.Channel.Kernel
  import Web.Channel.Spec

  main :: Int
  main = 0
";
    let chan_dir = common::project(
        "web_channel_tamper",
        &[
            ("Web.Channel.Kernel.cinch", &tampered_chan_kernel),
            ("Web.Channel.Spec.cinch", WEB_CHANNEL_SPEC_SRC),
            ("Main.cinch", chan_main),
        ],
    );
    let chan_check = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &chan_dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    );
    assert!(
        chan_check.is_err(),
        "tampering Web.Channel.Kernel join auth guard must fail proof / model checking"
    );
    common::cleanup(&chan_dir);
}
