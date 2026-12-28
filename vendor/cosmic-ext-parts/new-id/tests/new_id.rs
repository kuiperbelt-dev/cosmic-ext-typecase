//! Each test has a folder of its own with made-up files.

use std::fs::{self, File};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::time::{Duration, SystemTime};

use cosmic_ext_new_id::{
    Carried, Folder, LoginItem, carry, carry_login_item, rename_applet, rename_default_app,
};

struct Home(PathBuf);

impl Home {
    fn new(test: &str) -> Home {
        let id = std::process::id();
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{test}-{id}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    /// State, then settings.
    fn folders(&self) -> Vec<Folder> {
        ["state", "config"]
            .iter()
            .map(|place| Folder::within(&self.0.join(place), "old", "New"))
            .collect()
    }

    fn names(&self, place: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.0.join(place))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn mode(&self, path: &str) -> u32 {
        fs::metadata(self.0.join(path))
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    }

    fn set_mode(&self, path: &str, mode: u32) {
        fs::set_permissions(self.0.join(path), fs::Permissions::from_mode(mode)).unwrap();
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn with_both(test: &str) -> Home {
    let home = Home::new(test);
    home.write("config/old/v1/theme", "dark");
    home.write("state/old/history", "one\ntwo\n");
    home
}

#[test]
fn everything_comes_along_and_the_old_stays() {
    let home = with_both("everything");
    home.write("config/old/secret", "x");
    home.set_mode("config/old/secret", 0o600);
    home.set_mode("config/old", 0o700);
    symlink("v1/theme", home.0.join("config/old/link")).unwrap();
    let then = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let history = File::options()
        .write(true)
        .open(home.0.join("state/old/history"));
    history.unwrap().set_modified(then).unwrap();

    assert!(matches!(carry(&home.folders()), Carried::Done));

    assert_eq!(home.read("config/New/v1/theme").as_deref(), Some("dark"));
    assert_eq!(
        home.read("state/New/history").as_deref(),
        Some("one\ntwo\n")
    );
    assert_eq!(home.mode("config/New/secret"), 0o600);
    assert_eq!(home.mode("config/New"), 0o700);
    let link = fs::read_link(home.0.join("config/New/link")).unwrap();
    assert_eq!(link, Path::new("v1/theme"));
    let copied = fs::metadata(home.0.join("state/New/history")).unwrap();
    assert_eq!(copied.modified().unwrap(), then);

    assert_eq!(home.read("config/old/v1/theme").as_deref(), Some("dark"));
    assert_eq!(
        home.read("state/old/history").as_deref(),
        Some("one\ntwo\n")
    );
    assert_eq!(home.names("config"), ["New", "old"]);
    assert_eq!(home.names("state"), ["New", "old"]);
}

#[test]
fn a_second_start_leaves_the_new_settings_alone() {
    let home = with_both("second");
    assert!(matches!(carry(&home.folders()), Carried::Done));
    home.write("config/New/v1/theme", "light");
    home.write("config/old/v1/theme", "changed by the earlier version");
    assert!(matches!(carry(&home.folders()), Carried::Nothing));
    assert_eq!(home.read("config/New/v1/theme").as_deref(), Some("light"));
}

#[test]
fn a_new_folder_that_is_there_is_never_touched() {
    let home = with_both("there");
    home.write("config/New/v1/theme", "light");
    assert!(matches!(carry(&home.folders()), Carried::Done));
    assert_eq!(home.read("config/New/v1/theme").as_deref(), Some("light"));
    assert_eq!(
        home.read("state/New/history").as_deref(),
        Some("one\ntwo\n")
    );
}

#[test]
fn a_first_install_makes_nothing() {
    let home = Home::new("first");
    assert!(matches!(carry(&home.folders()), Carried::Nothing));
    assert_eq!(home.names("."), [""; 0]);
}

/// The state is complete by then. It goes again, or the app would start with a history and no settings.
#[test]
fn a_file_that_cannot_be_read_leaves_nothing_behind() {
    let home = with_both("unreadable-file");
    home.write("config/old/v1/zone", "x");
    home.set_mode("config/old/v1/zone", 0o000);
    let result = carry(&home.folders());
    assert!(
        matches!(&result, Carried::Failed(e) if e.kind() == std::io::ErrorKind::PermissionDenied)
    );
    assert_eq!(home.names("config"), ["old"]);
    assert_eq!(home.names("state"), ["old"]);

    home.set_mode("config/old/v1/zone", 0o600);
    assert!(matches!(carry(&home.folders()), Carried::Done));
    assert_eq!(home.read("config/New/v1/zone").as_deref(), Some("x"));
}

#[test]
fn a_folder_that_cannot_be_read_is_a_failure_and_no_crash() {
    let home = with_both("unreadable-folder");
    home.set_mode("config/old", 0o000);
    let result = carry(&home.folders());
    home.set_mode("config/old", 0o700);
    assert!(matches!(result, Carried::Failed(_)));
    assert_eq!(home.names("config"), ["old"]);
    assert_eq!(home.names("state"), ["old"]);
}

#[test]
fn what_a_start_that_was_cut_off_left_is_removed_and_not_used() {
    let home = with_both("cut-off");
    home.write("config/.New.4194305.part/v1/theme", "ha");
    home.write("config/.New.notes.part/keep", "somebody else's");
    assert!(matches!(carry(&home.folders()), Carried::Done));
    assert_eq!(home.read("config/New/v1/theme").as_deref(), Some("dark"));
    assert_eq!(home.names("config"), [".New.notes.part", "New", "old"]);
}

#[test]
fn of_many_at_once_one_copies_and_all_find_it_whole() {
    let home = Home::new("many");
    for n in 0..300 {
        home.write(&format!("state/old/{n}"), "text");
        home.write(&format!("config/old/{n}"), "text");
    }
    let barrier = Barrier::new(8);
    let done: usize = std::thread::scope(|s| {
        let starts: Vec<_> = (0..8)
            .map(|_| {
                s.spawn(|| {
                    barrier.wait();
                    let result = carry(&home.folders());
                    assert_eq!(home.names("config/New").len(), 300);
                    assert_eq!(home.names("state/New").len(), 300);
                    match result {
                        Carried::Done => 1,
                        Carried::Nothing => 0,
                        other => panic!("{other:?}"),
                    }
                })
            })
            .collect();
        starts.into_iter().map(|t| t.join().unwrap()).sum()
    });
    assert_eq!(done, 1);
    assert_eq!(home.names("config"), ["New", "old"]);
}

#[test]
fn a_login_item_that_is_off_stays_off() {
    for (n, off) in [
        "[Desktop Entry]\nType=Application\nHidden=true\n",
        "[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n",
        "",
    ]
    .iter()
    .enumerate()
    {
        let home = Home::new(&format!("login-off-{n}"));
        home.write("autostart/old.desktop", off);
        let carried = carry_login_item(&home.0, "old", "New").unwrap();
        assert_eq!(carried, LoginItem::Off, "{off}");
        assert_eq!(home.read("autostart/New.desktop").as_deref(), Some(*off));
        assert_eq!(home.names("autostart"), ["New.desktop", "old.desktop"]);
        let again = carry_login_item(&home.0, "old", "New").unwrap();
        assert_eq!(again, LoginItem::Nothing);
    }
}

#[test]
fn a_login_item_turned_on_again_is_not_turned_off() {
    let home = Home::new("login-on");
    home.write("autostart/old.desktop", "[Desktop Entry]\nHidden=true\n");
    home.write("autostart/New.desktop", "[Desktop Entry]\nExec=new\n");
    let carried = carry_login_item(&home.0, "old", "New").unwrap();
    assert_eq!(carried, LoginItem::Nothing);
    let text = home.read("autostart/New.desktop").unwrap();
    assert_eq!(text, "[Desktop Entry]\nExec=new\n");
}

#[test]
fn a_login_item_of_the_users_own_comes_along() {
    let home = Home::new("login-own");
    assert_eq!(
        carry_login_item(&home.0, "old", "New").unwrap(),
        LoginItem::Nothing
    );
    assert_eq!(home.names("."), [""; 0]);
    home.write(
        "autostart/old.desktop",
        "[Desktop Entry]\nExec=app --quiet\nHidden=false\n",
    );
    assert_eq!(
        carry_login_item(&home.0, "old", "New").unwrap(),
        LoginItem::On
    );
    // The desktop starts every item there: a second one would start the app twice.
    assert_eq!(home.names("autostart"), ["New.desktop"]);
    assert_eq!(
        home.read("autostart/New.desktop").as_deref(),
        Some("[Desktop Entry]\nExec=app --quiet\nHidden=false\n")
    );
}

const OLD: &str = "org.example.old_name.Applet";
const NEW: &str = "org.example.NewName.Applet";
const PANEL: &str = "cosmic/com.system76.CosmicPanel.Panel/v1";
const DOCK: &str = "cosmic/com.system76.CosmicPanel.Dock/v1";

fn rename(home: &Home) -> bool {
    rename_applet(&home.0, OLD, NEW).unwrap()
}

#[test]
fn the_new_name_takes_the_place_of_the_old_one() {
    let home = Home::new("applet-place");
    home.write(&format!("{PANEL}/plugins_center"), r#"Some(["clock"])"#);
    home.write(
        &format!("{PANEL}/plugins_wings"),
        r#"Some((["a"], ["b", "org.example.old_name.Applet", "c"]))"#,
    );
    assert!(rename(&home));
    assert_eq!(
        home.read(&format!("{PANEL}/plugins_wings")).unwrap(),
        r#"Some((["a"], ["b", "org.example.NewName.Applet", "c"]))"#
    );
    assert_eq!(
        home.read(&format!("{PANEL}/plugins_center")).unwrap(),
        r#"Some(["clock"])"#
    );
    assert_eq!(home.names(PANEL), ["plugins_center", "plugins_wings"]);
    assert!(!rename(&home));
}

#[test]
fn it_is_found_in_the_middle_of_the_dock() {
    let home = Home::new("applet-dock");
    home.write(
        &format!("{DOCK}/plugins_center"),
        r#"Some(["org.example.old_name.Applet"])"#,
    );
    assert!(rename(&home));
    assert_eq!(
        home.read(&format!("{DOCK}/plugins_center")).unwrap(),
        r#"Some(["org.example.NewName.Applet"])"#
    );
}

#[test]
fn the_applet_is_never_on_one_bar_twice() {
    let home = Home::new("applet-twice");
    let (wings, center) = (
        format!("{PANEL}/plugins_wings"),
        format!("{PANEL}/plugins_center"),
    );
    home.write(&center, r#"Some(["org.example.NewName.Applet"])"#);
    home.write(
        &wings,
        r#"Some((["org.example.old_name.Applet" , "a"], ["b"]))"#,
    );
    assert!(rename(&home));
    assert_eq!(home.read(&wings).unwrap(), r#"Some(([ "a"], ["b"]))"#);
    assert_eq!(
        home.read(&center).unwrap(),
        r#"Some(["org.example.NewName.Applet"])"#
    );

    // A comma at the end of a list is allowed in this format.
    home.write(
        &wings,
        r#"Some((["a"], ["b", "org.example.old_name.Applet"]))"#,
    );
    assert!(rename(&home));
    assert_eq!(home.read(&wings).unwrap(), r#"Some((["a"], ["b", ]))"#);
}

#[test]
fn panel_and_dock_can_both_have_it() {
    let home = Home::new("applet-both");
    let (panel, dock) = (
        format!("{PANEL}/plugins_center"),
        format!("{DOCK}/plugins_center"),
    );
    home.write(&panel, r#"Some(["org.example.old_name.Applet"])"#);
    home.write(&dock, r#"Some(["org.example.old_name.Applet"])"#);
    assert!(rename(&home));
    assert_eq!(
        home.read(&panel).unwrap(),
        r#"Some(["org.example.NewName.Applet"])"#
    );
    assert_eq!(
        home.read(&dock).unwrap(),
        r#"Some(["org.example.NewName.Applet"])"#
    );
}

/// Other applets of the app begin with the same ID.
#[test]
fn a_longer_name_is_another_applet() {
    let home = Home::new("applet-longer");
    let list = r#"Some(["org.example.old_name.Applet2", "org.example.old_name"])"#;
    home.write(&format!("{PANEL}/plugins_center"), list);
    assert!(!rename(&home));
    assert_eq!(home.read(&format!("{PANEL}/plugins_center")).unwrap(), list);
}

#[test]
fn a_home_without_panel_lists_gets_none() {
    let home = Home::new("applet-none");
    assert!(!rename(&home));
    assert_eq!(home.names(""), [] as [&str; 0]);
}

#[test]
fn the_users_default_app_stays_the_default() {
    let home = Home::new("default");
    home.write(
        "real/mimeapps.list",
        "[Default Applications]\ntext/a=old.desktop\ntext/b=other.desktop;old.desktop;\ntext/c=old.desktop.x;cold.desktop\n\n\
         [Added Associations]\ntext/a=old.desktop;New.desktop;\ntext/b=New.desktop;b.desktop;old.desktop;\n",
    );
    symlink("real/mimeapps.list", home.0.join("mimeapps.list")).unwrap();
    assert!(rename_default_app(&home.0, "old", "New").unwrap());
    assert_eq!(
        home.read("real/mimeapps.list").unwrap(),
        "[Default Applications]\ntext/a=New.desktop\ntext/b=other.desktop;New.desktop;\ntext/c=old.desktop.x;cold.desktop\n\n\
         [Added Associations]\ntext/a=New.desktop;\ntext/b=New.desktop;b.desktop;\n",
    );
    assert!(home.0.join("mimeapps.list").is_symlink());
    assert_eq!(home.names("real"), ["mimeapps.list"]);
    assert!(!rename_default_app(&home.0, "old", "New").unwrap());
}

#[test]
fn without_a_choice_of_default_apps_there_is_no_file() {
    let home = Home::new("default-none");
    assert!(!rename_default_app(&home.0, "old", "New").unwrap());
    assert_eq!(home.names(""), [] as [&str; 0]);
}
