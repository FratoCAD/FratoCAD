//! Writes the per-user Windows Installer package (`.msi`).
//!
//! The package installs below the user's local app data (`%LOCALAPPDATA%\Programs\FratoCAD`),
//! needs no administrator rights, adds a start menu entry, registers the file type `.frato` for
//! the current user, shows up in "Apps" for uninstalling, and replaces an older version when a new
//! one is installed (major upgrade: the old version is removed first). There is no dialog: the
//! installer shows only its progress window.
//!
//! The tables are written directly with the `msi` crate, the files travel in an embedded cabinet
//! made with the `cab` crate. Nothing runs at install time except Windows' own standard actions.

use std::collections::BTreeMap;
use std::io::{Cursor, Write};

use msi::{Column, Insert, Package, PackageType, Value};
use uuid::Uuid;

use crate::util::{Context, Res};

/// What a package is called and where it goes. A trial package has other values here and is otherwise the same,
/// so that it can be installed and removed beside a real FratoCAD (`tools/try-installer.ps1`).
#[derive(Debug, PartialEq, Eq)]
pub struct Names {
    /// Also the key below `Software` and the first word of every file name.
    pub product: &'static str,
    /// The same for every version and language: Windows finds an older install through it.
    upgrade_code: &'static str,
    /// The program folder, as `short|long` where the name is longer than 8 characters.
    folder: &'static str,
    /// The first five letters of the short names in the start menu.
    short: &'static str,
    /// Where the file type is entered, below `HKEY_CURRENT_USER`.
    classes: &'static str,
    /// Put before what the codes of the components are made from.
    seed: &'static str,
    /// The folder below the target folder in which the finished files lie.
    pub out: &'static str,
}

pub const RELEASED: Names = Names {
    product: "FratoCAD",
    upgrade_code: "{6B0C6E1A-3F55-4B1B-9E0F-0D7A5C2E8A41}",
    folder: "FratoCAD",
    short: "FRATO",
    classes: "Software\\Classes",
    seed: "",
    out: "package",
};

pub const TRIAL: Names = Names {
    product: "FratoCAD-Probe",
    upgrade_code: "{B7D1F0C4-52E9-4A6D-8C33-91E4A07F6D25}",
    folder: "FRATOPRB|FratoCAD-Probe",
    short: "PROBE",
    classes: "Software\\FratoCAD-Probe\\Classes",
    seed: "trial ",
    out: "package-trial",
};

const MANUFACTURER: &str = "FratoCAD contributors";
const CABINET: &str = "fratocad.cab";
/// Windows Installer 5.0 (Windows 7) is the minimum.
const MINIMUM_INSTALLER: i32 = 500;
pub const EXE: &str = "fratocad.exe";
const APP_ICON: &str = "AppIcon.ico";
const FILE_ICON: &str = "FileIcon.ico";
/// The file icon, as it is named in the list of files of the program folder.
pub const FILE_ICON_FILE: &str = "frato-file.ico";

/// Texts that differ by language. Only Latin-1 characters: the database uses code page 1252.
pub struct Language {
    pub lcid: u16,
    pub tag: &'static str,
    pub comments: &'static str,
    pub shortcut: &'static str,
    /// The manual next to the program, which the start menu opens (made by `xtask manual`).
    pub manual: &'static str,
    /// Its entry in the start menu: the short name of the file system, and the one that is shown.
    /// Released names; a trial puts its own in ([`Names::manual_entry`]).
    pub manual_entry: (&'static str, &'static str),
    pub open_with: &'static str,
    pub document: &'static str,
    pub newer_found: &'static str,
    pub old_windows: &'static str,
}

pub const GERMAN: Language = Language {
    lcid: 1031,
    tag: "de",
    comments: "FratoCAD, CAD fuer den Holzbau. Installiert ohne Administratorrechte fuer den aktuellen Benutzer.",
    shortcut: "3D-CAD fuer den Holzbau",
    manual: "Handbuch.html",
    manual_entry: ("FRATOHB", "FratoCAD Handbuch"),
    open_with: "Mit FratoCAD \u{f6}ffnen",
    document: "FratoCAD-Modell",
    newer_found: "Eine neuere Version von FratoCAD ist bereits installiert.",
    old_windows: "FratoCAD braucht Windows 10 oder neuer.",
};

pub const ENGLISH: Language = Language {
    lcid: 1033,
    tag: "en",
    comments: "FratoCAD, CAD for timber construction. Installs for the current user, no administrator rights needed.",
    shortcut: "3D CAD for timber construction",
    manual: "Manual.html",
    manual_entry: ("FRATOMAN", "FratoCAD Manual"),
    open_with: "Open with FratoCAD",
    document: "FratoCAD model",
    newer_found: "A newer version of FratoCAD is already installed.",
    old_windows: "FratoCAD needs Windows 10 or newer.",
};

impl Names {
    fn manual_entry(&self, language: &Language) -> (String, String) {
        let (short, shown) = language.manual_entry;
        (
            short.replacen(RELEASED.short, self.short, 1),
            shown.replacen(RELEASED.product, self.product, 1),
        )
    }
}

const PUBLIC: &str = concat!(
    "https://github.com/",
    include_str!("../../public-repository.txt")
);

/// What goes into the package.
pub struct Input<'a> {
    pub names: &'a Names,
    pub version: &'a str,
    /// Name and content of every file for the program folder. Must contain `fratocad.exe`.
    pub files: &'a [(String, Vec<u8>)],
    pub app_icon: &'a [u8],
    pub file_icon: &'a [u8],
}

/// A GUID derived from a text, so that a rebuild gives the same package.
fn guid(seed: impl AsRef<[u8]>) -> Uuid {
    let seed = seed.as_ref();
    let hash = |start: u64| {
        let mut value = start;
        for &byte in seed {
            value ^= u64::from(byte);
            value = value.wrapping_mul(0x0000_0100_0000_01b3);
        }
        value
    };
    let high = hash(0xcbf2_9ce4_8422_2325);
    let low = hash(0x8422_2325_cbf2_9ce4 ^ high.rotate_left(17));
    let bits = (u128::from(high) << 64) | u128::from(low);
    // Version 4 layout, variant 1.
    let bits = (bits & !(0xf_u128 << 76)) | (0x4_u128 << 76);
    let bits = (bits & !(0x3_u128 << 62)) | (0x2_u128 << 62);
    Uuid::from_u128(bits)
}

fn braced(seed: &str) -> String {
    format!("{{{}}}", guid(seed).to_string().to_ascii_uppercase())
}

/// An identifier for the tables: letters, digits, underscores.
fn identifier(prefix: &str, name: &str) -> String {
    let body: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    format!("{prefix}{body}")
}

/// Windows Installer wants `short|long` file names unless the name is a valid 8.3 name itself.
/// `taken` collects the upper-case short names already given in the folder.
pub fn short_and_long(name: &str, taken: &mut Vec<String>) -> String {
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    let clean = |text: &str, limit: usize| -> String {
        text.chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .take(limit)
            .collect::<String>()
            .to_ascii_uppercase()
    };
    let fits = stem.len() <= 8
        && extension.len() <= 3
        && !stem.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
        && name.matches('.').count() <= 1;
    if fits {
        taken.push(name.to_ascii_uppercase());
        return name.to_owned();
    }
    let extension = clean(extension, 3);
    let mut counter = 1;
    loop {
        let tail = format!("~{counter}");
        let head = clean(stem, 8usize.saturating_sub(tail.len()));
        let short = if extension.is_empty() {
            format!("{head}{tail}")
        } else {
            format!("{head}{tail}.{extension}")
        };
        if !taken.contains(&short) {
            taken.push(short.clone());
            return format!("{short}|{name}");
        }
        counter += 1;
    }
}

/// `major.minor.build` with Windows Installer's limits (255.255.65535).
pub fn product_version(version: &str) -> Res<String> {
    let numbers: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    match numbers.as_deref() {
        Some([major, minor, build]) if *major <= 255 && *minor <= 255 && *build <= 65535 => {
            Ok(version.to_owned())
        }
        _ => Err(format!(
            "version {version} does not fit a Windows Installer version (major.minor.build, at most 255.255.65535)"
        )),
    }
}

fn s(text: &str) -> Value {
    Value::Str(text.to_owned())
}

fn key(name: &str, length: usize) -> Column {
    Column::build(name).primary_key().id_string(length)
}

fn id(name: &str, length: usize) -> Column {
    Column::build(name).id_string(length)
}

fn id_null(name: &str, length: usize) -> Column {
    Column::build(name).nullable().id_string(length)
}

fn text_null(name: &str, length: usize) -> Column {
    Column::build(name)
        .nullable()
        .localizable()
        .text_string(length)
}

fn int(name: &str) -> Column {
    Column::build(name).int16()
}

fn int_null(name: &str) -> Column {
    Column::build(name).nullable().int16()
}

type Pack = Package<Cursor<Vec<u8>>>;

fn insert(package: &mut Pack, table: &str, rows: Vec<Vec<Value>>) -> Res<()> {
    package
        .insert_rows(Insert::into(table).rows(rows))
        .context(format!("filling table {table}"))
}

fn create(package: &mut Pack, table: &str, columns: Vec<Column>) -> Res<()> {
    package
        .create_table(table, columns)
        .context(format!("creating table {table}"))
}

fn create_tables(package: &mut Pack) -> Res<()> {
    create(
        package,
        "Property",
        vec![
            key("Property", 72),
            Column::build("Value").localizable().text_string(0),
        ],
    )?;
    create(
        package,
        "Directory",
        vec![
            key("Directory", 72),
            id_null("Directory_Parent", 72),
            Column::build("DefaultDir")
                .localizable()
                .category(msi::Category::DefaultDir)
                .string(255),
        ],
    )?;
    create(
        package,
        "Component",
        vec![
            key("Component", 72),
            Column::build("ComponentId")
                .nullable()
                .category(msi::Category::Guid)
                .string(38),
            id("Directory_", 72),
            int("Attributes"),
            Column::build("Condition").nullable().string(255),
            id_null("KeyPath", 72),
        ],
    )?;
    create(
        package,
        "Feature",
        vec![
            key("Feature", 38),
            id_null("Feature_Parent", 38),
            text_null("Title", 64),
            text_null("Description", 255),
            int_null("Display"),
            int("Level"),
            id_null("Directory_", 72),
            int("Attributes"),
        ],
    )?;
    create(
        package,
        "FeatureComponents",
        vec![key("Feature_", 38), key("Component_", 72)],
    )?;
    create(
        package,
        "File",
        vec![
            key("File", 72),
            id("Component_", 72),
            Column::build("FileName")
                .localizable()
                .category(msi::Category::Filename)
                .string(255),
            Column::build("FileSize").int32(),
            Column::build("Version").nullable().string(72),
            Column::build("Language").nullable().string(20),
            int_null("Attributes"),
            int("Sequence"),
        ],
    )?;
    create(
        package,
        "Media",
        vec![
            Column::build("DiskId").primary_key().int16(),
            int("LastSequence"),
            text_null("DiskPrompt", 64),
            Column::build("Cabinet").nullable().string(255),
            Column::build("VolumeLabel").nullable().string(32),
            Column::build("Source").nullable().string(72),
        ],
    )?;
    create(
        package,
        "Registry",
        vec![
            key("Registry", 72),
            int("Root"),
            Column::build("Key").localizable().formatted_string(255),
            Column::build("Name")
                .nullable()
                .localizable()
                .formatted_string(255),
            Column::build("Value")
                .nullable()
                .localizable()
                .formatted_string(0),
            id("Component_", 72),
        ],
    )?;
    create(
        package,
        "Shortcut",
        vec![
            key("Shortcut", 72),
            id("Directory_", 72),
            Column::build("Name")
                .localizable()
                .category(msi::Category::Filename)
                .string(128),
            id("Component_", 72),
            Column::build("Target").string(72),
            Column::build("Arguments").nullable().formatted_string(255),
            text_null("Description", 255),
            int_null("Hotkey"),
            id_null("Icon_", 72),
            int_null("IconIndex"),
            int_null("ShowCmd"),
            id_null("WkDir", 72),
        ],
    )?;
    create(
        package,
        "Icon",
        vec![key("Name", 72), Column::build("Data").binary()],
    )?;
    create(
        package,
        "Upgrade",
        vec![
            Column::build("UpgradeCode")
                .primary_key()
                .category(msi::Category::Guid)
                .string(38),
            Column::build("VersionMin")
                .primary_key()
                .nullable()
                .string(20),
            Column::build("VersionMax")
                .primary_key()
                .nullable()
                .string(20),
            Column::build("Language")
                .primary_key()
                .nullable()
                .string(255),
            Column::build("Attributes").primary_key().int32(),
            Column::build("Remove").nullable().formatted_string(255),
            id("ActionProperty", 72),
        ],
    )?;
    create(
        package,
        "LaunchCondition",
        vec![
            Column::build("Condition").primary_key().string(255),
            Column::build("Description")
                .localizable()
                .formatted_string(255),
        ],
    )?;
    for table in ["InstallExecuteSequence", "AdminExecuteSequence"] {
        let columns = vec![
            key("Action", 72),
            Column::build("Condition").nullable().string(255),
            Column::build("Sequence").nullable().int16(),
        ];
        create(package, table, columns)?;
    }
    Ok(())
}

/// What an administrative extraction (`msiexec /a`) runs: copies the files, nothing else.
const ADMIN_SEQUENCE: [(&str, i32); 8] = [
    ("CostInitialize", 800),
    ("FileCost", 900),
    ("CostFinalize", 1000),
    ("InstallValidate", 1400),
    ("InstallInitialize", 1500),
    ("InstallAdminPackage", 3900),
    ("InstallFiles", 4000),
    ("InstallFinalize", 6600),
];

/// The standard actions, in the order Windows Installer documents for a per-user install with a
/// major upgrade. `RemoveExistingProducts` after `InstallValidate` removes the old version first.
const SEQUENCE: [(&str, i32); 21] = [
    ("FindRelatedProducts", 25),
    ("LaunchConditions", 100),
    ("CostInitialize", 800),
    ("FileCost", 900),
    ("CostFinalize", 1000),
    ("MigrateFeatureStates", 1200),
    ("InstallValidate", 1400),
    ("RemoveExistingProducts", 1450),
    ("InstallInitialize", 1500),
    ("ProcessComponents", 1600),
    ("UnpublishFeatures", 1800),
    ("RemoveRegistryValues", 2600),
    ("RemoveShortcuts", 3200),
    ("RemoveFiles", 3500),
    ("InstallFiles", 4000),
    ("CreateShortcuts", 4500),
    ("WriteRegistryValues", 5000),
    ("RegisterProduct", 6100),
    ("PublishFeatures", 6300),
    ("PublishProduct", 6400),
    ("InstallFinalize", 6600),
];

/// Builds the package for one language and returns its bytes.
pub fn build(input: &Input, language: &Language) -> Res<Vec<u8>> {
    let version = product_version(input.version)?;
    let names = input.names;
    let product = names.product;
    if !input.files.iter().any(|(name, _)| name == EXE) {
        return Err(format!("the file list has no {EXE}"));
    }

    let mut package = Package::create(PackageType::Installer, Cursor::new(Vec::new()))
        .context("creating the package")?;
    package.set_database_codepage(msi::CodePage::Windows1252);
    {
        let info = package.summary_info_mut();
        info.set_codepage(msi::CodePage::Windows1252);
        info.set_title("Installation Database");
        info.set_subject(product);
        info.set_author(MANUFACTURER);
        info.set_comments(language.comments);
        info.set_arch("x64");
        info.set_languages(&[msi::LanguageId::from_id(language.lcid)]);
        info.set_creating_application("FratoCAD xtask");
        info.set_creation_time_to_now();
        info.set_page_count(MINIMUM_INSTALLER);
        // 2: compressed files, long file names; 8: runs without elevated rights.
        info.set_word_count(10);
    }
    create_tables(&mut package)?;

    let pair = |name: &str, value: &str| vec![s(name), s(value)];
    insert(
        &mut package,
        "Property",
        vec![
            pair("ProductName", product),
            pair("ProductVersion", &version),
            pair("ProductLanguage", &language.lcid.to_string()),
            pair("Manufacturer", MANUFACTURER),
            pair("UpgradeCode", names.upgrade_code),
            pair("ARPPRODUCTICON", APP_ICON),
            pair("ARPHELPLINK", PUBLIC),
            pair("ARPURLINFOABOUT", PUBLIC),
            pair("ARPNOMODIFY", "1"),
            pair("INSTALLLEVEL", "1"),
            // "a": every file is written. Otherwise Windows compares the program with that of the old version,
            // keeps the old one, and then removes it with the old version: no program is left.
            pair("REINSTALLMODE", "amus"),
            pair("SecureCustomProperties", "NEWERFOUND;OLDERFOUND"),
        ],
    )?;
    insert(
        &mut package,
        "Directory",
        vec![
            vec![s("TARGETDIR"), Value::Null, s("SourceDir")],
            vec![s("LocalAppDataFolder"), s("TARGETDIR"), s(".")],
            vec![s("ProgramMenuFolder"), s("TARGETDIR"), s(".")],
            vec![s("AppProgramsDir"), s("LocalAppDataFolder"), s("Programs")],
            vec![s("INSTALLDIR"), s("AppProgramsDir"), s(names.folder)],
        ],
    )?;

    let exe_key = identifier("f_", EXE);
    let mut components = Vec::new();
    let mut file_rows = Vec::new();
    let mut links = Vec::new();
    let mut taken = Vec::new();
    for (index, (name, bytes)) in input.files.iter().enumerate() {
        let file_key = identifier("f_", name);
        let component = identifier("c_", name);
        components.push(vec![
            s(&component),
            s(&braced(&format!("{}component {name}", names.seed))),
            s("INSTALLDIR"),
            Value::Int(256), // 64-bit component
            Value::Null,
            s(&file_key),
        ]);
        links.push(vec![s("Main"), s(&component)]);
        file_rows.push(vec![
            s(&file_key),
            s(&component),
            s(&short_and_long(name, &mut taken)),
            Value::Int(i32::try_from(bytes.len()).context(format!("{name} is too big"))?),
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Int(i32::try_from(index + 1).context("too many files")?),
        ]);
    }
    // One more component for what is not a file: shortcut and registry entries. Its key path is a
    // registry value of the current user, which is what a per-user shortcut needs.
    components.push(vec![
        s("c_shell"),
        s(&braced(&format!("{}component shell", names.seed))),
        s("INSTALLDIR"),
        Value::Int(256 | 4), // 64-bit, registry key path
        Value::Null,
        s("reg_installed"),
    ]);
    links.push(vec![s("Main"), s("c_shell")]);
    insert(&mut package, "Component", components)?;
    insert(&mut package, "File", file_rows)?;
    insert(
        &mut package,
        "Feature",
        vec![vec![
            s("Main"),
            Value::Null,
            s(product),
            Value::Null,
            Value::Int(1),
            Value::Int(1),
            Value::Null,
            Value::Int(0),
        ]],
    )?;
    insert(&mut package, "FeatureComponents", links)?;
    insert(
        &mut package,
        "Media",
        vec![vec![
            Value::Int(1),
            Value::Int(i32::try_from(input.files.len()).context("too many files")?),
            s(product),
            s(&format!("#{CABINET}")),
            Value::Null,
            Value::Null,
        ]],
    )?;

    let exe_path = format!("[#{exe_key}]");
    let command = format!("\"{exe_path}\" \"%1\"");
    let classes = names.classes;
    let registry = |name: &str, path: String, value_name: Option<&str>, value: &str| {
        vec![
            s(name),
            Value::Int(1), // HKEY_CURRENT_USER
            Value::Str(path),
            value_name.map_or(Value::Null, s),
            s(value),
            s("c_shell"),
        ]
    };
    let icon_path = format!("[INSTALLDIR]{FILE_ICON_FILE}");
    insert(
        &mut package,
        "Registry",
        vec![
            registry(
                "reg_installed",
                format!("Software\\{product}"),
                Some("Version"),
                "[ProductVersion]",
            ),
            registry(
                "reg_ext",
                format!("{classes}\\.frato"),
                None,
                "FratoCAD.Document",
            ),
            registry(
                "reg_prog",
                format!("{classes}\\FratoCAD.Document"),
                None,
                language.document,
            ),
            registry(
                "reg_icon",
                format!("{classes}\\FratoCAD.Document\\DefaultIcon"),
                None,
                &icon_path,
            ),
            registry(
                "reg_open",
                format!("{classes}\\FratoCAD.Document\\shell\\open"),
                None,
                language.open_with,
            ),
            registry(
                "reg_command",
                format!("{classes}\\FratoCAD.Document\\shell\\open\\command"),
                None,
                &command,
            ),
            registry(
                "reg_app_name",
                format!("{classes}\\Applications\\{EXE}"),
                Some("FriendlyAppName"),
                product,
            ),
            registry(
                "reg_app_open",
                format!("{classes}\\Applications\\{EXE}\\shell\\open"),
                None,
                language.open_with,
            ),
            registry(
                "reg_app_command",
                format!("{classes}\\Applications\\{EXE}\\shell\\open\\command"),
                None,
                &command,
            ),
        ],
    )?;
    let mut shortcuts = vec![vec![
        s("s_start"),
        s("ProgramMenuFolder"),
        Value::Str(format!("{}CAD|{product}", names.short)),
        s("c_shell"),
        Value::Str(exe_path),
        Value::Null,
        s(language.shortcut),
        Value::Null,
        s(APP_ICON),
        Value::Null,
        Value::Null,
        s("INSTALLDIR"),
    ]];
    // The manual is one file of the program folder; its entry opens it with the browser.
    if input.files.iter().any(|(name, _)| name == language.manual) {
        let (short, shown) = names.manual_entry(language);
        shortcuts.push(vec![
            s("s_manual"),
            s("ProgramMenuFolder"),
            Value::Str(format!("{short}|{shown}")),
            s("c_shell"),
            Value::Str(format!("[#{}]", identifier("f_", language.manual))),
            Value::Null,
            s(&shown),
            Value::Null,
            s(APP_ICON),
            Value::Null,
            Value::Null,
            s("INSTALLDIR"),
        ]);
    }
    insert(&mut package, "Shortcut", shortcuts)?;
    insert(
        &mut package,
        "Icon",
        vec![
            vec![s(APP_ICON), Value::Binary],
            vec![s(FILE_ICON), Value::Binary],
        ],
    )?;
    insert(
        &mut package,
        "Upgrade",
        vec![
            // Every older version is removed first (keeping its feature choice), and so is the same version in the
            // other language: 1 takes over the features, 256 and 512 count the lowest and the highest version in.
            vec![
                s(names.upgrade_code),
                s("0.0.0"),
                s(&version),
                Value::Null,
                Value::Int(512 | 256 | 1),
                Value::Null,
                s("OLDERFOUND"),
            ],
            // A newer one is only detected; the launch condition below stops the install.
            vec![
                s(names.upgrade_code),
                s(&version),
                s("255.255.65535"),
                Value::Null,
                Value::Int(2),
                Value::Null,
                s("NEWERFOUND"),
            ],
        ],
    )?;
    insert(
        &mut package,
        "LaunchCondition",
        vec![
            vec![s("NOT NEWERFOUND"), s(language.newer_found)],
            vec![s("VersionNT >= 603"), s(language.old_windows)],
        ],
    )?;
    let sequence = SEQUENCE
        .iter()
        .map(|(action, number)| vec![s(action), Value::Null, Value::Int(*number)])
        .collect();
    insert(&mut package, "InstallExecuteSequence", sequence)?;
    let admin = ADMIN_SEQUENCE
        .iter()
        .map(|(action, number)| vec![s(action), Value::Null, Value::Int(*number)])
        .collect();
    insert(&mut package, "AdminExecuteSequence", admin)?;

    // Streams: the icons and the cabinet with all files.
    for (name, data) in [(APP_ICON, input.app_icon), (FILE_ICON, input.file_icon)] {
        let mut stream = package
            .write_stream(&format!("Icon.{name}"))
            .context("icon stream")?;
        stream.write_all(data).context("writing an icon")?;
    }
    // Other contents are another product, or Windows would take a package that was built again for the one it has
    // and change nothing. At the same version it then replaces the older build. The same contents keep their codes.
    let mut contents = format!("{product} {version} {:?}", dump(&mut package)?);
    let icons = [input.app_icon, input.file_icon];
    let files = input.files.iter().map(|(_, data)| data.as_slice());
    for data in files.chain(icons) {
        contents.push_str(&guid(data).to_string());
    }
    let product_code = braced(&format!("product {contents}"));
    let row = vec![s("ProductCode"), s(&product_code)];
    insert(&mut package, "Property", vec![row])?;
    let package_code = guid(format!("package {contents}"));
    package.summary_info_mut().set_uuid(package_code);

    let cabinet = cabinet(input.files)?;
    package
        .write_stream(CABINET)
        .context("cabinet stream")?
        .write_all(&cabinet)
        .context("writing the cabinet")?;

    let cursor = package.into_inner().context("finishing the package")?;
    Ok(cursor.into_inner())
}

/// All files in one MSZIP folder, named by their `File` keys, in table order.
fn cabinet(files: &[(String, Vec<u8>)]) -> Res<Vec<u8>> {
    let mut builder = cab::CabinetBuilder::new();
    let folder = builder.add_folder(cab::CompressionType::MsZip);
    for (name, _) in files {
        folder.add_file(identifier("f_", name));
    }
    let mut writer = builder
        .build(Cursor::new(Vec::new()))
        .context("starting the cabinet")?;
    let mut pending = files.iter();
    while let Some(mut target) = writer.next_file().context("next cabinet file")? {
        let (name, data) = pending
            .next()
            .ok_or("cabinet has more files than the list")?;
        target
            .write_all(data)
            .context(format!("compressing {name}"))?;
    }
    Ok(writer
        .finish()
        .context("finishing the cabinet")?
        .into_inner())
}

// ---------------------------------------------------------------------------------------------
// Reading back

/// All rows of all tables, cell by cell as text, keyed by column name.
pub type Dump = BTreeMap<String, Vec<BTreeMap<String, String>>>;

fn text_of(value: &Value) -> String {
    match value {
        Value::Null | Value::Binary => String::new(),
        Value::Int(number) => number.to_string(),
        Value::Str(text) => text.clone(),
    }
}

pub fn dump(package: &mut Pack) -> Res<Dump> {
    let names: Vec<String> = package
        .tables()
        .map(|table| table.name().to_owned())
        .collect();
    let mut tables = Dump::new();
    for name in &names {
        let rows = package
            .select_rows(msi::Select::table(name.as_str()))
            .context(format!("reading {name}"))?;
        let columns: Vec<String> = rows
            .columns()
            .iter()
            .map(|column| column.name().to_owned())
            .collect();
        let mut collected = Vec::new();
        for row in rows {
            let map = columns
                .iter()
                .enumerate()
                .map(|(position, column)| (column.clone(), text_of(&row[position])))
                .collect();
            collected.push(map);
        }
        tables.insert(name.clone(), collected);
    }
    Ok(tables)
}

/// Checks that the tables belong together: every reference leads somewhere, the cabinet holds
/// exactly the files of the `File` table, and version and upgrade code are the expected ones.
/// Returns what is wrong, one line each.
pub fn check(bytes: Vec<u8>, version: &str, names: &Names) -> Res<()> {
    let mut package: Pack = Package::open(Cursor::new(bytes)).context("opening the package")?;
    let tables = dump(&mut package)?;
    if tables
        .values()
        .flatten()
        .flat_map(|row| row.values())
        .any(|value| crate::package::names_private_repository(value.as_bytes()))
    {
        return Err("the installer names the private repository".into());
    }
    if *names != RELEASED {
        check_apart(&tables, names)?;
    }
    let rows = |name: &str| tables.get(name).cloned().unwrap_or_default();
    let cell =
        |row: &BTreeMap<String, String>, column: &str| row.get(column).cloned().unwrap_or_default();
    let column = |table: &str, name: &str| -> Vec<String> {
        rows(table).iter().map(|row| cell(row, name)).collect()
    };
    let mut problems: Vec<String> = Vec::new();
    let mut require = |ok: bool, text: String| {
        if !ok {
            problems.push(text);
        }
    };

    let directories = column("Directory", "Directory");
    let components = column("Component", "Component");
    let files = column("File", "File");
    let registry = column("Registry", "Registry");
    let features = column("Feature", "Feature");
    let icons = column("Icon", "Name");
    let linked = column("FeatureComponents", "Component_");

    for row in rows("Directory") {
        let parent = cell(&row, "Directory_Parent");
        let none = parent.is_empty();
        require(
            none == (cell(&row, "Directory") == "TARGETDIR")
                && (none || directories.contains(&parent)),
            format!("directory {}: parent {parent:?}", cell(&row, "Directory")),
        );
    }
    for row in rows("Component") {
        let name = cell(&row, "Component");
        require(
            directories.contains(&cell(&row, "Directory_")),
            format!("component {name}: unknown directory"),
        );
        let key_path = cell(&row, "KeyPath");
        require(
            files.contains(&key_path) || registry.contains(&key_path),
            format!("component {name}: key path {key_path} is neither a file nor a registry value"),
        );
        require(
            linked.contains(&name),
            format!("component {name} belongs to no feature"),
        );
    }
    let mut sequences = Vec::new();
    for row in rows("File") {
        let component = cell(&row, "Component_");
        require(
            components.contains(&component),
            format!("file {}: unknown component {component}", cell(&row, "File")),
        );
        sequences.push(cell(&row, "Sequence").parse::<i32>().unwrap_or(-1));
    }
    for link in rows("FeatureComponents") {
        require(
            features.contains(&cell(&link, "Feature_"))
                && components.contains(&cell(&link, "Component_")),
            "a FeatureComponents row leads nowhere".to_owned(),
        );
    }
    for row in rows("Registry") {
        require(
            components.contains(&cell(&row, "Component_")),
            format!("registry {}: unknown component", cell(&row, "Registry")),
        );
    }
    for row in rows("Shortcut") {
        let target = cell(&row, "Target");
        let file = target
            .trim_start_matches("[#")
            .trim_end_matches(']')
            .to_owned();
        require(
            files.contains(&file),
            format!(
                "shortcut {}: target {target} is no file",
                cell(&row, "Shortcut")
            ),
        );
        require(
            components.contains(&cell(&row, "Component_")),
            "shortcut: unknown component".to_owned(),
        );
        require(
            directories.contains(&cell(&row, "Directory_")),
            "shortcut: unknown directory".to_owned(),
        );
        require(
            icons.contains(&cell(&row, "Icon_")),
            "shortcut: unknown icon".to_owned(),
        );
    }
    let last = sequences.iter().copied().max().unwrap_or(0);
    sequences.sort_unstable();
    let wanted: Vec<i32> = (1..=i32::try_from(files.len()).unwrap_or(0)).collect();
    require(
        sequences == wanted,
        "file sequences are not 1..n".to_owned(),
    );
    require(
        rows("Media")
            .iter()
            .all(|row| cell(row, "LastSequence") == last.to_string()),
        "Media.LastSequence differs from the last file".to_owned(),
    );
    require(
        rows("Property")
            .iter()
            .any(|row| cell(row, "Property") == "ProductVersion" && cell(row, "Value") == version),
        "ProductVersion is not the package version".to_owned(),
    );
    require(
        rows("Upgrade")
            .iter()
            .all(|row| cell(row, "UpgradeCode") == names.upgrade_code),
        "an Upgrade row has another upgrade code".to_owned(),
    );
    require(
        rows("Upgrade")
            .iter()
            .any(|row| cell(row, "ActionProperty") == "OLDERFOUND")
            && rows("InstallExecuteSequence")
                .iter()
                .any(|row| cell(row, "Action") == "RemoveExistingProducts"),
        "an older version would not be removed on upgrade".to_owned(),
    );
    require(
        rows("Registry")
            .iter()
            .any(|row| cell(row, "Key").ends_with(".frato")),
        "the .frato file type is not registered".to_owned(),
    );

    require(
        rows("Property").iter().any(|row| {
            cell(row, "Property") == "REINSTALLMODE" && cell(row, "Value").contains('a')
        }),
        "an upgrade would leave no program behind".to_owned(),
    );

    // The cabinet holds exactly the keys of the File table.
    let stream = package
        .read_stream(CABINET)
        .context("reading the cabinet stream")?;
    let cabinet = cab::Cabinet::new(stream).context("reading the cabinet")?;
    let mut in_cabinet: Vec<String> = cabinet
        .folder_entries()
        .flat_map(|folder| {
            folder
                .file_entries()
                .map(|file| file.name().to_owned())
                .collect::<Vec<_>>()
        })
        .collect();
    in_cabinet.sort();
    let mut expected = files.clone();
    expected.sort();
    require(
        in_cabinet == expected,
        format!("the cabinet holds {in_cabinet:?} but the File table names {expected:?}"),
    );

    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n  "))
    }
}

/// The tables this tool writes. Others could enter a file type or run a program without a row in `Registry`.
const TABLES: [&str; 14] = [
    "AdminExecuteSequence",
    "Component",
    "Directory",
    "Feature",
    "FeatureComponents",
    "File",
    "Icon",
    "InstallExecuteSequence",
    "LaunchCondition",
    "Media",
    "Property",
    "Registry",
    "Shortcut",
    "Upgrade",
];

/// Checks that a trial package cannot touch a real FratoCAD or the real file type: it runs before the file is
/// written, and nothing with a finding here is ever written.
fn check_apart(tables: &Dump, names: &Names) -> Res<()> {
    let mut problems: Vec<String> = Vec::new();
    let mut own_codes = vec![braced("component shell"), RELEASED.upgrade_code.to_owned()];
    for (table, rows) in tables {
        // The tables of the database itself begin with an underscore.
        if !TABLES.contains(&table.as_str()) && !table.starts_with('_') {
            problems.push(format!("table {table} is not one of ours"));
        }
        for text in rows.iter().flat_map(BTreeMap::values) {
            if text
                .to_ascii_lowercase()
                .replace('/', "\\")
                .contains("software\\classes")
            {
                problems.push(format!("table {table} names the real file types: {text}"));
            }
        }
    }
    let rows = |table: &str| tables.get(table).into_iter().flatten();
    let cell = |row: &BTreeMap<String, String>, column: &str| -> String {
        row.get(column).cloned().unwrap_or_default()
    };
    let mut require = |ok: bool, text: String| {
        if !ok {
            problems.push(text);
        }
    };
    let long = |name: String| -> String { name.rsplit('|').next().unwrap_or_default().to_owned() };

    let place = format!("Software\\{}", names.product);
    for row in rows("Registry") {
        let key = cell(row, "Key");
        // A bracket would be filled in by Windows only when it installs.
        let is_below = key == place || key.starts_with(&format!("{place}\\"));
        require(
            cell(row, "Root") == "1" && is_below && !key.contains('['),
            format!("registry key {key} is not below {place} of the user"),
        );
    }
    for row in rows("Directory") {
        let directory = cell(row, "Directory");
        let name = long(cell(row, "DefaultDir"));
        let fits = match directory.as_str() {
            "TARGETDIR" => name == "SourceDir",
            "LocalAppDataFolder" | "ProgramMenuFolder" => name == ".",
            "AppProgramsDir" => name == "Programs",
            "INSTALLDIR" => name == names.product,
            _ => false,
        };
        require(fits, format!("directory {directory} is {name}"));
    }
    for row in rows("Component") {
        require(
            cell(row, "Directory_") == "INSTALLDIR",
            format!("component {} lies elsewhere", cell(row, "Component")),
        );
    }
    for row in rows("Shortcut") {
        let name = long(cell(row, "Name"));
        require(
            name.starts_with(names.product),
            format!("start menu entry {name} is that of a real FratoCAD"),
        );
    }
    let property = |name: &str| {
        rows("Property")
            .find(|row| cell(row, "Property") == name)
            .map(|row| cell(row, "Value"))
            .unwrap_or_default()
    };
    require(
        property("ProductName") == names.product,
        "the product has the name of a real FratoCAD".to_owned(),
    );
    for row in rows("File") {
        let name = long(cell(row, "FileName"));
        own_codes.push(braced(&format!("component {name}")));
    }
    let codes = rows("Component").map(|row| cell(row, "ComponentId"));
    let codes = codes.chain(rows("Upgrade").map(|row| cell(row, "UpgradeCode")));
    for code in codes.chain([property("ProductCode"), property("UpgradeCode")]) {
        require(
            !code.is_empty() && !own_codes.contains(&code),
            format!("code {code:?} belongs to a real FratoCAD"),
        );
    }
    let known = |action: &str| {
        let mut all = SEQUENCE.iter().chain(&ADMIN_SEQUENCE);
        all.any(|(name, _)| *name == action)
    };
    for row in rows("InstallExecuteSequence").chain(rows("AdminExecuteSequence")) {
        let action = cell(row, "Action");
        require(known(&action), format!("action {action} is not known"));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "this trial package is not apart from a real FratoCAD:\n  {}",
            problems.join("\n  ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files() -> Vec<(String, Vec<u8>)> {
        vec![
            (EXE.to_owned(), vec![0x4d; 5000]),
            ("LICENSE-MIT".to_owned(), b"MIT text".to_vec()),
            ("THIRD-PARTY-NOTICES.txt".to_owned(), b"notices".to_vec()),
            (GERMAN.manual.to_owned(), b"<html></html>".to_vec()),
            (ENGLISH.manual.to_owned(), b"<html></html>".to_vec()),
            (FILE_ICON_FILE.to_owned(), vec![1, 2, 3]),
        ]
    }

    fn input(files: &[(String, Vec<u8>)]) -> Input<'_> {
        Input {
            names: &RELEASED,
            version: "1.2.3",
            files,
            app_icon: &[9; 10],
            file_icon: &[8; 10],
        }
    }

    #[test]
    fn both_languages_give_a_consistent_package_with_one_upgrade_code() {
        let files = files();
        let mut product_codes = Vec::new();
        for (language, name, file) in [
            (&GERMAN, "FratoCAD Handbuch", "Handbuch.html"),
            (&ENGLISH, "FratoCAD Manual", "Manual.html"),
        ] {
            let bytes = build(&input(&files), language).expect("package builds");
            check(bytes.clone(), "1.2.3", &RELEASED)
                .unwrap_or_else(|problems| panic!("{problems}"));
            let mut package: Pack = Package::open(Cursor::new(bytes)).expect("opens");
            let tables = dump(&mut package).expect("reads back");
            for link in ["ARPHELPLINK", "ARPURLINFOABOUT"] {
                assert!(tables["Property"].iter().any(|row| row["Property"] == link
                    && row["Value"] == "https://github.com/FratoCAD/FratoCAD"));
            }
            let code = tables["Property"]
                .iter()
                .find(|row| row["Property"] == "ProductCode")
                .map(|row| row["Value"].clone());
            product_codes.push(code);
            // The start menu opens the manual of the language: the file behind the entry's target.
            let entry = tables["Shortcut"]
                .iter()
                .find(|row| row["Shortcut"] == "s_manual")
                .expect("an entry for the manual");
            assert!(entry["Name"].ends_with(&format!("|{name}")), "{entry:?}");
            let opened = tables["File"]
                .iter()
                .find(|row| entry["Target"] == format!("[#{}]", row["File"]))
                .expect("the entry opens a file");
            assert!(opened["FileName"].ends_with(file), "{opened:?}");
        }
        // The two languages are two products with the same upgrade code (checked above).
        assert_ne!(product_codes.first(), product_codes.get(1));
    }

    #[test]
    fn the_check_refuses_a_private_link_outside_the_help_properties_too() {
        let bytes = build(&input(&files()), &ENGLISH).unwrap();
        let mut package: Pack = Package::open(Cursor::new(bytes)).unwrap();
        let query = msi::Update::table("Property")
            .set(
                "Value",
                Value::Str(concat!("https://github.com/oh", "tor", "ben/FratoCAD").into()),
            )
            .with(msi::Expr::col("Property").eq(msi::Expr::string("Manufacturer")));
        package.update_rows(query).unwrap();
        let broken = package.into_inner().unwrap().into_inner();
        assert!(
            check(broken, "1.2.3", &RELEASED)
                .unwrap_err()
                .contains("private repository")
        );
    }

    #[test]
    fn the_check_notices_a_broken_reference() {
        // Break the package on purpose: a File row whose component does not exist.
        let files = files();
        let bytes = build(&input(&files), &ENGLISH).expect("package builds");
        let mut package: Pack = Package::open(Cursor::new(bytes)).expect("opens");
        let query = msi::Update::table("File")
            .set("Component_", Value::Str("nowhere".into()))
            .with(msi::Expr::col("File").eq(msi::Expr::string("f_fratocad_exe")));
        package.update_rows(query).expect("update works");
        let broken = package.into_inner().expect("flushes").into_inner();
        let problems = check(broken, "1.2.3", &RELEASED).expect_err("must be noticed");
        assert!(problems.contains("unknown component nowhere"), "{problems}");
    }

    fn tables(bytes: Vec<u8>) -> Dump {
        let mut package: Pack = Package::open(Cursor::new(bytes)).expect("opens");
        dump(&mut package).expect("reads back")
    }

    /// Every cell as `table/row/column`, the row by its name. The two rows of `Upgrade` differ by their property.
    fn cells(tables: &Dump) -> BTreeMap<String, String> {
        let mut cells = BTreeMap::new();
        for (table, rows) in tables {
            for (index, row) in rows.iter().enumerate() {
                let name = row.get(table).or_else(|| row.get("ActionProperty"));
                let name = name.cloned().unwrap_or_else(|| index.to_string());
                for (column, value) in row {
                    cells.insert(format!("{table}/{name}/{column}"), value.clone());
                }
            }
        }
        cells
    }

    #[test]
    fn other_contents_are_another_product_and_the_same_ones_are_not() {
        let codes = |files: &[(String, Vec<u8>)], app_icon: &[u8]| {
            let input = Input {
                app_icon,
                ..input(files)
            };
            let bytes = build(&input, &GERMAN).expect("package builds");
            let package = Package::open(Cursor::new(bytes.clone())).expect("opens");
            let code = package.summary_info().uuid().expect("a package code");
            let product = cells(&tables(bytes))["Property/ProductCode/Value"].clone();
            (code, product)
        };
        let first = codes(&files(), &[9; 10]);
        assert_eq!(first, codes(&files(), &[9; 10]));
        // One byte of the program, in the middle and with the same length; then only a picture.
        let mut mended = files();
        mended[0].1[2500] = 0;
        for other in [codes(&mended, &[9; 10]), codes(&files(), &[7; 10])] {
            assert_ne!(first.0, other.0);
            assert_ne!(first.1, other.1);
        }
    }

    #[test]
    fn a_trial_package_differs_from_a_released_one_only_in_its_names() {
        let files = files();
        let trial = Input {
            names: &TRIAL,
            ..input(&files)
        };
        for (language, manual, manual_name) in [
            (&GERMAN, "FratoCAD-Probe Handbuch", "PROBEHB"),
            (&ENGLISH, "FratoCAD-Probe Manual", "PROBEMAN"),
        ] {
            let released = build(&input(&files), language).expect("released");
            let trial = build(&trial, language).expect("trial");
            check(trial.clone(), "1.2.3", &TRIAL).unwrap_or_else(|problems| panic!("{problems}"));
            let (released, trial) = (cells(&tables(released)), cells(&tables(trial)));
            assert!(released.keys().eq(trial.keys()));
            let mut changed: BTreeMap<&str, &str> = released
                .iter()
                .filter(|(cell, value)| trial[*cell] != **value)
                .map(|(cell, _)| (cell.as_str(), trial[cell].as_str()))
                .collect();
            // The codes: other ones, but which does not matter. One component a file and one for the rest.
            changed
                .remove("Property/ProductCode/Value")
                .expect("a product of its own");
            let count = changed.len();
            changed.retain(|cell, _| !cell.ends_with("/ComponentId"));
            assert_eq!(count - changed.len(), files.len() + 1);
            let manual_entry = format!("{manual_name}|{manual}");
            let code = "{B7D1F0C4-52E9-4A6D-8C33-91E4A07F6D25}";
            let classes = "Software\\FratoCAD-Probe\\Classes";
            let document = format!("{classes}\\FratoCAD.Document");
            let program = format!("{classes}\\Applications\\fratocad.exe");
            let keys = [
                ("reg_installed", "Software\\FratoCAD-Probe".to_owned()),
                ("reg_ext", format!("{classes}\\.frato")),
                ("reg_prog", document.clone()),
                ("reg_icon", format!("{document}\\DefaultIcon")),
                ("reg_open", format!("{document}\\shell\\open")),
                ("reg_command", format!("{document}\\shell\\open\\command")),
                ("reg_app_name", program.clone()),
                ("reg_app_open", format!("{program}\\shell\\open")),
                (
                    "reg_app_command",
                    format!("{program}\\shell\\open\\command"),
                ),
            ]
            .map(|(row, key)| (format!("Registry/{row}/Key"), key));
            let mut expected: BTreeMap<&str, &str> = BTreeMap::from([
                ("Property/ProductName/Value", "FratoCAD-Probe"),
                ("Property/UpgradeCode/Value", code),
                ("Upgrade/OLDERFOUND/UpgradeCode", code),
                ("Upgrade/NEWERFOUND/UpgradeCode", code),
                ("Directory/INSTALLDIR/DefaultDir", "FRATOPRB|FratoCAD-Probe"),
                ("Feature/Main/Title", "FratoCAD-Probe"),
                ("Media/0/DiskPrompt", "FratoCAD-Probe"),
                ("Registry/reg_app_name/Value", "FratoCAD-Probe"),
                ("Shortcut/s_start/Name", "PROBECAD|FratoCAD-Probe"),
                ("Shortcut/s_manual/Name", &manual_entry),
                ("Shortcut/s_manual/Description", manual),
            ]);
            expected.extend(keys.iter().map(|(cell, key)| (cell.as_str(), key.as_str())));
            assert_eq!(changed, expected);
        }
    }

    #[test]
    fn a_trial_package_that_reaches_for_the_real_file_type_is_refused() {
        let files = files();
        let trial = Input {
            names: &TRIAL,
            ..input(&files)
        };
        let released = build(&input(&files), &GERMAN).expect("released");
        let problems = check(released, "1.2.3", &TRIAL).expect_err("a released one is no trial");
        for part in [
            "real file types",
            "directory INSTALLDIR",
            "start menu",
            "code ",
        ] {
            assert!(problems.contains(part), "{part}: {problems}");
        }
        for key in [
            "SOFTWARE\\CLASSES\\.frato",
            "Software\\[X]\\.frato",
            "Software\\FratoCAD-Probe2",
            "Software\\FratoCAD",
        ] {
            let bytes = build(&trial, &GERMAN).expect("trial");
            let mut package: Pack = Package::open(Cursor::new(bytes)).expect("opens");
            let query = msi::Update::table("Registry")
                .set("Key", Value::Str(key.into()))
                .with(msi::Expr::col("Registry").eq(msi::Expr::string("reg_open")));
            package.update_rows(query).expect("update works");
            let bytes = package.into_inner().expect("flushes").into_inner();
            let problems = check(bytes, "1.2.3", &TRIAL).expect_err(key);
            assert!(problems.contains(key), "{key}: {problems}");
        }
    }

    #[test]
    fn short_names_are_unique_and_versions_are_limited() {
        // 8.3 names stay as they are; others become HEAD~N.EXT, the head shortened to fit.
        let names = [
            "fratocad.exe",
            "LICENSE-MIT",
            "LICENSE-APACHE",
            "THIRD-PARTY-NOTICES.txt",
            "README.txt",
            "frato-file.ico",
        ];
        let mut taken = Vec::new();
        let given: Vec<String> = names
            .iter()
            .map(|name| short_and_long(name, &mut taken))
            .collect();
        assert_eq!(
            given,
            [
                "fratocad.exe",
                "LICENS~1|LICENSE-MIT",
                "LICENS~2|LICENSE-APACHE",
                "THIRD-~1.TXT|THIRD-PARTY-NOTICES.txt",
                "README.txt",
                "FRATO-~1.ICO|frato-file.ico"
            ]
        );
        for (version, fits) in [
            ("0.0.1", true),
            ("255.255.65535", true),
            ("256.0.0", false),
            ("1.0", false),
            ("1.0.0-beta", false),
        ] {
            assert_eq!(product_version(version).is_ok(), fits, "{version}");
        }
    }
}
