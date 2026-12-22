//! Item 153: pure data-folder selection, with no process environment reads.
use shipmaster_app::find::{HomeVars, data_folder};
use shipmaster_platform::DataRule::{self, MacOs, Windows, Xdg};
use std::{ffi::OsString, fs, path::PathBuf};

struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("item153-{name}-{}-{stamp}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }
    fn vars(&self) -> HomeVars {
        HomeVars {
            home: Some(self.0.clone().into()),
            ..HomeVars::default()
        }
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
const RULES: [DataRule; 3] = [MacOs, Xdg, Windows];

#[test]
fn shipmaster_home_comes_first_for_every_rule() {
    let h = Home::new("override");
    let mut paths = vec![
        OsString::from(h.0.join("not made")),
        OsString::from("/"),
        OsString::from(format!("{}/last/", h.0.display())),
    ];
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        paths.push(OsString::from_vec(b"/not-utf8-\xff".to_vec()));
    }
    for rule in RULES {
        for home in [None, Some(h.0.clone().into()), Some("relative".into())] {
            for xdg in [None, Some("/xdg".into()), Some("relative".into())] {
                for value in &paths {
                    let vars = HomeVars {
                        shipmaster_home: Some(value.clone()),
                        home: home.clone(),
                        xdg_data_home: xdg.clone(),
                    };
                    let got = data_folder(rule, &vars).unwrap().unwrap();
                    assert_eq!(got.as_os_str(), value, "{rule:?} {vars:?}");
                }
            }
        }
    }
}

#[test]
fn a_shipmaster_home_that_is_not_absolute_is_refused_never_ignored() {
    let h = Home::new("invalid");
    let mut values: Vec<OsString> = ["", "x", "./data", "~/data", "data /x", "bad\nvalue\r\t"]
        .into_iter()
        .map(Into::into)
        .collect();
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        values.push(OsString::from_vec(b"bad\xff\n".to_vec()));
    }
    for rule in RULES {
        for value in &values {
            let vars = HomeVars {
                shipmaster_home: Some(value.clone()),
                xdg_data_home: Some("/xdg".into()),
                ..h.vars()
            };
            let r = data_folder(rule, &vars).unwrap_err();
            let clean: String = value
                .to_string_lossy()
                .chars()
                .filter(|c| *c == '\t' || !c.is_control())
                .collect();
            assert_eq!(r.code(), "installation_home_invalid");
            assert_eq!(r.by(), "shipmaster");
            assert_eq!(
                r.text(),
                format!(
                    "shipmaster refused: SHIPMASTER_HOME is \"{clean}\", not an absolute path\nWhy: shipmaster finds its installation queue in the folder SHIPMASTER_HOME names, and never in another folder when the value is wrong\nNext: set SHIPMASTER_HOME to an absolute path, or unset it; or give the queue file's path on the command line"
                )
            );
            assert_eq!(r.args(), &[("path", clean.trim().to_owned())]);
        }
    }
}

#[test]
fn the_platform_folder_follows_home() {
    let h = Home::new("platform");
    for xdg in [
        None,
        Some("".into()),
        Some("relative".into()),
        Some("/absolute/xdg".into()),
        Some("./xdg".into()),
    ] {
        let vars = HomeVars {
            xdg_data_home: xdg.clone(),
            ..h.vars()
        };
        assert_eq!(
            data_folder(MacOs, &vars),
            Ok(Some(h.0.join("Library/Application Support/Shipmaster")))
        );
        let expected = if xdg.as_ref().is_some_and(|p| PathBuf::from(p).is_absolute()) {
            PathBuf::from(xdg.unwrap()).join("shipmaster")
        } else {
            h.0.join(".local/share/shipmaster")
        };
        assert_eq!(data_folder(Xdg, &vars), Ok(Some(expected)));
    }
    for vars in [h.vars(), HomeVars::default()] {
        let r = data_folder(Windows, &vars).unwrap_err();
        assert_eq!(r.code(), "installation_home_invalid");
        assert_eq!(
            r.text(),
            "shipmaster refused: shipmaster has no data folder on this system\nWhy: not supported on Windows yet; use WSL\nNext: run shipmaster in WSL, or set SHIPMASTER_HOME to an absolute path; or give the queue file's path on the command line"
        );
        assert!(r.args().is_empty());
    }
    let expected = if cfg!(target_os = "macos") {
        MacOs
    } else if cfg!(unix) {
        Xdg
    } else {
        Windows
    };
    assert_eq!(shipmaster_platform::data_rule(), expected);
}

#[test]
fn with_no_usable_home_there_is_no_installation() {
    let h = Home::new("no-home");
    let file = h.0.join("file");
    fs::write(&file, "not a folder").unwrap();
    for home in [
        None,
        Some("".into()),
        Some("relative".into()),
        Some("./home".into()),
        Some(h.0.join("missing").into()),
        Some(file.into()),
    ] {
        for rule in [MacOs, Xdg] {
            for xdg in [None, Some("/absolute/xdg".into())] {
                let vars = HomeVars {
                    home: home.clone(),
                    xdg_data_home: xdg,
                    ..HomeVars::default()
                };
                assert_eq!(data_folder(rule, &vars), Ok(None), "{rule:?} {vars:?}");
            }
        }
    }
}
