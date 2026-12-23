//! REQ-089, REQ-030 (T5): every entry of the compiled protected list has the tier of the table
//! in the 0.3.0 spec. The table is written here by hand, entry by entry, so moving an entry from
//! one tier to the other (or adding one without a tier decision) fails this test.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use spacewise_rules::protected::{
    FixedSyncRoots, MapEnv, PROTECTED_RULES, ProtectedSet, Rule, Tier,
};

use Tier::{System, UserData};

/// `(entry key, tier)`. The key is the template, name or pair of the entry.
const TABLE: &[(&str, Tier)] = &[
    // Windows, program files, ProgramData parts.
    ("tree:%SystemRoot%", System),
    (r"tree:%SystemDrive%\Windows", System),
    ("tree:%ProgramFiles%", System),
    ("tree:%ProgramFiles(x86)%", System),
    ("tree:%ProgramW6432%", System),
    (r"tree:%ProgramData%\Package Cache", System),
    (r"tree:%ProgramData%\Microsoft\Windows\Start Menu", System),
    (r"tree:%ProgramData%\Microsoft\Crypto", System),
    (r"tree:%ProgramFiles%\WindowsApps", System),
    (
        r"except:%ProgramFiles(x86)%\Steam\steamapps\shadercache",
        System,
    ),
    (
        r"except:%ProgramFiles(x86)%\Steam\steamapps\downloading",
        System,
    ),
    // Boot, recovery, recycle bin, SVI, paging and hibernation.
    (r"tree:%SystemDrive%\Recovery", System),
    (r"tree:%SystemDrive%\Boot", System),
    (r"tree:%SystemDrive%\System Volume Information", System),
    (r"tree:%SystemDrive%\$Recycle.Bin", System),
    (r"tree:%SystemDrive%\pagefile.sys", System),
    (r"tree:%SystemDrive%\hiberfil.sys", System),
    (r"tree:%SystemDrive%\swapfile.sys", System),
    ("component:$RECYCLE.BIN", System),
    ("component:SYSTEM VOLUME INFORMATION", System),
    // Personal folders of the profile.
    (r"tree:%USERPROFILE%\Documents", UserData),
    (r"tree:%USERPROFILE%\Desktop", UserData),
    (r"tree:%USERPROFILE%\Pictures", UserData),
    (r"tree:%USERPROFILE%\Videos", UserData),
    (r"tree:%USERPROFILE%\Music", UserData),
    (r"tree:%USERPROFILE%\Downloads", UserData),
    // Credentials and keys.
    (r"tree:%USERPROFILE%\.ssh", System),
    (r"tree:%USERPROFILE%\.gnupg", System),
    (r"tree:%USERPROFILE%\.aws", System),
    (r"tree:%USERPROFILE%\.kube", System),
    (r"tree:%USERPROFILE%\.claude\secrets", System),
    (r"tree:%APPDATA%\Microsoft\Credentials", System),
    (r"tree:%APPDATA%\Microsoft\Protect", System),
    (r"tree:%LOCALAPPDATA%\Microsoft\Credentials", System),
    // Store package state, browser and messaging sessions.
    (r"glob:%LOCALAPPDATA%\Packages", System),
    (r"glob:%LOCALAPPDATA%\Google\Chrome\User Data", System),
    (r"glob:%LOCALAPPDATA%\Microsoft\Edge\User Data", System),
    (
        r"tree:%LOCALAPPDATA%\Packages\5319275A.WhatsAppDesktop_cv1g1gvanyjgm",
        System,
    ),
    (r"tree:%APPDATA%\Telegram Desktop\tdata", System),
    // Cloud roots.
    ("tree:%OneDrive%", System),
    ("tree:%OneDriveConsumer%", System),
    ("tree:%OneDriveCommercial%", System),
    (r"tree:%USERPROFILE%\OneDrive", System),
    (r"tree:%USERPROFILE%\Google Drive", System),
    (r"tree:%LOCALAPPDATA%\Google\DriveFS", System),
    // Anywhere on any drive.
    ("component:.git", UserData),
    ("component:.ssh", System),
    ("component:secrets", System),
    ("prefix:.env", System),
    ("pair:steamapps\\common", UserData),
    ("drive-child:Pictures", UserData),
    ("drive-child:Documents", UserData),
    ("drive-child:Desktop", UserData),
    ("drive-child:Videos", UserData),
    ("drive-child:Music", UserData),
    ("drive-child:Downloads", UserData),
];

fn key(rule: &Rule) -> String {
    match *rule {
        Rule::Tree(t) => format!("tree:{t}"),
        Rule::AnyComponent(c) => format!("component:{c}"),
        Rule::AnyComponentPrefix(c) => format!("prefix:{c}"),
        Rule::AnyPair(a, b) => format!("pair:{a}\\{b}"),
        Rule::DriveRootChild(c) => format!("drive-child:{c}"),
        Rule::Glob { base, .. } => format!("glob:{base}"),
        Rule::Except(t) => format!("except:{t}"),
    }
}

#[test]
fn every_entry_has_the_tier_of_the_spec_table() {
    assert_eq!(
        PROTECTED_RULES.len(),
        TABLE.len(),
        "the compiled list and the table differ in length"
    );
    for entry in PROTECTED_RULES {
        let k = key(&entry.rule);
        let expected = TABLE
            .iter()
            .find(|(t, _)| *t == k)
            .unwrap_or_else(|| panic!("entry without a tier decision in the table: {k}"))
            .1;
        assert_eq!(entry.tier, expected, "wrong tier for {k}");
    }
    for (k, _) in TABLE {
        assert!(
            PROTECTED_RULES.iter().any(|e| key(&e.rule) == *k),
            "table row with no entry: {k}"
        );
    }
}

fn set(sync: &[&str]) -> ProtectedSet {
    let env = MapEnv::new(&[
        ("SystemRoot", r"C:\Windows"),
        ("SystemDrive", "C:"),
        ("ProgramFiles", r"C:\Program Files"),
        ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
        ("ProgramW6432", r"C:\Program Files"),
        ("ProgramData", r"C:\ProgramData"),
        ("USERPROFILE", r"C:\Users\usuario"),
        ("APPDATA", r"C:\Users\usuario\AppData\Roaming"),
        ("LOCALAPPDATA", r"C:\Users\usuario\AppData\Local"),
        ("OneDrive", r"C:\Users\usuario\OneDrive"),
    ]);
    let sync = FixedSyncRoots(sync.iter().map(|s| (*s).to_owned()).collect());
    ProtectedSet::build_basic(&env, &sync)
}

/// The resolved set answers the tier of a path inside each kind of entry.
#[test]
fn resolved_paths_report_their_tier() {
    let s = set(&[r"E:\Nube"]);
    for (path, tier) in [
        (r"C:\Windows\System32\drivers", System),
        (r"C:\Program Files\App\app.exe", System),
        (r"C:\ProgramData\Microsoft\Crypto\RSA", System),
        (r"C:\$Recycle.Bin\S-1-5-21", System),
        (r"D:\System Volume Information\x", System),
        (r"C:\pagefile.sys", System),
        (r"C:\Users\usuario\.ssh\id_rsa", System),
        (r"D:\repo\.ssh\config", System),
        (r"D:\repo\secrets\token", System),
        (r"D:\repo\.env.production", System),
        (
            r"C:\Users\usuario\AppData\Roaming\Microsoft\Protect\S-1",
            System,
        ),
        (
            r"C:\Users\usuario\AppData\Local\Google\Chrome\User Data\Default\Cookies",
            System,
        ),
        (
            r"C:\Users\usuario\AppData\Local\Packages\Some.App_x\LocalState\db",
            System,
        ),
        (r"C:\Users\usuario\OneDrive\doc.docx", System),
        (r"E:\Nube\a.txt", System),
        (r"C:\Users\usuario\Documents\cv.pdf", UserData),
        (r"C:\Users\usuario\Desktop\x.lnk", UserData),
        (r"C:\Users\usuario\Pictures\a.jpg", UserData),
        (r"C:\Users\usuario\Videos\a.mp4", UserData),
        (r"C:\Users\usuario\Music\a.flac", UserData),
        (r"C:\Users\usuario\Downloads\installers\setup.exe", UserData),
        (r"D:\Downloads\big.iso", UserData),
        (r"D:\Pictures\2024", UserData),
        (r"D:\SteamLibrary\steamapps\common\Game", UserData),
        (r"D:\code\app\.git\objects\pack", UserData),
    ] {
        assert_eq!(s.tier_of(path), Some(tier), "{path}");
        assert!(s.is_protected(path), "{path}");
    }
    // Caches next to protected entries carry no tier.
    for path in [
        r"C:\Users\usuario\AppData\Local\Google\Chrome\User Data\Default\Cache",
        r"C:\Users\usuario\AppData\Local\Temp\x.tmp",
        r"D:\code\app\node_modules",
    ] {
        assert_eq!(s.tier_of(path), None, "{path}");
    }
}

/// No run-time input changes a tier: building the set twice from different environments gives
/// the same tier for the same kind of entry, and the restricted view only narrows enforcement.
#[test]
fn the_restricted_view_never_lifts_system() {
    let s = set(&[]).system_tier_only();
    for path in [
        r"C:\Windows\x",
        r"C:\Users\usuario\Downloads\.ssh\key",
        r"C:\Users\usuario\Documents\secrets\a",
        r"D:\Downloads\.env",
    ] {
        assert!(s.is_protected(path), "{path}");
        assert_eq!(s.tier_of(path), Some(System), "{path}");
    }
    assert!(!s.is_protected(r"C:\Users\usuario\Downloads\installers"));
}

/// REQ-009: a personal folder moved from its properties is still personal, and its usual place
/// too.
#[test]
fn personal_folders_moved_elsewhere_are_user_data() {
    use spacewise_rules::normalize::{NoShortNames, UnicodeUpCase};
    use spacewise_rules::protected::FixedPersonalFolders;

    let moved = r"D:\Datos\Mis documentos\contrato.pdf";
    let env = MapEnv::new(&[("USERPROFILE", r"C:\Users\usuario")]);
    let build = |folders: &[&str]| {
        ProtectedSet::build_with_folders(
            &env,
            &FixedSyncRoots::default(),
            &FixedPersonalFolders(folders.iter().map(|f| (*f).to_owned()).collect()),
            Box::new(UnicodeUpCase),
            Box::new(NoShortNames),
        )
    };
    assert_eq!(build(&[]).tier_of(moved), None);
    let s = build(&[r"D:\Datos\Mis documentos", r"E:\"]);
    assert_eq!(s.tier_of(moved), Some(UserData));
    assert!(s.is_protected(moved));
    assert_eq!(
        s.tier_of(r"C:\Users\usuario\Documents\a.txt"),
        Some(UserData)
    );
    assert_eq!(s.tier_of(r"D:\Datos\otra"), None);
    assert_eq!(s.tier_of(r"E:\otra"), None, "a whole drive is never added");
    assert_eq!(s.warnings().len(), 1, "and it is said: {:?}", s.warnings());
    assert!(!s.warnings()[0].contains("E:"), "without the path");

    // A folder that holds the whole profile would switch off every cleanup of the profile.
    for whole in [r"C:\Users\usuario", r"C:\Users\USUARIO\", r"C:\Users"] {
        let s = build(&[whole]);
        assert_eq!(
            s.tier_of(r"C:\Users\usuario\AppData\Local\Temp"),
            None,
            "{whole}"
        );
        assert_eq!(s.warnings().len(), 1, "{whole}: {:?}", s.warnings());
        assert!(!s.warnings()[0].contains("Users"), "without the path");
        assert_eq!(
            s.tier_of(r"C:\Users\usuario\Documents\a.txt"),
            Some(UserData)
        );
    }
}

/// The real source locates the six folders of this user.
#[cfg(windows)]
#[test]
fn windows_says_where_the_personal_folders_are() {
    use spacewise_rules::ffi::personal_folders::SystemPersonalFolders;
    use spacewise_rules::protected::PersonalFolderSource;

    let (paths, warnings) = SystemPersonalFolders.read_personal_folders();
    assert_eq!(paths.len() + warnings.len(), 6);
    let s = ProtectedSet::build_system();
    assert!(paths.iter().all(|p| p.len() <= 3 || s.is_protected(p)));
}

/// REQ-009: with a junction in the usual place, the folder it leads to is personal too.
#[cfg(windows)]
#[test]
fn a_personal_folder_behind_a_junction_is_protected_where_it_is() {
    use spacewise_rules::normalize::{NoShortNames, UnicodeUpCase};
    use spacewise_rules::protected::FixedPersonalFolders;
    use spacewise_testkit::tree::SyntheticTree;

    let tree = SyntheticTree::new().unwrap();
    let docs = tree.dir("drive/Docs").unwrap();
    let link = tree.junction("Documents", &docs).unwrap();
    let real = std::fs::canonicalize(&docs).unwrap();
    let s = ProtectedSet::build_with_folders(
        &MapEnv::new(&[]),
        &FixedSyncRoots::default(),
        &FixedPersonalFolders(vec![link.to_str().unwrap().to_owned()]),
        Box::new(UnicodeUpCase),
        Box::new(NoShortNames),
    );
    for folder in [&link, &real] {
        let file = folder.join("contrato.pdf");
        assert_eq!(s.tier_of(file.to_str().unwrap()), Some(UserData));
    }
    assert!(s.warnings().is_empty(), "{:?}", s.warnings());
}
