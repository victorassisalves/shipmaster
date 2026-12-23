//! Item 161: the installation override never reaches an agent session.
use shipmaster_adapter_agent::session_keeps;
use std::ffi::OsStr;

#[test]
fn sessions_never_keep_shipmaster_home() {
    for agent in ["codex", "claude", "other", ""] {
        assert!(
            !session_keeps(agent, OsStr::new("SHIPMASTER_HOME")),
            "{agent}"
        );
        for name in [
            "SHIPMASTER_SESSION",
            "SHIPMASTER_HOMEX",
            "SHIPMASTER_HOME_OLD",
            "SHIPMASTER_X",
            "ORQ_SESSION",
            "HOME",
            "XDG_CONFIG_HOME",
            "ORQ_HOMEX\0",
        ] {
            assert!(session_keeps(agent, OsStr::new(name)), "{agent}: {name:?}");
        }
        for name in ["XDG_DATA_HOME", "shipmaster_home"] {
            assert!(!session_keeps(agent, OsStr::new(name)), "{agent}: {name}");
        }
    }
}
