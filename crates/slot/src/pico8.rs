//! PICO-8 runs as Lexaloffle's own program, not as a core inside slot.
//!
//! slot cannot bundle PICO-8: it is paid software. The owner copies the
//! Raspberry Pi build they bought into `BIOS/PICO-8` (either the unzipped
//! `pico-8` folder or the zip itself). A cart on the PICO-8 shelf, or the
//! Splore card, is launched by handing the device over: slot writes what to
//! play to `$SLOT_RUN/slot.next`, saves and exits, and `launch_frontend.sh`
//! runs `slot --pico8`. That runs PICO-8, watches the buttons PICO-8 does not
//! use (MENU leaves, POWER sleeps), and when PICO-8 quits the launcher starts
//! slot again on the same shelf.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use slot_input::Btn;

use crate::input::evdev::Keymap;

/// Where the owner puts their copy of PICO-8, under the card's `BIOS`.
pub const INSTALL_DIR: &str = "PICO-8";
/// The folder carts go in, and the shelf's name in `Games`, `Labels`, `Saves`.
pub const PLATFORM_DIR: &str = "PICO8";
/// What slot leaves in `$SLOT_RUN` for the launcher to hand to `slot --pico8`.
pub const NEXT_FILE: &str = "slot.next";
/// The stem of the card on the PICO-8 shelf that opens Splore.
pub const SPLORE: &str = "Splore";

/// Binaries from the Raspberry Pi zip, most likely to work on BaseOS first.
/// `pico8_dyn` is 32-bit ARM and links SDL2 dynamically: BaseOS ships the
/// stock 32-bit Mali SDL2 in `/usr/lib32` for exactly this kind of program.
/// `pico8` links its own SDL2 statically and `pico8_64` needs an AArch64
/// SDL2, which BaseOS does not ship, so either only runs with libraries the
/// owner adds to `BIOS/PICO-8/lib`.
pub const BINARIES: [(&str, Arch); 3] = [
    ("pico8_dyn", Arch::Armhf),
    ("pico8", Arch::Armhf),
    ("pico8_64", Arch::Aarch64),
];

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Arch {
    Armhf,
    Aarch64,
}

impl Arch {
    pub fn loader(self) -> &'static str {
        match self {
            Arch::Armhf => "/lib/ld-linux-armhf.so.3",
            Arch::Aarch64 => "/lib/ld-linux-aarch64.so.1",
        }
    }

    pub fn library_path(self) -> &'static [&'static str] {
        match self {
            Arch::Armhf => &["/usr/lib32", "/usr/lib/arm-linux-gnueabihf"],
            Arch::Aarch64 => &["/usr/lib", "/usr/lib/aarch64-linux-gnu"],
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Launch {
    Cart(PathBuf),
    Splore,
}

impl Launch {
    pub fn encode(&self) -> String {
        match self {
            Launch::Cart(path) => format!("pico8\ncart\n{}\n", path.display()),
            Launch::Splore => "pico8\nsplore\n".to_string(),
        }
    }

    pub fn decode(text: &str) -> Option<Launch> {
        let mut lines = text.lines();
        if lines.next()? != "pico8" {
            return None;
        }
        match lines.next()? {
            "splore" => Some(Launch::Splore),
            "cart" => {
                let path = lines.next().filter(|p| !p.is_empty())?;
                Some(Launch::Cart(PathBuf::from(path)))
            }
            _ => None,
        }
    }

    pub fn args(&self) -> Vec<String> {
        match self {
            Launch::Cart(path) => vec!["-run".into(), path.display().to_string()],
            Launch::Splore => vec!["-splore".into()],
        }
    }
}

/// The Splore card: a real cart, so it can be favourited, labelled and
/// deleted like any other. Playing it opens Splore instead of the cart.
pub const SPLORE_CART: &[u8] = include_bytes!("../assets/Splore.p8");
const SPLORE_FILE: &str = "Splore.p8";
/// Set once the Splore card is first put on the shelf, so a deleted one stays
/// deleted.
const SPLORE_STOCKED: &str = "Config/pico8_splore_stocked";

pub fn is_splore(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(SPLORE_FILE))
}

/// What playing a cart on the PICO-8 shelf runs.
pub fn launch_for(rom: &Path) -> Launch {
    match is_splore(rom) {
        true => Launch::Splore,
        false => Launch::Cart(rom.to_path_buf()),
    }
}

/// Run on every boot: puts the Splore card on the shelf the first time
/// PICO-8 is installed, and draws labels for carts that have none.
pub fn stock_shelf(root: &Path) {
    let stocked = root.join(SPLORE_STOCKED);
    if !stocked.exists() && installed(root) {
        let cart = carts_dir(root).join(SPLORE_FILE);
        let _ = std::fs::create_dir_all(carts_dir(root));
        match cart.exists() || slot_store::atomic_write(&cart, SPLORE_CART).is_ok() {
            true => {
                let _ = std::fs::create_dir_all(root.join("Config"));
                let _ = std::fs::write(&stocked, b"");
            }
            false => eprintln!("slot: pico8: could not write {}", cart.display()),
        }
    }
    shelve_new_favourites(root, |_| Fetched::Offline);
    write_labels(root);
}

/// The core a cart plays on: the one chosen for it, except that a cart set to
/// the owner's PICO-8 plays on fake-08 while there is no PICO-8 on the card.
pub fn usable(root: &Path, core: slot_store::Core) -> slot_store::Core {
    match core == slot_store::Core::Pico8 && !installed(root) {
        true => slot_store::Core::Fake08,
        false => core,
    }
}

/// The shelf as it can be played: without PICO-8 on the card the Splore card
/// is left off, though its file stays, so it is back once PICO-8 is.
pub fn playable(root: &Path, mut carts: Vec<slot_store::Cart>) -> Vec<slot_store::Cart> {
    if carts.iter().any(|c| is_splore(&c.rom)) && !installed(root) {
        carts.retain(|c| !is_splore(&c.rom));
    }
    carts
}

/// Where PICO-8 lists the carts favourited in Splore, in its home.
const FAVOURITES: &str = "favourites.txt";
/// The favourites slot has put on the shelf, one a line, so each goes on
/// once, one taken off the shelf stays off, and slot takes off only what it
/// put there.
const SHELVED: &str = "Config/pico8_favourites.txt";

/// A cart favourited in Splore.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Favourite {
    /// The BBS cart id with its revision, as in `celeste_classic-2` or `15133`.
    pub id: String,
    pub title: String,
}

/// Reads PICO-8's `favourites.txt`: one cart a line, fields between `|`, the
/// cart id second and its title seventh. A cart PICO-8 took for a local one
/// has no id, only its path in `bbs`, which names it just as well.
pub fn parse_favourites(text: &str) -> Vec<Favourite> {
    let mut out: Vec<Favourite> = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('|').map(str::trim).collect();
        if fields.len() < 7 {
            continue;
        }
        let id = match fields[1] {
            "" => Path::new(fields[5])
                .starts_with("bbs")
                .then(|| cart_stem(Path::new(fields[5])))
                .flatten()
                .unwrap_or_default(),
            id => id.to_string(),
        };
        if !is_bbs_id(&id) || out.iter().any(|f| f.id == id) {
            continue;
        }
        let title = match fields[6] {
            "" => id.clone(),
            t => t.to_string(),
        };
        out.push(Favourite { id, title });
    }
    out
}

/// BBS ids are letters, digits, `_` and `-`: nothing that reaches outside a
/// folder or a URL path.
fn is_bbs_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Splore's own copy of a cart it has run: `bbs/carts/<id>.p8.png`, or, for
/// carts with a number for an id, `bbs/<n>/<id>.p8.png`.
pub fn bbs_cart(home: &Path, id: &str) -> Option<PathBuf> {
    let name = format!("{id}.p8.png");
    let bbs = home.join("bbs");
    let mut dirs = vec![bbs.join("carts")];
    if let Ok(entries) = std::fs::read_dir(&bbs) {
        let mut more: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir() && !p.ends_with("carts"))
            .collect();
        more.sort();
        dirs.extend(more);
    }
    dirs.into_iter().map(|d| d.join(&name)).find(|p| p.is_file())
}

/// Where the BBS keeps a cart: under the first character of a numbered id,
/// the first two of any other.
pub fn bbs_url(id: &str) -> Option<String> {
    if !is_bbs_id(id) || id.len() < 2 {
        return None;
    }
    let numbered = id.as_bytes()[..2].iter().all(u8::is_ascii_digit);
    let folder = &id[..if numbered { 1 } else { 2 }];
    Some(format!(
        "https://www.lexaloffle.com/bbs/cposts/{folder}/{id}.p8.png"
    ))
}

/// What became of asking the BBS for a cart, or for what it knows of one.
pub enum Fetched {
    /// The answer: the cart, or the BBS's lines about it.
    Cart(Vec<u8>),
    /// The BBS answered, without the cart.
    Missing,
    /// No answer: asking for more now would only wait as long again.
    Offline,
}

/// The name a favourite gets on the shelf: its title in capitals where words
/// start, as Splore shows it, without what a FAT card cannot name a file.
pub fn shelf_name(title: &str, id: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in title.chars() {
        if c.is_control() || "<>:\"/\\|?*".contains(c) {
            continue;
        }
        match start {
            true => out.extend(c.to_uppercase()),
            false => out.push(c),
        }
        start = c.is_whitespace();
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    let mut name: String = words.join(" ");
    if name.chars().count() > 60 {
        name = name.chars().take(60).collect::<String>().trim_end().to_string();
    }
    let name = name.trim_end_matches(['.', ' ']).to_string();
    match name.is_empty() || name.starts_with('.') || is_splore(Path::new(&format!("{name}.p8"))) {
        true => id.to_string(),
        false => name,
    }
}

/// A favourite slot put on the shelf, as a line of `SHELVED`: its BBS id, a
/// tab and the file slot wrote for it, and a tab and `missed` once a list of
/// favourites came without it. An empty file is a favourite the owner had on
/// the shelf already: slot wrote nothing for it, so takes nothing off. Lines
/// from before slot kept the file are the id alone.
struct Shelved {
    id: String,
    ours: Ours,
    /// The last whole list of favourites Splore left was without it.
    missed: bool,
}

/// What of a shelved favourite is slot's own, to take off again.
#[derive(Clone, PartialEq, Eq)]
enum Ours {
    /// The cart slot wrote, by its name in the carts folder.
    File(String),
    /// Nothing: the cart was on the shelf before slot shelved it.
    Nothing,
    /// Not yet known: shelved before slot kept the file.
    Unknown,
}

/// Marks a line of `SHELVED` whose favourite the last list was without.
const MISSED: &str = "missed";

fn read_shelved(record: &Path) -> Vec<Shelved> {
    std::fs::read_to_string(record)
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut fields = l.split('\t').map(str::trim);
            let id = fields.next().unwrap_or_default().to_string();
            let ours = match fields.next() {
                None => Ours::Unknown,
                Some("") => Ours::Nothing,
                Some(file) => Ours::File(file.to_string()),
            };
            Shelved {
                id,
                ours,
                missed: fields.any(|f| f == MISSED),
            }
        })
        .collect()
}

fn write_shelved(root: &Path, record: &Path, shelved: &[Shelved]) {
    let text: String = shelved
        .iter()
        .map(|s| {
            let file = match &s.ours {
                Ours::Unknown if !s.missed => None,
                Ours::File(file) => Some(file.as_str()),
                _ => Some(""),
            };
            let mut line = s.id.clone();
            if let Some(file) = file {
                line = format!("{line}\t{file}");
            }
            if s.missed {
                line = format!("{line}\t{MISSED}");
            }
            line + "\n"
        })
        .collect();
    let _ = std::fs::create_dir_all(root.join("Config"));
    if let Err(e) = slot_store::atomic_write(record, text.as_bytes()) {
        eprintln!("slot: pico8: {}: {e}", record.display());
    }
}

/// The files a favourite may go on the shelf as, in the order slot tries
/// them: its name, then its name with its id when that one is taken.
fn shelf_files(fav: &Favourite) -> [String; 2] {
    let name = shelf_name(&fav.title, &fav.id);
    [
        format!("{name}.p8.png"),
        format!("{name} ({}).p8.png", fav.id),
    ]
}

/// What a favourite shelved before slot kept its file became: the cart under
/// one of the names slot gives a favourite that is Splore's copy byte for
/// byte. A copy under any other name is the owner's, and stays.
fn shelved_before(root: &Path, home: &Path, fav: &Favourite) -> Ours {
    let Some(bytes) = bbs_cart(home, &fav.id).and_then(|p| std::fs::read(p).ok()) else {
        return Ours::Nothing;
    };
    let dir = carts_dir(root);
    shelf_files(fav)
        .into_iter()
        .find(|n| std::fs::read(dir.join(n)).is_ok_and(|b| b == bytes))
        .map_or(Ours::Nothing, Ours::File)
}

/// The cart slot wrote for a favourite, if it is still on the shelf.
fn shelved_cart(root: &Path, shelved: &Shelved) -> Option<PathBuf> {
    let Ours::File(file) = &shelved.ours else {
        return None;
    };
    // Only a plain name in the carts folder: the record is a file on the card.
    let plain = Path::new(file).file_name().is_some_and(|n| n == file.as_str());
    let cart = carts_dir(root).join(file);
    (plain && cart.is_file() && !is_splore(&cart)).then_some(cart)
}

/// Takes a favourite that is no longer one off the shelf: its cart, its label
/// and the core picked for it. Its saves stay, for if it comes back.
fn take_off_shelf(root: &Path, shelved: &Shelved) {
    let Some(cart) = shelved_cart(root, shelved) else {
        return;
    };
    if let Err(e) = std::fs::remove_file(&cart) {
        eprintln!("slot: pico8: {}: {e}", cart.display());
        return;
    }
    eprintln!(
        "slot: pico8: {} is no longer a favourite, took {} off the shelf",
        shelved.id,
        cart.display()
    );
    let Some(stem) = cart_stem(&cart) else {
        return;
    };
    let label = root
        .join("Labels")
        .join(PLATFORM_DIR)
        .join(format!("{stem}.png"));
    let _ = std::fs::remove_file(label);
    if let Err(e) = slot_store::clear_selected_core(root, slot_store::Platform::Pico8, &stem) {
        eprintln!("slot: pico8: could not forget {stem}'s core: {e}");
    }
}

/// Whether `text` reads as a list of favourites PICO-8 finished writing: at
/// least one favourite in it, and its last line with all its fields. A write
/// cut short, by PICO-8 being killed or the power going, leaves the file
/// empty or its last line short. One cut between two lines looks whole,
/// which is why a favourite comes off only once two lists in a row are
/// without it.
fn whole_list(text: &str, favourites: &[Favourite]) -> bool {
    !favourites.is_empty()
        && text
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .is_some_and(|l| l.split('|').count() >= 7)
}

/// Keeps the PICO-8 shelf in step with Splore's favourites, once Splore has
/// quit. Every cart favourited there goes on, once each, as a `.p8.png`
/// under its title: the cart is Splore's own copy when it has one, or
/// whatever `fetch` gets from the BBS. A favourite the owner has on the
/// shelf already, byte for byte, stays theirs: slot writes nothing for it,
/// and so takes nothing off for it. One slot put on comes off again once
/// the owner has unfavourited it: when the lists two Splores in a row left
/// are both whole and both without it, so that a list cut short never
/// empties the shelf. A cart taken off the shelf by hand stays off while it
/// is still a favourite. Returns how many went on; their labels are drawn
/// with the others' at the next boot.
pub fn shelve_favourites(root: &Path, fetch: impl FnMut(&str) -> Fetched) -> usize {
    shelve(root, true, fetch)
}

/// As `shelve_favourites`, without counting the list towards taking a cart
/// off: for the list read at boot, which no Splore has written since it was
/// last read, or one PICO-8 was killed while it may have been writing.
pub fn shelve_new_favourites(root: &Path, fetch: impl FnMut(&str) -> Fetched) -> usize {
    shelve(root, false, fetch)
}

fn shelve(root: &Path, counts: bool, mut fetch: impl FnMut(&str) -> Fetched) -> usize {
    let home = home_dir(root);
    let Ok(text) = std::fs::read_to_string(home.join(FAVOURITES)) else {
        return 0;
    };
    let favourites = parse_favourites(&text);
    let record = root.join(SHELVED);
    let mut shelved = read_shelved(&record);
    let whole = counts && whole_list(&text, &favourites);
    let mut changed = false;
    shelved.retain_mut(|s| {
        let listed = favourites.iter().find(|f| f.id == s.id);
        if let (Some(fav), Ours::Unknown) = (listed, &s.ours) {
            s.ours = shelved_before(root, &home, fav);
            changed = true;
        }
        match (listed, whole, s.missed) {
            (Some(_), _, missed) => {
                s.missed = false;
                changed |= missed;
                true
            }
            // A list slot cannot trust says nothing of what is gone.
            (None, false, _) => true,
            (None, true, false) => {
                s.missed = true;
                if s.ours == Ours::Unknown {
                    s.ours = Ours::Nothing;
                }
                changed = true;
                true
            }
            (None, true, true) => {
                take_off_shelf(root, s);
                changed = true;
                false
            }
        }
    });
    if changed {
        write_shelved(root, &record, &shelved);
    }
    let mut offline = false;
    let mut added = 0;
    for fav in favourites {
        if shelved.iter().any(|s| s.id == fav.id) {
            continue;
        }
        let bytes = match bbs_cart(&home, &fav.id).and_then(|p| std::fs::read(p).ok()) {
            Some(bytes) => bytes,
            None if offline => continue,
            None => match fetch(&fav.id) {
                Fetched::Cart(bytes) => bytes,
                Fetched::Missing => {
                    eprintln!("slot: pico8: {} is not on the BBS", fav.id);
                    continue;
                }
                Fetched::Offline => {
                    offline = true;
                    continue;
                }
            },
        };
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            eprintln!("slot: pico8: {} is not a cart", fav.id);
            continue;
        }
        let dir = carts_dir(root);
        let found = shelf_files(&fav).into_iter().find_map(|name| {
            let cart = dir.join(&name);
            match std::fs::read(&cart) {
                Ok(b) if b == bytes => Some((cart, None)),
                Ok(_) => None,
                Err(_) if cart.exists() => None,
                Err(_) => Some((cart, Some(name))),
            }
        });
        let ours = match found {
            None => {
                eprintln!("slot: pico8: no free name for {}", fav.id);
                continue;
            }
            // The owner put this very cart there: it stays theirs.
            Some((cart, None)) => {
                eprintln!(
                    "slot: pico8: favourite {} is on the shelf already as {}",
                    fav.id,
                    cart.display()
                );
                Ours::Nothing
            }
            Some((cart, Some(name))) => {
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = slot_store::atomic_write(&cart, &bytes) {
                    eprintln!("slot: pico8: {}: {e}", cart.display());
                    continue;
                }
                eprintln!(
                    "slot: pico8: favourite {} on the shelf as {}",
                    fav.id,
                    cart.display()
                );
                added += 1;
                Ours::File(name)
            }
        };
        shelved.push(Shelved {
            id: fav.id,
            ours,
            missed: false,
        });
        write_shelved(root, &record, &shelved);
    }
    added
}

/// Asks the BBS for a cart, waiting at most `within` for all of it.
pub fn fetch_bbs(agent: &ureq::Agent, id: &str, within: std::time::Duration) -> Fetched {
    let Some(url) = bbs_url(id) else {
        return Fetched::Missing;
    };
    fetch_url(agent, &url, BBS_CART_LIMIT, within)
}

/// Asks the BBS which cart a name stands for now, as PICO-8 does for
/// `load("#name")`: its answer has the cart's id, revision and all, on a
/// `lid:` line.
pub fn fetch_bbs_info(agent: &ureq::Agent, name: &str, within: std::time::Duration) -> Fetched {
    if !is_bbs_id(name) {
        return Fetched::Missing;
    }
    let url = format!("https://www.lexaloffle.com/bbs/cpost_lister3.php?nfo=1&lid={name}");
    fetch_url(agent, &url, BBS_INFO_LIMIT, within)
}

/// The BBS's answer about a cart is a few short lines.
const BBS_INFO_LIMIT: u64 = 4 << 10;

/// What an HTTP error status means for the cart asked for: gone for good, or
/// a BBS that is not answering just now.
pub fn status_fetched(code: u16) -> Fetched {
    match code {
        408 | 429 | 500.. => Fetched::Offline,
        _ => Fetched::Missing,
    }
}

/// Where slot keeps the names the BBS said it does not have, so they are not
/// asked for again every time Splore closes.
const NOT_ON_BBS: &str = "Config/pico8_not_on_bbs.txt";
/// How many such names slot keeps, the latest.
const NOT_ON_BBS_MAX: usize = 256;

/// Limits what slot asks the BBS for after Splore, while the owner waits for
/// the shelf: nothing once `total` has passed, and nothing the BBS has said,
/// this time or before, that it does not have. What is left goes on the
/// next time Splore closes.
pub struct BbsBudget {
    until: std::time::Instant,
    record: PathBuf,
    missing: std::cell::RefCell<Vec<String>>,
    changed: std::cell::Cell<bool>,
    spent: std::cell::Cell<bool>,
}

impl BbsBudget {
    pub fn new(root: &Path, total: std::time::Duration) -> BbsBudget {
        let record = root.join(NOT_ON_BBS);
        let missing = std::fs::read_to_string(&record)
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|l| is_bbs_id(l))
            .map(str::to_string)
            .collect();
        BbsBudget {
            until: std::time::Instant::now() + total,
            record,
            missing: std::cell::RefCell::new(missing),
            changed: std::cell::Cell::new(false),
            // With no time at all there is nothing to say about running out.
            spent: std::cell::Cell::new(total.is_zero()),
        }
    }

    /// Asks `fetch` about `name`, giving it the time left, unless the BBS
    /// is known not to have it or the time is up.
    pub fn ask(&self, name: &str, fetch: impl FnOnce(std::time::Duration) -> Fetched) -> Fetched {
        if self.missing.borrow().iter().any(|m| m == name) {
            return Fetched::Missing;
        }
        let left = self.until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            if !self.spent.replace(true) {
                eprintln!("slot: pico8: out of time for the BBS, the rest next time");
            }
            return Fetched::Offline;
        }
        let fetched = fetch(left);
        if let Fetched::Missing = fetched {
            let mut missing = self.missing.borrow_mut();
            missing.push(name.to_string());
            let over = missing.len().saturating_sub(NOT_ON_BBS_MAX);
            missing.drain(..over);
            self.changed.set(true);
        }
        fetched
    }

    /// Keeps the names the BBS does not have for the next time.
    pub fn save(&self) {
        if !self.changed.get() {
            return;
        }
        let text: String = self.missing.borrow().iter().map(|m| format!("{m}\n")).collect();
        if let Some(dir) = self.record.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = slot_store::atomic_write(&self.record, text.as_bytes()) {
            eprintln!("slot: pico8: {}: {e}", self.record.display());
        }
    }
}

fn fetch_url(agent: &ureq::Agent, url: &str, limit: u64, within: std::time::Duration) -> Fetched {
    // Over HTTPS all the way: a redirect to plain HTTP is not followed.
    let request = agent
        .get(url)
        .config()
        .https_only(true)
        .timeout_global(Some(within))
        .build();
    let response = match request.call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(code)) => {
            eprintln!("slot: pico8: {url}: {code}");
            return status_fetched(code);
        }
        Err(ureq::Error::RequireHttpsOnly(to)) => {
            eprintln!("slot: pico8: {url}: sent on to {to}, not followed");
            return Fetched::Missing;
        }
        Err(e) => {
            eprintln!("slot: pico8: {url}: {e}");
            return Fetched::Offline;
        }
    };
    match response
        .into_body()
        .into_with_config()
        .limit(limit)
        .read_to_vec()
    {
        Ok(bytes) => Fetched::Cart(bytes),
        // An answer too big to be the cart is this cart's trouble, not the
        // network's: the next may come.
        Err(e @ ureq::Error::BodyExceedsLimit(_)) => {
            eprintln!("slot: pico8: {url}: {e}");
            Fetched::Missing
        }
        Err(e) => {
            eprintln!("slot: pico8: {url}: {e}");
            Fetched::Offline
        }
    }
}

/// A `.p8.png` is 160x205 pixels; nothing honest is near this size.
const BBS_CART_LIMIT: u64 = 1 << 20;

/// PICO-8 for Linux has no network code of its own: Splore runs
/// `wget "<url>" -q -O "<file>"` through the shell, and BaseOS has no `wget`
/// that reaches the BBS. slot answers as that `wget` instead, with its own
/// HTTPS and certificates: a script by that name, first on PICO-8's `PATH`,
/// runs `slot --wget`.
pub const WGET_DIR: &str = "pico8-bin";

/// One download as Splore asks `wget` for it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Wget {
    pub url: String,
    /// Where the body goes; `-` is standard output.
    pub out: Option<PathBuf>,
    /// The body to POST, from a file.
    pub post: Option<PathBuf>,
}

impl Wget {
    /// Reads the `wget` arguments PICO-8 passes, and the few like them.
    pub fn parse(args: &[String]) -> Option<Wget> {
        let mut url = None;
        let mut out = None;
        let mut post = None;
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "-q" | "--quiet" | "-nv" | "--no-check-certificate" => {}
                "-O" | "--output-document" => out = Some(PathBuf::from(it.next()?)),
                "--post-file" => post = Some(PathBuf::from(it.next()?)),
                a if a.starts_with("--output-document=") => {
                    out = Some(PathBuf::from(&a["--output-document=".len()..]))
                }
                a if a.starts_with("--post-file=") => {
                    post = Some(PathBuf::from(&a["--post-file=".len()..]))
                }
                a if a.starts_with("-O") && a.len() > 2 => out = Some(PathBuf::from(&a[2..])),
                a if a.starts_with("http://") || a.starts_with("https://") => {
                    url = Some(a.to_string())
                }
                a => eprintln!("slot: wget: ignoring {a}"),
            }
        }
        Some(Wget {
            url: url?,
            out,
            post,
        })
    }
}

/// `slot --wget`: fetches as `wget` would, with wget's exit codes: 0 done,
/// 1 bad arguments, 3 the file could not be written, 4 no network, 8 the
/// server said no, or answered with more than Splore could want.
pub fn wget(args: &[String]) -> i32 {
    let Some(job) = Wget::parse(args) else {
        eprintln!("slot: wget: no URL in {args:?}");
        return 1;
    };
    // Splore asks for carts the moment it opens, while the Wi-Fi slot just
    // started is still getting an address: the first download waits for it
    // rather than fail. The rest, and all of them with no network coming,
    // only look once.
    let file = std::env::var_os(WGET_WAIT_ENV).map(PathBuf::from);
    if !resolves(&job.url, take_network_wait(file.as_deref())) {
        eprintln!("slot: wget: {}: no network", job.url);
        return 4;
    }
    let agent = crate::update::agent(WGET_TIMEOUT);
    // What is asked for over HTTPS is not sent on over plain HTTP.
    let https = job.url.starts_with("https://");
    let reply = match &job.post {
        Some(file) => {
            let Ok(body) = std::fs::read(file) else {
                eprintln!("slot: wget: cannot read {}", file.display());
                return 1;
            };
            agent
                .post(&job.url)
                .config()
                .https_only(https)
                .build()
                .header("Content-Type", "application/x-www-form-urlencoded")
                .send(&body[..])
        }
        None => agent.get(&job.url).config().https_only(https).build().call(),
    };
    let reply = match reply {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(code)) => {
            eprintln!("slot: wget: {}: {code}", job.url);
            return 8;
        }
        Err(ureq::Error::RequireHttpsOnly(to)) => {
            eprintln!("slot: wget: {}: sent on to {to}, not followed", job.url);
            return 8;
        }
        Err(e) => {
            eprintln!("slot: wget: {}: {e}", job.url);
            return 4;
        }
    };
    let body = match reply
        .into_body()
        .into_with_config()
        .limit(WGET_LIMIT)
        .read_to_vec()
    {
        Ok(body) => body,
        // Too big to be what Splore asked for: the server's answer was no
        // good, which wget says as it does for any other.
        Err(e @ ureq::Error::BodyExceedsLimit(_)) => {
            eprintln!("slot: wget: {}: {e}", job.url);
            return 8;
        }
        Err(e) => {
            eprintln!("slot: wget: {}: {e}", job.url);
            return 4;
        }
    };
    let written = match job.out.as_deref() {
        Some(p) if p != Path::new("-") => std::fs::write(p, &body),
        _ => std::io::Write::write_all(&mut std::io::stdout(), &body),
    };
    match written {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("slot: wget: {e}");
            3
        }
    }
}

const WGET_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// How long the first download waits for the network to come up.
const WGET_NETWORK_WAIT: std::time::Duration = std::time::Duration::from_secs(20);
/// Where `wget` finds how long it may wait for the network: a file beside
/// the script, which the first download empties for the ones after.
pub const WGET_WAIT_ENV: &str = "SLOT_WGET_WAIT";
const WGET_WAIT_FILE: &str = "network-wait";

/// Leaves `wait` in `file` for the first download of this PICO-8.
pub fn give_network_wait(file: &Path, wait: std::time::Duration) -> std::io::Result<()> {
    std::fs::write(file, format!("{}\n", wait.as_secs()))
}

/// How long this download may wait for the network: what `file` was given,
/// once; nothing after that, nor without one.
pub fn take_network_wait(file: Option<&Path>) -> std::time::Duration {
    let Some(file) = file else {
        return std::time::Duration::ZERO;
    };
    let secs = std::fs::read_to_string(file)
        .ok()
        .and_then(|t| t.trim().parse::<u64>().ok())
        .unwrap_or(0)
        .min(WGET_NETWORK_WAIT.as_secs());
    if secs > 0 {
        let _ = std::fs::write(file, "0\n");
    }
    std::time::Duration::from_secs(secs)
}

/// Whether the host in `url` can be looked up, trying again until `wait`
/// has passed.
pub fn resolves(url: &str, wait: std::time::Duration) -> bool {
    use std::net::ToSocketAddrs as _;
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let port = match url.starts_with("https://") {
        true => 443,
        false => 80,
    };
    let target = match host.rsplit_once(':') {
        Some((_, p)) if p.parse::<u16>().is_ok() => host.to_string(),
        _ => format!("{host}:{port}"),
    };
    let began = std::time::Instant::now();
    loop {
        if target.to_socket_addrs().is_ok_and(|mut a| a.next().is_some()) {
            return true;
        }
        if began.elapsed() >= wait {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}
/// Splore's lists and carts are tens of kilobytes.
const WGET_LIMIT: u64 = 8 << 20;

/// The `wget` script: runs `command` (slot, through its loader when it runs
/// through one) with `--wget`, without the 32-bit libraries and shim
/// PICO-8 runs with.
pub fn wget_script(command: &[String]) -> String {
    let quoted: Vec<String> = command
        .iter()
        .map(|a| format!("'{}'", a.replace('\'', r"'\''")))
        .collect();
    format!(
        "#!/bin/sh\nunset LD_PRELOAD LD_LIBRARY_PATH\nexec {} --wget \"$@\"\n",
        quoted.join(" ")
    )
}

/// How to run this slot again: through the loader it was started with, if
/// any, as the launcher does on cards that cannot run programs themselves.
pub fn self_command(root: &Path) -> Vec<String> {
    let exe = std::env::current_exe().unwrap_or_else(|_| root.join("System/slot"));
    let through_loader = exe
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("ld-linux"));
    match through_loader {
        true => vec![
            exe.display().to_string(),
            root.join("System/slot").display().to_string(),
        ],
        false => vec![exe.display().to_string()],
    }
}

/// `PATH` with `dir` first.
pub fn path_with(dir: &Path, path: Option<&std::ffi::OsStr>) -> std::ffi::OsString {
    let mut out = std::ffi::OsString::from(dir);
    out.push(":");
    out.push(path.unwrap_or(std::ffi::OsStr::new("/usr/bin:/bin:/usr/sbin:/sbin")));
    out
}

pub fn install_dir(root: &Path) -> PathBuf {
    crate::root::bios_dir(root).join(INSTALL_DIR)
}

pub fn carts_dir(root: &Path) -> PathBuf {
    root.join("Games").join(PLATFORM_DIR)
}

/// PICO-8's home: config.txt, cart data saves, Splore's downloads and
/// favourites. It sits with the other saves so it is backed up with them.
pub fn home_dir(root: &Path) -> PathBuf {
    crate::root::saves_dir(root).join(PLATFORM_DIR)
}

pub fn screenshots_dir(root: &Path) -> PathBuf {
    root.join("Screenshots").join(PLATFORM_DIR)
}

/// The name slot keeps screenshots of `launch` under, as the shelf lists
/// its card: the cart's stem, or Splore's card.
pub fn shot_stem(launch: &Launch) -> Option<String> {
    match launch {
        Launch::Cart(path) => slot_store::Platform::Pico8
            .stem_of(path)
            .map(str::to_string),
        Launch::Splore => Some(SPLORE.to_string()),
    }
}

/// Where slot's Screenshot shortcut puts a screenshot of `launch` taken at
/// `millis`, local time: with the cart's other screenshots, those fake-08
/// takes too, so they show under the cart on the shelf.
pub fn shot_path(root: &Path, launch: &Launch, millis: i64) -> Option<PathBuf> {
    let stem = shot_stem(launch)?;
    Some(
        slot_store::ShotDir::new(root, slot_store::Platform::Pico8, &stem)
            .path(&slot_store::shot_stamp(millis)),
    )
}

pub fn is_cart(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    name.ends_with(".p8") || name.ends_with(".p8.png")
}

/// The name a cart is listed under: `celeste.p8.png` is `celeste`.
pub fn cart_stem(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let lower = name.to_ascii_lowercase();
    let cut = if lower.ends_with(".p8.png") {
        name.len() - ".p8.png".len()
    } else if lower.ends_with(".p8") {
        name.len() - ".p8".len()
    } else {
        return None;
    };
    Some(name[..cut].to_string())
}

pub fn find_binary(dir: &Path) -> Option<(PathBuf, Arch)> {
    let dirs = [dir.to_path_buf(), dir.join("pico-8")];
    BINARIES.iter().find_map(|(name, arch)| {
        dirs.iter()
            .map(|d| d.join(name))
            .find(|p| p.is_file() && p.with_file_name("pico8.dat").is_file() && !foreign_binary(p))
            .map(|p| (p, *arch))
    })
}

/// The ELF machine numbers of 32-bit ARM and of AArch64.
const EM_ARM: u16 = 40;
const EM_AARCH64: u16 = 183;

/// The machine an ELF header says its program is for, read in the header's
/// own byte order; `None` for anything that is not a whole ELF header.
pub fn elf_machine(header: &[u8]) -> Option<u16> {
    if header.len() < 20 || !header.starts_with(b"\x7fELF") {
        return None;
    }
    let bytes = [header[18], header[19]];
    match header[5] {
        1 => Some(u16::from_le_bytes(bytes)),
        2 => Some(u16::from_be_bytes(bytes)),
        _ => None,
    }
}

/// True when `header` is plainly a program for another machine than the
/// handheld: the PC build of PICO-8 put where the Raspberry Pi one goes.
/// What cannot be read is not held against it.
pub fn for_another_machine(header: &[u8]) -> bool {
    elf_machine(header).is_some_and(|m| m != EM_ARM && m != EM_AARCH64)
}

fn foreign_binary(path: &Path) -> bool {
    let mut header = Vec::with_capacity(20);
    let read = std::fs::File::open(path).and_then(|f| f.take(20).read_to_end(&mut header));
    read.is_ok() && for_another_machine(&header)
}

/// Each part of a version: its number, and the letter after it.
pub type ZipVersion = Vec<(u32, String)>;

/// The version in a PICO-8 zip's name, as numbers to compare: `0.2.10` is
/// `[(0, ""), (2, ""), (10, "")]` and comes after `0.2.9`; `0.2.6b` is
/// `[(0, ""), (2, ""), (6, "b")]` and comes after `0.2.6`. A name without
/// one sorts first.
pub fn zip_version(name: &str) -> ZipVersion {
    let lower = name.to_ascii_lowercase();
    let rest = lower.strip_prefix("pico-8").unwrap_or(&lower);
    let token = rest
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .find(|t| t.starts_with(|c: char| c.is_ascii_digit()))
        .unwrap_or_default();
    token
        .split('.')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let digits = part.len() - part.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let number = part[..digits].parse().unwrap_or(u32::MAX);
            (number, part[digits..].to_string())
        })
        .collect()
}

/// Whether the zip at `path` holds a PICO-8 that runs here: `pico8.dat` and
/// one of `BINARIES` not built for another machine. Lexaloffle's Windows and
/// Mac zips have no such binary, and the PC one's is for an Intel machine.
pub fn zip_runs_here(path: &Path) -> bool {
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return false;
    };
    let entries: Vec<(String, PathBuf)> = archive
        .file_names()
        .filter_map(|n| Some((n.to_string(), inside_install(n)?)))
        .collect();
    if !entries.iter().any(|(_, at)| at == Path::new("pico8.dat")) {
        return false;
    }
    entries.iter().any(|(name, at)| {
        if !BINARIES.iter().any(|(b, _)| at == Path::new(b)) {
            return false;
        }
        let mut header = Vec::with_capacity(20);
        let read = match archive.by_name(name) {
            Ok(entry) => entry.take(20).read_to_end(&mut header).is_ok(),
            Err(_) => false,
        };
        read && !for_another_machine(&header)
    })
}

/// The Raspberry Pi zip as it comes from Lexaloffle, left whole in `BIOS`
/// or `BIOS/PICO-8`: of the `pico-8*.zip` there, the newest that holds a
/// PICO-8 for this machine.
pub fn find_zip(root: &Path) -> Option<PathBuf> {
    let bios = crate::root::bios_dir(root);
    [install_dir(root), bios].iter().find_map(|dir| {
        let mut zips: Vec<(ZipVersion, String, PathBuf)> = std::fs::read_dir(dir)
            .ok()?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter_map(|p| {
                let name = p.file_name()?.to_string_lossy().to_ascii_lowercase();
                let fits =
                    name.starts_with("pico-8") && name.ends_with(".zip") && !name.starts_with("._");
                fits.then(|| (zip_version(&name), name, p))
            })
            .collect();
        zips.sort();
        zips.into_iter()
            .rev()
            .map(|(_, _, p)| p)
            .find(|p| zip_runs_here(p))
    })
}

/// True when there is a PICO-8 to run, or a zip slot can unpack into one.
pub fn installed(root: &Path) -> bool {
    find_binary(&install_dir(root)).is_some() || find_zip(root).is_some()
}

/// The most room `unpack` sets aside for an entry before reading it: the
/// size is only what the zip says, not what it holds.
const UNPACK_RESERVE: u64 = 16 << 20;

/// Unpacks the Raspberry Pi zip into `BIOS/PICO-8`, dropping its top
/// `pico-8/` folder, when no binary is there yet. Returns the binary.
pub fn unpack(root: &Path) -> std::io::Result<Option<(PathBuf, Arch)>> {
    let dir = install_dir(root);
    if let Some(found) = find_binary(&dir) {
        // One unpacked by an earlier slot, which left it unable to run.
        make_runnable(&found.0);
        return Ok(Some(found));
    }
    let Some(zip) = find_zip(root) else {
        return Ok(None);
    };
    eprintln!("slot: pico8: unpacking {}", zip.display());
    let file = std::fs::File::open(&zip)?;
    let mut archive = zip::ZipArchive::new(file).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(&dir)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(std::io::Error::other)?;
        let Some(inside) = inside_install(entry.name()) else {
            continue;
        };
        let out = dir.join(&inside);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut bytes = Vec::with_capacity(entry.size().min(UNPACK_RESERVE) as usize);
        entry.read_to_end(&mut bytes)?;
        slot_store::atomic_write(&out, &bytes)?;
        // The binaries run as themselves, so PICO-8 finds pico8.dat beside
        // them: `atomic_write` leaves a file that cannot.
        let binary = BINARIES.iter().any(|(b, _)| inside == Path::new(b));
        let runs = entry.unix_mode().is_some_and(|m| m & 0o111 != 0);
        if binary || runs {
            make_runnable(&out);
        }
    }
    Ok(find_binary(&dir))
}

/// Lets `path` run as a program, where the card keeps such a thing; on a
/// card that does not, PICO-8 goes through its loader.
fn make_runnable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if runs_directly(path) {
            return;
        }
        if let Err(e) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)) {
            eprintln!("slot: pico8: {}: {e}", path.display());
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Where a zip entry lands under `BIOS/PICO-8`: plain names only, so nothing
/// can climb out, and without the zip's own `pico-8/` folder.
fn inside_install(name: &str) -> Option<PathBuf> {
    let mut parts = Vec::new();
    for part in Path::new(name).components() {
        match part {
            std::path::Component::Normal(p) => parts.push(p),
            std::path::Component::CurDir => {}
            _ => return None,
        }
    }
    if parts.first().is_some_and(|p| *p == "pico-8") {
        parts.remove(0);
    }
    (!parts.is_empty()).then(|| parts.iter().collect())
}

pub const LABEL: u32 = 128;

const PALETTE: [[u8; 3]; 32] = [
    [0x00, 0x00, 0x00],
    [0x1d, 0x2b, 0x53],
    [0x7e, 0x25, 0x53],
    [0x00, 0x87, 0x51],
    [0xab, 0x52, 0x36],
    [0x5f, 0x57, 0x4f],
    [0xc2, 0xc3, 0xc7],
    [0xff, 0xf1, 0xe8],
    [0xff, 0x00, 0x4d],
    [0xff, 0xa3, 0x00],
    [0xff, 0xec, 0x27],
    [0x00, 0xe4, 0x36],
    [0x29, 0xad, 0xff],
    [0x83, 0x76, 0x9c],
    [0xff, 0x77, 0xa8],
    [0xff, 0xcc, 0xaa],
    [0x29, 0x18, 0x14],
    [0x11, 0x1d, 0x35],
    [0x42, 0x21, 0x36],
    [0x12, 0x53, 0x59],
    [0x74, 0x2f, 0x29],
    [0x49, 0x33, 0x3b],
    [0xa2, 0x88, 0x79],
    [0xf3, 0xef, 0x7d],
    [0xbe, 0x12, 0x50],
    [0xff, 0x6c, 0x24],
    [0xa8, 0xe7, 0x2e],
    [0x00, 0xb5, 0x43],
    [0x06, 0x5a, 0xb5],
    [0x75, 0x46, 0x65],
    [0xff, 0x6e, 0x59],
    [0xff, 0x9d, 0x81],
];

/// A cart's 128x128 label as RGBA: the `__label__` section of a `.p8`, or the
/// label window of a `.p8.png` cart image.
pub fn label(path: &Path) -> Option<Vec<u8>> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    let bytes = std::fs::read(path).ok()?;
    if name.ends_with(".p8.png") {
        label_from_png(&bytes)
    } else {
        label_from_p8(&String::from_utf8_lossy(&bytes))
    }
}

pub fn label_from_p8(text: &str) -> Option<Vec<u8>> {
    let mut lines = text.lines().skip_while(|l| l.trim() != "__label__").skip(1);
    let mut out = Vec::with_capacity((LABEL * LABEL * 4) as usize);
    for _ in 0..LABEL {
        let line = lines.next()?.trim();
        if line.starts_with("__") {
            return None;
        }
        let mut row = line.chars();
        for _ in 0..LABEL {
            let index = row.next().and_then(|c| c.to_digit(32)).unwrap_or(0) as usize;
            let [r, g, b] = PALETTE[index.min(PALETTE.len() - 1)];
            out.extend_from_slice(&[r, g, b, 0xff]);
        }
    }
    // An all-black label is what PICO-8 writes before one is captured.
    out.chunks_exact(4)
        .any(|px| px[..3] != [0, 0, 0])
        .then_some(out)
}

/// The label window inside the 160x205 cart picture PICO-8 saves.
const PNG_LABEL_AT: (u32, u32) = (16, 24);
const PNG_SIZE: (u32, u32) = (160, 205);

pub fn label_from_png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    if (info.width, info.height) != PNG_SIZE {
        return None;
    }
    let channels = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        _ => return None,
    };
    let (x0, y0) = PNG_LABEL_AT;
    let mut out = Vec::with_capacity((LABEL * LABEL * 4) as usize);
    for y in y0..y0 + LABEL {
        for x in x0..x0 + LABEL {
            let at = (y as usize * info.line_size) + x as usize * channels;
            let px = buf.get(at..at + 3)?;
            out.extend_from_slice(&[px[0], px[1], px[2], 0xff]);
        }
    }
    Some(out)
}

/// A cart's ROM: graphics, map, sound and, from `CODE_AT`, its Lua code.
const ROM_SIZE: usize = 0x8000;
const CODE_AT: usize = 0x4300;

/// The ROM a `.p8.png` hides in its picture: a byte a pixel, in the two low
/// bits of its alpha, red, green and blue.
fn png_rom(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    if (info.width, info.height) != PNG_SIZE || info.color_type != png::ColorType::Rgba {
        return None;
    }
    let mut rom = Vec::with_capacity(ROM_SIZE);
    for y in 0..info.height as usize {
        let row = buf.get(y * info.line_size..y * info.line_size + info.width as usize * 4)?;
        for px in row.chunks_exact(4) {
            if rom.len() == ROM_SIZE {
                return Some(rom);
            }
            let [r, g, b, a] = [px[0] & 3, px[1] & 3, px[2] & 3, px[3] & 3];
            rom.push(a << 6 | r << 4 | g << 2 | b);
        }
    }
    (rom.len() == ROM_SIZE).then_some(rom)
}

/// The Lua code of a cart: the `__lua__` part of a `.p8`, or what a `.p8.png`
/// carries, compressed the old way, the new (PXA) way or not at all.
pub fn cart_code(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(b"\x89PNG") {
        let text = String::from_utf8_lossy(bytes);
        let start = text.find("\n__lua__")? + "\n__lua__".len();
        let rest = &text[start..];
        let end = rest.find("\n__").unwrap_or(rest.len());
        return Some(rest[..end].to_string());
    }
    let rom = png_rom(bytes)?;
    let code = &rom[CODE_AT..];
    let out = if code.starts_with(b"\0pxa") {
        pxa_decompress(code)
    } else if code.starts_with(b":c:\0") {
        legacy_decompress(code)
    } else {
        let end = code.iter().position(|&b| b == 0).unwrap_or(code.len());
        code[..end].to_vec()
    };
    Some(String::from_utf8_lossy(&out).into_owned())
}

/// PICO-8's compression since 0.2.0: literals through a move-to-front table
/// and back-references, in a bit stream read low bit first. As zepto8 and
/// fake-08 read it.
fn pxa_decompress(input: &[u8]) -> Vec<u8> {
    struct Bits<'a> {
        input: &'a [u8],
        pos: usize,
        end: usize,
    }
    impl Bits<'_> {
        fn take(&mut self, count: usize) -> usize {
            let mut n = 0;
            for i in 0..count {
                if self.done() {
                    break;
                }
                n |= (self.input[self.pos >> 3] as usize >> (self.pos & 7) & 1) << i;
                self.pos += 1;
            }
            n
        }
        fn done(&self) -> bool {
            self.pos >= self.end
        }
    }
    let at = |i: usize| input.get(i).copied().unwrap_or(0) as usize;
    let length = at(4) << 8 | at(5);
    let compressed = (at(6) << 8 | at(7)).min(input.len());
    let mut reader = Bits {
        input,
        pos: 8 * 8,
        end: compressed * 8,
    };
    let mut mtf: Vec<u8> = (0..=255).collect();
    let mut out: Vec<u8> = Vec::with_capacity(length);
    while out.len() < length {
        if reader.take(1) == 1 {
            let mut nbits = 4;
            while reader.take(1) == 1 && nbits < 16 {
                nbits += 1;
            }
            let n = reader.take(nbits) + (1 << nbits) - 16;
            let Some(&ch) = mtf.get(n) else { break };
            mtf.remove(n);
            mtf.insert(0, ch);
            if ch == 0 {
                break;
            }
            out.push(ch);
        } else {
            // The second bit only follows a first 1.
            let nbits = match reader.take(1) {
                1 if reader.take(1) == 1 => 5,
                1 => 10,
                _ => 15,
            };
            let offset = reader.take(nbits) + 1;
            if nbits == 10 && offset == 1 {
                loop {
                    let ch = reader.take(8) as u8;
                    if ch == 0 {
                        break;
                    }
                    out.push(ch);
                }
            } else {
                let mut len = 3;
                loop {
                    let n = reader.take(3);
                    len += n;
                    if n != 7 {
                        break;
                    }
                }
                if offset > out.len() {
                    break;
                }
                for _ in 0..len {
                    out.push(out[out.len() - offset]);
                }
            }
        }
        if reader.done() {
            break;
        }
    }
    out.truncate(length);
    out
}

/// PICO-8's compression before 0.2.0, as the PICO-8 wiki and fake-08 read it.
fn legacy_decompress(input: &[u8]) -> Vec<u8> {
    const LUT: &[u8] = b"\n 0123456789abcdefghijklmnopqrstuvwxyz!#%(){}[]<>+=/*:;.,~_";
    let length = (input.get(4).copied().unwrap_or(0) as usize) << 8
        | input.get(5).copied().unwrap_or(0) as usize;
    let mut out: Vec<u8> = Vec::with_capacity(length);
    let mut i = 8;
    while i < input.len() && out.len() < length {
        match input[i] {
            0 => {
                i += 1;
                out.extend(input.get(i));
            }
            b if b < 0x3c => out.push(LUT[b as usize - 1]),
            b => {
                let next = input.get(i + 1).copied().unwrap_or(0) as usize;
                let offset = (b as usize - 0x3c) * 16 + (next & 0xf);
                let len = (next >> 4) + 2;
                i += 1;
                if offset == 0 || offset > out.len() {
                    i += 1;
                    continue;
                }
                let start = out.len() - offset;
                for j in 0..len {
                    out.push(out[start + j]);
                }
            }
        }
        i += 1;
    }
    out.truncate(length);
    out
}

/// The BBS carts a cart's code loads by name, as in `load("#level_2")` or
/// `load"#level_2-3"`: how a game too big for one cart goes on in another.
/// Names the code puts together as it runs cannot be read here.
pub fn bbs_loads(code: &str) -> Vec<String> {
    let bytes = code.as_bytes();
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out: Vec<String> = Vec::new();
    let mut from = 0;
    while let Some(found) = code[from..].find("load") {
        let at = from + found;
        from = at + 4;
        if at > 0 && ident(bytes[at - 1]) {
            continue;
        }
        let mut i = at + 4;
        let skip = |i: &mut usize| {
            while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
                *i += 1;
            }
        };
        skip(&mut i);
        if bytes.get(i) == Some(&b'(') {
            i += 1;
            skip(&mut i);
        }
        let Some(&quote @ (b'"' | b'\'')) = bytes.get(i) else {
            continue;
        };
        if bytes.get(i + 1) != Some(&b'#') {
            continue;
        }
        let start = i + 2;
        let Some(len) = bytes[start..].iter().position(|&b| b == quote) else {
            continue;
        };
        let name = &code[start..start + len];
        if is_bbs_id(name) && !out.iter().any(|n| n == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// Where Splore keeps the BBS carts PICO-8 has run, as `<id>.p8.png`, with a
/// `temp-<name>.nfo` for each name PICO-8 looked up.
fn bbs_carts_dir(home: &Path) -> PathBuf {
    home.join("bbs").join("carts")
}

/// The cart id the BBS gave for `name`, from its `lid:` line.
fn info_id(info: &str) -> Option<String> {
    info.lines()
        .find_map(|l| l.trim().strip_prefix("lid:"))
        .map(|id| id.trim().to_string())
        .filter(|id| is_bbs_id(id))
}

/// The copy of a loaded cart Splore's BBS folder already has, by the id the
/// BBS gave for its name earlier.
fn cached_load(home: &Path, name: &str) -> Option<PathBuf> {
    let dir = bbs_carts_dir(home);
    let info = std::fs::read_to_string(dir.join(format!("temp-{name}.nfo"))).ok()?;
    Some(dir.join(format!("{}.p8.png", info_id(&info)?))).filter(|p| p.is_file())
}

/// Most carts a game is spread over, beyond its first; a game loading more
/// than this is taken for one gone wrong.
const LOADED_MAX: usize = 64;

/// Puts in Splore's BBS folder every cart the carts on the PICO-8 shelf load
/// from the BBS, and the ones those load, as PICO-8 would on the way: so a
/// game over several carts plays on from the shelf without the network, on
/// fake-08 too. `info` asks the BBS which id a name stands for and `fetch`
/// for the cart. Returns how many carts it put there.
pub fn fetch_loaded_carts(
    root: &Path,
    mut info: impl FnMut(&str) -> Fetched,
    mut fetch: impl FnMut(&str) -> Fetched,
) -> usize {
    let home = home_dir(root);
    let dir = bbs_carts_dir(&home);
    let Ok(entries) = std::fs::read_dir(carts_dir(root)) else {
        return 0;
    };
    let mut queue: Vec<String> = Vec::new();
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        if !is_cart(&path) || is_splore(&path) {
            continue;
        }
        let code = std::fs::read(&path).ok().and_then(|b| cart_code(&b));
        queue.extend(code.as_deref().map(bbs_loads).unwrap_or_default());
    }
    let mut seen: Vec<String> = Vec::new();
    let mut added = 0;
    while let Some(name) = queue.pop() {
        if seen.contains(&name) {
            continue;
        }
        if seen.len() == LOADED_MAX {
            eprintln!("slot: pico8: more than {LOADED_MAX} carts loaded, left the rest");
            break;
        }
        seen.push(name.clone());
        let bytes = match cached_load(&home, &name) {
            Some(path) => std::fs::read(path).ok(),
            None => match info(&name) {
                Fetched::Cart(text) => {
                    let text = String::from_utf8_lossy(&text).into_owned();
                    match info_id(&text).map(|id| (fetch(&id), id)) {
                        Some((Fetched::Cart(bytes), id))
                            if bytes.starts_with(b"\x89PNG\r\n\x1a\n") =>
                        {
                            let _ = std::fs::create_dir_all(&dir);
                            let cart = dir.join(format!("{id}.p8.png"));
                            let nfo = dir.join(format!("temp-{name}.nfo"));
                            match slot_store::atomic_write(&cart, &bytes)
                                .and_then(|()| slot_store::atomic_write(&nfo, text.as_bytes()))
                            {
                                Ok(()) => {
                                    eprintln!("slot: pico8: fetched {id}, loaded as #{name}");
                                    added += 1;
                                }
                                Err(e) => eprintln!("slot: pico8: {}: {e}", cart.display()),
                            }
                            Some(bytes)
                        }
                        Some((Fetched::Offline, _)) => break,
                        _ => {
                            eprintln!("slot: pico8: #{name} is not on the BBS");
                            None
                        }
                    }
                }
                Fetched::Missing => {
                    eprintln!("slot: pico8: #{name} is not on the BBS");
                    None
                }
                Fetched::Offline => break,
            },
        };
        let code = bytes.as_deref().and_then(cart_code);
        queue.extend(code.as_deref().map(bbs_loads).unwrap_or_default());
    }
    added
}

/// The label a cart carries, as the PNG `write_labels` puts on the shelf.
pub fn label_png(path: &Path) -> Option<Vec<u8>> {
    encode_png(&label(path)?, LABEL, LABEL)
}

/// Writes a label PNG for every cart in `Games/PICO8` that has none in
/// `Labels/PICO8`, so the shelf shows the art the cart carries.
pub fn write_labels(root: &Path) {
    let labels = root.join("Labels").join(PLATFORM_DIR);
    let Ok(entries) = std::fs::read_dir(carts_dir(root)) else {
        return;
    };
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        if !is_cart(&path) {
            continue;
        }
        let Some(stem) = cart_stem(&path) else {
            continue;
        };
        let out = labels.join(format!("{stem}.png"));
        if out.exists() {
            continue;
        }
        let Some(rgba) = label(&path) else {
            continue;
        };
        let _ = std::fs::create_dir_all(&labels);
        match encode_png(&rgba, LABEL, LABEL) {
            Some(png) => {
                if let Err(e) = slot_store::atomic_write(&out, &png) {
                    eprintln!("slot: pico8: {}: {e}", out.display());
                }
            }
            None => eprintln!("slot: pico8: could not encode a label for {stem}"),
        }
    }
}

fn encode_png(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}

/// What SDL learns about a gamepad from sysfs, enough to name it in a
/// `SDL_GAMECONTROLLERCONFIG` mapping.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Pad {
    pub name: String,
    pub bus: u16,
    pub vendor: u16,
    pub product: u16,
    pub version: u16,
    /// Key codes the device reports, lowest first.
    pub keys: Vec<u16>,
    /// Absolute axes the device reports, lowest first.
    pub axes: Vec<u16>,
}

const BTN_JOYSTICK: u16 = 0x120;
const KEY_MAX: u16 = 0x2ff;
const ABS_MAX: u16 = 0x3f;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT3Y: u16 = 0x17;

impl Pad {
    pub fn read(sys_device: &Path) -> Option<Pad> {
        let text = |p: &str| {
            std::fs::read_to_string(sys_device.join(p))
                .ok()
                .map(|s| s.trim().to_string())
        };
        let hex = |p: &str| text(p).and_then(|s| u16::from_str_radix(&s, 16).ok());
        let bits = |p: &str, max: u16| {
            let mask = text(p).unwrap_or_default();
            (0..=max)
                .filter(|b| slot_power::has_bit(&mask, *b))
                .collect::<Vec<u16>>()
        };
        Some(Pad {
            name: text("name")?,
            bus: hex("id/bustype").unwrap_or(0),
            vendor: hex("id/vendor").unwrap_or(0),
            product: hex("id/product").unwrap_or(0),
            version: hex("id/version").unwrap_or(0),
            keys: bits("capabilities/key", KEY_MAX),
            axes: bits("capabilities/abs", ABS_MAX),
        })
    }

    /// SDL's joystick GUID for this device, as SDL 2.0 builds before 2.26
    /// write it. Later SDL adds a name checksum in bytes 2 and 3 but still
    /// matches a mapping that leaves them zero.
    pub fn guid(&self) -> String {
        let mut g = [0u8; 16];
        g[0..2].copy_from_slice(&self.bus.to_le_bytes());
        if self.vendor != 0 && self.product != 0 {
            g[4..6].copy_from_slice(&self.vendor.to_le_bytes());
            g[8..10].copy_from_slice(&self.product.to_le_bytes());
            g[12..14].copy_from_slice(&self.version.to_le_bytes());
        } else {
            let name = self.name.as_bytes();
            let n = name.len().min(12);
            g[4..4 + n].copy_from_slice(&name[..n]);
        }
        g.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// SDL numbers buttons from BTN_JOYSTICK up, then the codes below it.
    fn button(&self, code: u16) -> Option<usize> {
        let order = self
            .keys
            .iter()
            .filter(|&&k| k >= BTN_JOYSTICK)
            .chain(self.keys.iter().filter(|&&k| k < BTN_JOYSTICK));
        order.enumerate().find(|(_, &k)| k == code).map(|(i, _)| i)
    }

    /// SDL numbers every absolute axis but the hats in code order.
    fn axis(&self, code: u16) -> Option<usize> {
        self.axes
            .iter()
            .filter(|&&a| !(ABS_HAT0X..=ABS_HAT3Y).contains(&a))
            .position(|&a| a == code)
    }

    fn has_hat(&self) -> bool {
        self.axes.contains(&ABS_HAT0X) && self.axes.contains(&(ABS_HAT0X + 1))
    }

    /// One `SDL_GAMECONTROLLERCONFIG` line. Buttons are placed by where they
    /// sit, as SDL expects: the bottom face button is SDL's `a`, which
    /// PICO-8 reads as O, and the right one is `b`, PICO-8's X.
    pub fn mapping(&self, keymap: Keymap) -> Option<String> {
        let code_of = |btn: Btn| {
            self.keys
                .iter()
                .copied()
                .find(|&code| keymap.btn(code) == Some(btn))
        };
        let mut fields = vec![self.guid(), self.name.replace(',', " ")];
        let buttons = [
            ("a", Btn::B),
            ("b", Btn::A),
            ("x", Btn::Y),
            ("y", Btn::X),
            ("back", Btn::Select),
            ("start", Btn::Start),
            ("leftshoulder", Btn::L1),
            ("rightshoulder", Btn::R1),
            ("lefttrigger", Btn::L2),
            ("righttrigger", Btn::R2),
        ];
        let mut mapped = 0;
        for (field, btn) in buttons {
            if let Some(index) = code_of(btn).and_then(|code| self.button(code)) {
                fields.push(format!("{field}:b{index}"));
                mapped += 1;
            }
        }
        if mapped < 2 {
            return None;
        }
        if self.has_hat() {
            fields.extend(
                ["dpup:h0.1", "dpright:h0.2", "dpdown:h0.4", "dpleft:h0.8"].map(String::from),
            );
        } else {
            for (field, btn) in [
                ("dpup", Btn::Up),
                ("dpdown", Btn::Down),
                ("dpleft", Btn::Left),
                ("dpright", Btn::Right),
            ] {
                if let Some(index) = code_of(btn).and_then(|code| self.button(code)) {
                    fields.push(format!("{field}:b{index}"));
                }
            }
        }
        let [x, y] = keymap.stick_axes();
        if let (Some(x), Some(y)) = (self.axis(x), self.axis(y)) {
            fields.push(format!("leftx:a{x}"));
            fields.push(format!("lefty:a{y}"));
        }
        fields.push("platform:Linux".into());
        Some(fields.join(",") + ",")
    }
}

/// Every gamepad the keymap reads, with its device node and SDL mapping line.
fn controllers(keymap: Keymap, dev: &Path, sys: &Path) -> Vec<(PathBuf, String)> {
    keymap
        .pick_devices(dev, sys)
        .into_iter()
        .filter_map(|node| {
            let pad = Pad::read(&sys.join(node.file_name()?).join("device"))?;
            let line = pad.mapping(keymap)?;
            Some((node, line))
        })
        .collect()
}

/// Every gamepad the keymap reads, as SDL mapping lines.
pub fn controller_mappings(keymap: Keymap, dev: &Path, sys: &Path) -> Vec<String> {
    let mut lines: Vec<String> = controllers(keymap, dev, sys)
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    lines.dedup();
    lines
}

/// The gamepads for `SDL_JOYSTICK_DEVICE`, colon separated. BaseOS runs no
/// udevd, so nothing tags a device as a joystick and SDL 2.0.12's udev scan
/// finds none. Named here, SDL opens each and checks its buttons itself.
pub fn joystick_devices(keymap: Keymap, dev: &Path, sys: &Path) -> String {
    controllers(keymap, dev, sys)
        .iter()
        .map(|(node, _)| node.display().to_string())
        .collect::<Vec<_>>()
        .join(":")
}

/// PICO-8's volume runs 0 to 256; slot's runs 0 to 100.
pub fn volume(s: &slot_store::SlotState, headphones: bool) -> u32 {
    let (level, muted) = match headphones {
        true => (s.volume_hp, s.muted_hp),
        false => (s.volume, s.muted),
    };
    match muted {
        true => 0,
        false => {
            u32::from(level.min(slot_store::VOLUME_MAX)) * 256 / u32::from(slot_store::VOLUME_MAX)
        }
    }
}

/// The program and arguments that run PICO-8. With `direct` the binary runs
/// as itself, which it should whenever the card allows: PICO-8 looks for
/// `pico8.dat` beside `/proc/self/exe`, and through the loader that is `/lib`,
/// on BaseOS the read-only `/usr/lib`. A card mounted without an executable
/// bit still gets the loader, as slot does.
pub fn command_line(
    root: &Path,
    binary: &Path,
    arch: Arch,
    launch: &Launch,
    volume: u32,
    direct: bool,
) -> Vec<String> {
    let mut args = Vec::new();
    if !direct {
        args.push(arch.loader().to_string());
    }
    args.extend([
        binary.display().to_string(),
        "-home".into(),
        home_dir(root).display().to_string(),
        "-root_path".into(),
        carts_dir(root).display().to_string(),
        "-desktop".into(),
        screenshots_dir(root).display().to_string(),
        "-windowed".into(),
        "0".into(),
        "-volume".into(),
        volume.to_string(),
    ]);
    args.extend(launch.args());
    args
}

/// Whether the card lets `binary` run as a program of its own.
pub fn runs_directly(binary: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(binary).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        let _ = binary;
        false
    }
}

/// Where PICO-8 looks for libraries, the owner's own first.
pub fn library_dirs(install: &Path, arch: Arch) -> Vec<PathBuf> {
    std::iter::once(install.join("lib"))
        .chain(arch.library_path().iter().map(PathBuf::from))
        .collect()
}

pub fn library_path(install: &Path, arch: Arch) -> String {
    library_dirs(install, arch)
        .iter()
        .map(|d| d.display().to_string())
        .collect::<Vec<_>>()
        .join(":")
}

/// The GLES and EGL libraries SDL should load, as `(variable, path)`. Left
/// to itself, BaseOS's 32-bit SDL asks for `libGLESv2.so`, which no folder
/// has, and PICO-8 cannot open its window. Each is the first of `dirs` that
/// has it, so libraries the owner adds win.
pub fn gl_drivers(dirs: &[PathBuf]) -> Vec<(&'static str, PathBuf)> {
    [
        ("SDL_VIDEO_GL_DRIVER", "libGLESv2.so.2"),
        ("SDL_VIDEO_EGL_DRIVER", "libEGL.so.1"),
    ]
    .into_iter()
    .filter_map(|(var, name)| {
        dirs.iter()
            .map(|d| d.join(name))
            .find(|p| p.is_file())
            .map(|p| (var, p))
    })
    .collect()
}

/// Loaded ahead of the 32-bit PICO-8: BaseOS's stock SDL2 has no haptics,
/// and PICO-8 cannot start SDL while it asks for them. See cores/pico8-sdl.
pub const SDL_SHIM: &str = "pico8_sdl.so";

pub fn sdl_shim(root: &Path) -> PathBuf {
    root.join("System").join(SDL_SHIM)
}

pub fn read_next(run: &Path) -> Option<Launch> {
    let file = run.join(NEXT_FILE);
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    Launch::decode(&text)
}

pub fn write_next(run: &Path, launch: &Launch) -> std::io::Result<()> {
    std::fs::write(run.join(NEXT_FILE), launch.encode())
}

#[cfg(unix)]
pub use runner::{finish_quitting, play, run, still_quitting, Ended, Window};

#[cfg(unix)]
mod runner {
    use std::fs::File;
    use std::io::Read;
    use std::os::unix::io::AsRawFd;
    use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, ExitStatus};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use slot_input::{Action, Btn, Context, Gestures, Millis, RawEvent};
    use slot_power::Platform as _;

    use super::*;
    use crate::card_log::CardWrites;
    use crate::input::evdev::{decode, Hat, EVENT_BYTES, EV_SW, SW_LID};
    use crate::pico8_hud::{output_volume, Levels, Shared};
    use crate::pico8_menu::{grab, power_off, Menu, Overlay, Saved, Step, Still};
    use crate::shot_writer::{Shot, ShotWriter};
    use slot_ui::{Hud, HudKind, Toast};

    /// Where the menu over PICO-8 draws.
    pub enum Window {
        /// A window of the runner's own, opened before PICO-8's when the
        /// shim is there to take the HUD, else the first time the menu opens.
        Own,
        /// slot's own window, lent while PICO-8 plays.
        Lent(Box<Overlay>),
    }

    /// How a game of PICO-8 ended.
    pub struct Ended {
        /// The lent window, to give back to slot.
        pub overlay: Option<Overlay>,
        /// False when PICO-8 failed to start: the cart never played.
        pub played: bool,
    }

    /// The last PICO-8 that was left to quit on its own while slot went on.
    static QUITTING: std::sync::Mutex<Option<std::thread::JoinHandle<()>>> =
        std::sync::Mutex::new(None);

    /// Whether the PICO-8 slot last left to quit is still running.
    pub fn still_quitting() -> bool {
        QUITTING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(|h| !h.is_finished())
    }

    /// Waits for a PICO-8 still quitting from the last game, which is killed
    /// once `QUIT_GRACE` is up: so two never run at once, and so none is left
    /// running when slot stops, starts again or powers off.
    pub fn finish_quitting() {
        let last = QUITTING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(last) = last {
            let _ = last.join();
        }
    }

    /// Lets PICO-8 finish quitting while slot carries on: it was told to,
    /// and is killed if it is still there after `QUIT_GRACE`.
    fn leave_quitting(mut child: Child, since: Instant) {
        let pid = child.id() as libc::pid_t;
        let reaper = std::thread::Builder::new()
            .name("slot-pico8-quit".into())
            .spawn(move || {
                loop {
                    match child.try_wait() {
                        Ok(Some(status)) => {
                            eprintln!(
                                "slot: pico8: quit {:?} after it was told, exited {}",
                                since.elapsed(),
                                status.code().unwrap_or(-1)
                            );
                            return;
                        }
                        Ok(None) if since.elapsed() > QUIT_GRACE => {
                            eprintln!("slot: pico8: did not quit, killing it");
                            signal(pid, libc::SIGKILL);
                            let _ = child.wait();
                            return;
                        }
                        Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                        Err(e) => {
                            eprintln!("slot: pico8: {e}");
                            return;
                        }
                    }
                }
            });
        match reaper {
            Ok(handle) => {
                *QUITTING
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(handle);
            }
            Err(e) => {
                eprintln!("slot: pico8: {e}, killing it");
                signal(pid, libc::SIGKILL);
            }
        }
    }

    /// Signals PICO-8 and what it started, `sh` and the `wget` under it:
    /// PICO-8 leads a process group of its own.
    fn signal(pid: libc::pid_t, sig: libc::c_int) {
        unsafe { libc::kill(-pid, sig) };
    }

    /// Asks PICO-8 to quit, stopped or not.
    fn ask_to_quit(pid: libc::pid_t) {
        signal(pid, libc::SIGTERM);
        signal(pid, libc::SIGCONT);
    }

    /// Time since slot started, to line the runner's steps up with slot's.
    fn at() -> String {
        format!("{:.1} ms", crate::boot_time::ms())
    }

    const DEV: &str = "/dev/input";
    const SYS: &str = "/sys/class/input";
    const QUIT_GRACE: Duration = Duration::from_secs(3);
    /// How long one cart may take to come from the BBS.
    const BBS_TIMEOUT: Duration = Duration::from_secs(15);

    /// `slot --pico8`: runs what slot asked for in `$SLOT_RUN/slot.next`.
    /// slot hands PICO-8 the device itself now; this is for a slot that
    /// cannot, and exits instead.
    pub fn run(root: &Path, run: &Path) -> i32 {
        let Some(launch) = read_next(run) else {
            eprintln!(
                "slot: pico8: nothing to run in {}",
                run.join(NEXT_FILE).display()
            );
            return 2;
        };
        match play(root, run, &launch, Window::Own, None).played {
            true => 0,
            false => 1,
        }
    }

    /// Plays `launch` on the owner's PICO-8 and returns once the screen is
    /// slot's again. In a lent window, a cart PICO-8 is still quitting is
    /// left to finish on its own: slot ejects the cart meanwhile.
    /// Plays `launch` and returns once PICO-8 has gone. `seated` is the
    /// frame slot showed with the cart in the slot and the screen still off:
    /// leaving PICO-8 powers off into it. Without one, the frame on screen
    /// as PICO-8 starts.
    pub fn play(
        root: &Path,
        run: &Path,
        launch: &Launch,
        window: Window,
        seated: Option<Still>,
    ) -> Ended {
        finish_quitting();
        eprintln!("slot: pico8: playing at {}", at());
        let (mut overlay, lent) = match window {
            Window::Own => (None, false),
            Window::Lent(o) => (Some(*o), true),
        };
        let played = play_in(root, run, launch, &mut overlay, lent, seated);
        Ended { overlay, played }
    }

    fn play_in(
        root: &Path,
        run: &Path,
        launch: &Launch,
        overlay: &mut Option<Overlay>,
        lent: bool,
        seated: Option<Still>,
    ) -> bool {
        let (binary, arch) = match unpack(root) {
            Ok(Some(found)) => found,
            Ok(None) => {
                eprintln!(
                    "slot: pico8: no PICO-8 in {}; copy the Raspberry Pi zip there",
                    install_dir(root).display()
                );
                return false;
            }
            Err(e) => {
                eprintln!("slot: pico8: unpack: {e}");
                return false;
            }
        };
        for dir in [home_dir(root), carts_dir(root), screenshots_dir(root)] {
            let _ = std::fs::create_dir_all(dir);
        }
        let keymap = Keymap::of_system();
        let mappings = controller_mappings(keymap, Path::new(DEV), Path::new(SYS));
        if !mappings.is_empty() {
            let text = mappings.join("\n") + "\n";
            let _ = std::fs::write(home_dir(root).join("sdl_controllers.txt"), &text);
        }
        let mut platform = slot_power::DevicePlatform::new(root.to_path_buf());
        let mut state = slot_store::read_slot_state(root);
        let headphones = platform.headphones();
        let shim = sdl_shim(root);
        // With the shim in, PICO-8 plays at full and the shim applies slot's
        // volume, so the volume keys work while it plays.
        let shared = match arch == Arch::Armhf && shim.is_file() {
            true => Shared::create(Path::new(HUD_FILE))
                .map_err(|e| eprintln!("slot: pico8: {HUD_FILE}: {e}"))
                .ok(),
            false => None,
        };
        let volume = match &shared {
            Some(s) => {
                s.set_volume(crate::pico8_hud::output_volume(&state, headphones));
                s.set_gain(crate::pico8_hud::screen_gain(&state));
                s.set_shader(state.pico8.shader);
                256
            }
            None => volume(&state, headphones),
        };
        let line = command_line(root, &binary, arch, launch, volume, runs_directly(&binary));
        eprintln!("slot: pico8: {}", line.join(" "));
        let install = binary.parent().unwrap_or(root).to_path_buf();
        let mut command = Command::new(&line[0]);
        command
            .args(&line[1..])
            .current_dir(&install)
            .env("LD_LIBRARY_PATH", library_path(&install, arch))
            .env("HOME", home_dir(root))
            .env("SDL_GAMECONTROLLERCONFIG", mappings.join("\n"))
            // Its own group, so stopping, carrying on and quitting reach
            // the downloads Splore runs as well as PICO-8.
            .process_group(0);
        for (var, path) in gl_drivers(&library_dirs(&install, arch)) {
            eprintln!("slot: pico8: {var}={}", path.display());
            command.env(var, path);
        }
        let pads = joystick_devices(keymap, Path::new(DEV), Path::new(SYS));
        if !pads.is_empty() {
            eprintln!("slot: pico8: SDL_JOYSTICK_DEVICE={pads}");
            command.env("SDL_JOYSTICK_DEVICE", pads);
        }
        if arch == Arch::Armhf && shim.is_file() {
            command.env("LD_PRELOAD", &shim);
        }
        if let Some(s) = &shared {
            command.env(HUD_ENV, s.path());
        }
        let wget_dir = match put_wget(root, run) {
            Ok(dir) => {
                command.env("PATH", path_with(&dir, std::env::var_os("PATH").as_deref()));
                command.env(WGET_WAIT_ENV, dir.join(WGET_WAIT_FILE));
                Some(dir)
            }
            Err(e) => {
                eprintln!("slot: pico8: no wget for Splore: {e}");
                None
            }
        };
        // The cart seated in the slot, the screen off: leaving PICO-8 powers
        // off into it, and slot ejects the cart from it, so there is no black
        // between them, nor the boot screen slot handed over on.
        let seated = seated.or_else(Still::take);
        // The menu and the HUD draw with slot's own window, open before
        // PICO-8 opens its own, as slot's is when it hands over.
        if overlay.is_none() && shared.is_some() {
            *overlay = Overlay::open()
                .map_err(|e| eprintln!("slot: pico8: no window for the menu: {e}"))
                .ok();
        }
        let wifi = match launch {
            Launch::Splore => Wifi::up(root, run),
            Launch::Cart(_) => Wifi::as_it_is(run),
        };
        // The first download waits for the network slot just started; with
        // none coming, no download waits at all.
        if let Some(dir) = &wget_dir {
            let wait = match wifi {
                Wifi::Off => Duration::ZERO,
                Wifi::AlreadyUp | Wifi::Started => WGET_NETWORK_WAIT,
            };
            if let Err(e) = give_network_wait(&dir.join(WGET_WAIT_FILE), wait) {
                eprintln!("slot: pico8: {}: {e}", dir.display());
            }
        }
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => {
                eprintln!("slot: pico8: {}: {e}", line[0]);
                wifi.down(root);
                return false;
            }
        };
        eprintln!("slot: pico8: started at {}", at());
        // The cart's mouth for the menu, built while PICO-8 starts rather
        // than when the menu is asked for.
        if let Some(o) = overlay.as_mut() {
            o.seat(root, &state);
        }
        // A cart PICO-8 is still quitting is left to finish while slot
        // ejects it. Splore is waited for: what it downloaded goes on the
        // shelf once it is done.
        let leave = lent && matches!(launch, Launch::Cart(_));
        let ended = watch(
            &mut child,
            keymap,
            &mut platform,
            root,
            launch,
            &mut state,
            shared.as_ref(),
            overlay,
            seated,
            leave,
        );
        platform.set_backlight(state.brightness + 1);
        match ended {
            Some(status) => eprintln!(
                "slot: pico8: exited {} at {}",
                status.code().unwrap_or(-1),
                at()
            ),
            None => {
                eprintln!("slot: pico8: back to slot at {}, PICO-8 still quitting", at());
                leave_quitting(child, Instant::now());
            }
        }
        // Carts favourited in Splore go on the shelf while the network is
        // still up for the ones Splore never downloaded. slot scans the
        // shelf again once it has the device back.
        if *launch == Launch::Splore {
            // The owner waits for the shelf meanwhile: the BBS gets
            // `BBS_BUDGET` in all, and none without a network to reach it.
            let total = match wifi {
                Wifi::Off => Duration::ZERO,
                Wifi::AlreadyUp | Wifi::Started => BBS_BUDGET,
            };
            let budget = BbsBudget::new(root, total);
            let agent = crate::update::agent(BBS_TIMEOUT);
            // slot told to stop asks the BBS for nothing more.
            let online = !crate::crash::stopping();
            let fetch = |id: &str| match online {
                true => budget.ask(id, |left| fetch_bbs(&agent, id, left.min(BBS_TIMEOUT))),
                false => Fetched::Offline,
            };
            // A PICO-8 killed may have been writing its favourites: that
            // list puts carts on, but counts for nothing towards taking any
            // off.
            let killed = ended.is_none_or(|s| s.signal() == Some(libc::SIGKILL));
            let added = match killed {
                false => shelve_favourites(root, fetch),
                true => shelve_new_favourites(root, fetch),
            };
            if added > 0 {
                eprintln!("slot: pico8: {added} favourite(s) put on the shelf");
            }
            // Games over several carts need the others on the card to play
            // on from the shelf, where there is no network.
            let loaded = fetch_loaded_carts(
                root,
                |name| match online {
                    true => budget.ask(name, |left| {
                        fetch_bbs_info(&agent, name, left.min(BBS_TIMEOUT))
                    }),
                    false => Fetched::Offline,
                },
                fetch,
            );
            if loaded > 0 {
                eprintln!("slot: pico8: {loaded} cart(s) the shelf's games load fetched");
            }
            budget.save();
        }
        wifi.down(root);
        true
    }

    /// Writes the `wget` script into `$SLOT_RUN`, which unlike the card
    /// runs programs. Returns its folder.
    fn put_wget(root: &Path, run: &Path) -> std::io::Result<PathBuf> {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = run.join(WGET_DIR);
        std::fs::create_dir_all(&dir)?;
        let script = dir.join("wget");
        std::fs::write(&script, wget_script(&self_command(root)))?;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755))?;
        Ok(dir)
    }

    /// How long slot spends on the BBS after Splore, all told, before it
    /// gives the owner the shelf; what is left waits for the next time.
    const BBS_BUDGET: Duration = Duration::from_secs(20);

    const UDHCPC: &str = "/sbin/udhcpc";
    const DHCP_PID: &str = "/run/udhcpc.wlan0.pid";

    /// Splore browses the BBS, so it needs the network slot only brings up
    /// on screens that use it. It joins the networks saved in slot's Wi-Fi
    /// settings and leaves again after, unless slot already had it up.
    enum Wifi {
        /// No network: none saved, or it would not start.
        Off,
        /// slot had it up already, and leaves it so.
        AlreadyUp,
        Started,
    }

    impl Wifi {
        /// The network as slot left it, for a cart played from the shelf.
        fn as_it_is(run: &Path) -> Wifi {
            match run.join("slotwifi.on").exists() {
                true => Wifi::AlreadyUp,
                false => Wifi::Off,
            }
        }

        fn up(root: &Path, run: &Path) -> Wifi {
            let conf = root.join("Config/wifi.conf");
            if run.join("slotwifi.on").exists() {
                return Wifi::AlreadyUp;
            }
            if !conf.is_file() {
                return Wifi::Off;
            }
            let started = Command::new("/bin/sh")
                .arg(root.join("System/slotlink.sh"))
                .args(["wifi", "start"])
                .arg(&conf)
                .status()
                .is_ok_and(|s| s.success());
            if !started {
                eprintln!("slot: pico8: wifi did not start, Splore will be offline");
                return Wifi::Off;
            }
            // udhcpc forks itself away once it has a lease or gives up on
            // the first try; PICO-8 starts meanwhile and Splore retries.
            match Command::new(UDHCPC)
                .args([
                    "-i", "wlan0", "-S", "-t", "5", "-T", "7", "-b", "-p", DHCP_PID,
                ])
                .spawn()
            {
                Ok(mut child) => {
                    std::thread::spawn(move || child.wait());
                }
                Err(e) => eprintln!("slot: pico8: {UDHCPC}: {e}"),
            }
            Wifi::Started
        }

        fn down(&self, root: &Path) {
            if let Wifi::Started = self {
                let _ = Command::new("/bin/sh")
                    .arg(root.join("System/slotlink.sh"))
                    .args(["wifi", "stop"])
                    .status();
            }
        }
    }

    /// Waits for PICO-8, reading the buttons it leaves alone. A MENU tap
    /// stops it under slot's in-game menu; holding MENU, or Exit Game, asks
    /// it to quit, as slot being told to stop does. POWER turns the screen
    /// off and stops it until POWER again. Closing the lid of a clamshell
    /// does the same until it opens. Neither stops a PICO-8 quitting.
    /// The volume keys and the brightness shortcuts work as in slot, with
    /// slot's HUD over the game, when `shared` reaches the shim. The
    /// Screenshot shortcut keeps what is on screen with the cart's other
    /// screenshots.
    ///
    /// Returns how PICO-8 exited, or `None` when `leave` let slot have the
    /// screen back while PICO-8 was still quitting.
    #[allow(clippy::too_many_arguments)]
    fn watch(
        child: &mut Child,
        keymap: Keymap,
        platform: &mut slot_power::DevicePlatform,
        root: &Path,
        launch: &Launch,
        state: &mut slot_store::SlotState,
        shared: Option<&Shared>,
        overlay: &mut Option<Overlay>,
        seated: Option<Still>,
        leave: bool,
    ) -> Option<ExitStatus> {
        let nodes: Vec<PathBuf> = keymap.pick_devices(Path::new(DEV), Path::new(SYS));
        let files: Vec<File> = nodes.iter().filter_map(|n| File::open(n).ok()).collect();
        for f in &files {
            set_nonblocking(f);
        }
        let mut hats: Vec<Hat> = files.iter().map(|_| Hat::new(keymap)).collect();
        let hall = crate::input::device::find_hall(Path::new(PSY));
        let mut lid = Lid::default();
        let mut sleep = Sleep {
            pid: child.id() as libc::pid_t,
            backlight: state.brightness + 1,
            asleep: false,
            held: false,
        };
        let mut gestures = Gestures::new();
        gestures.set_entries(
            crate::input::Table::new(
                &slot_store::read_controls(root),
                &slot_store::read_shortcuts(root),
                &slot_store::read_carousel(root),
            )
            .entries(),
        );
        let mut menu = Menu::default();
        let mut saved: Option<Saved> = None;
        let hidden = crate::pico8_menu::hidden();
        let mut levels = Levels::default();
        let mut hud = Hud::new();
        let mut hud_drawn: Option<f32> = None;
        let mut unsaved: Option<Millis> = None;
        let shots = ShotWriter::spawn(Arc::new(CardWrites::default()));
        let mut last_shot: Option<i64> = None;
        // When to take the screenshot asked for: at once, or once the shim
        // has taken the HUD's strip off the game.
        let mut shot_at: Option<Millis> = None;
        let began = Instant::now();
        let mut quitting: Option<Instant> = None;
        let mut buf = [0u8; EVENT_BYTES * 16];
        loop {
            if let Ok(Some(status)) = child.try_wait() {
                if menu.is_open() {
                    for f in &files {
                        grab(f, false);
                    }
                    if let Some(o) = overlay.as_mut() {
                        o.restore();
                    }
                }
                if unsaved.is_some() {
                    save_state(root, state);
                }
                match (quitting.is_some(), &seated) {
                    // Already powered off into the seated cart: put it back
                    // over anything PICO-8 drew on its way out.
                    (true, Some(s)) => s.show(),
                    // PICO-8 quit by itself: power its last frame off now.
                    (false, Some(s)) => match Still::take() {
                        Some(game) => power_off(&game, s),
                        None => s.show(),
                    },
                    (_, None) => blank_screen(),
                }
                return Some(status);
            }
            if let (Some(_), true) = (quitting, leave) {
                if unsaved.is_some() {
                    save_state(root, state);
                }
                return None;
            }
            if let Some(at) = quitting {
                if at.elapsed() > QUIT_GRACE {
                    eprintln!("slot: pico8: did not quit, killing it");
                    signal(sleep.pid, libc::SIGKILL);
                }
            }
            // slot told to stop: PICO-8 is asked to quit as from the menu,
            // with the same grace, and slot stops once it has.
            if quitting.is_none() && crate::crash::stopping() {
                eprintln!("slot: pico8: slot told to stop, asking PICO-8 to quit");
                for f in &files {
                    grab(f, false);
                }
                match &seated {
                    Some(s) => s.show(),
                    None => blank_screen(),
                }
                ask_to_quit(sleep.pid);
                quitting = Some(Instant::now());
                continue;
            }
            // Sleeping now would stop a PICO-8 that is quitting until the
            // grace is up and it is killed.
            if let (Some(shut), None) = (hall.as_deref().and_then(read_hall), quitting) {
                if let Some(shut) = lid.moved(shut) {
                    sleep.set(shut, platform);
                }
            }
            let mut fds: Vec<libc::pollfd> = files
                .iter()
                .map(|f| libc::pollfd {
                    fd: f.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                })
                .collect();
            let wait = match hud_drawn.is_some_and(|a| a > 0.0) || shot_at.is_some() {
                true => 16,
                false => 50,
            };
            let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, wait) };
            let now = began.elapsed().as_millis() as Millis;
            let mut actions = gestures.tick(now);
            for (i, fd) in fds.iter().enumerate().filter(|_| ready > 0) {
                if fd.revents & libc::POLLIN == 0 {
                    continue;
                }
                let Ok(read) = (&files[i]).read(&mut buf) else {
                    continue;
                };
                for ev in buf[..read].chunks_exact(EVENT_BYTES).filter_map(decode) {
                    if ev.kind == EV_SW && ev.code == SW_LID {
                        if let (Some(shut), None) = (lid.moved(ev.value != 0), quitting) {
                            sleep.set(shut, platform);
                        }
                        continue;
                    }
                    let raws = match hats[i].takes(ev) {
                        true => hats[i].feed(ev),
                        false => keymap.to_raw(ev).into_iter().collect(),
                    };
                    for raw in raws {
                        if raw == RawEvent::Down(Btn::Power) {
                            if quitting.is_none() {
                                let to = !sleep.asleep;
                                sleep.set(to, platform);
                            }
                            continue;
                        }
                        actions.extend(gestures.feed(raw, now));
                    }
                }
            }
            if let Some(at) = unsaved {
                if now.saturating_sub(at) >= SAVE_AFTER_MS {
                    save_state(root, state);
                    unsaved = None;
                }
            }
            if sleep.asleep || quitting.is_some() {
                shot_at = None;
                if let Some(s) = shared {
                    update_hud(&mut hud, &mut hud_drawn, overlay, s, now);
                }
                continue;
            }
            if shot_at.is_some_and(|at| now >= at) {
                shot_at = None;
                let said = take_shot(root, launch, state, shared, &shots, &mut last_shot);
                hud.toast(said, now);
                hud_drawn = None;
            }
            for action in actions {
                if action == Action::Screenshot && !menu.is_open() {
                    if shot_at.is_none() {
                        shot_at = Some(match (shared, hud_drawn.is_some_and(|a| a > 0.0)) {
                            // The strip is over the game: off with it first,
                            // and the shim puts the game back under it on its
                            // next frame.
                            (Some(s), true) => {
                                hud.shown_at = None;
                                hud.hush();
                                hud_drawn = Some(0.0);
                                s.hide();
                                now + STRIP_OFF_MS
                            }
                            _ => now,
                        });
                    }
                    continue;
                }
                if let (Some(s), false) = (shared, menu.is_open()) {
                    let headphones = platform.headphones();
                    if let Some(shown) = levels.act(state, headphones, action, now) {
                        if shown.kind == HudKind::Brightness {
                            sleep.backlight = state.brightness + 1;
                            platform.set_backlight(sleep.backlight);
                        }
                        s.set_volume(output_volume(state, headphones));
                        s.set_gain(crate::pico8_hud::screen_gain(state));
                        hud.set_headphones(headphones);
                        hud.show(shown.kind, shown.value, shown.muted, now);
                        hud_drawn = None;
                        unsaved = Some(now);
                        continue;
                    }
                }
                match menu.act(action) {
                    Step::Nothing => {}
                    Step::Open => {
                        let asked = Instant::now();
                        stop(sleep.pid);
                        sleep.held = true;
                        let stopped = asked.elapsed();
                        saved = Saved::settled();
                        eprintln!(
                            "slot: pico8: menu: stopped in {stopped:?}, screen copied in {:?}",
                            asked.elapsed() - stopped
                        );
                        if overlay.is_none() {
                            match Overlay::open() {
                                Ok(o) => *overlay = Some(o),
                                Err(e) => eprintln!("slot: pico8: menu: {e}"),
                            }
                        }
                        let (Some(o), Some(s)) = (overlay.as_mut(), saved.as_ref()) else {
                            eprintln!("slot: pico8: menu: no screen, carrying on");
                            menu = Menu::default();
                            sleep.held = false;
                            signal(sleep.pid, libc::SIGCONT);
                            continue;
                        };
                        eprintln!("slot: pico8: menu");
                        for f in &files {
                            grab(f, true);
                        }
                        gestures.set_context(Context::Menu);
                        o.set_grade(state.blue_light, state.dim);
                        o.set_backdrop(s);
                        o.seat(root, state);
                        o.set_status(platform.battery(), state.battery_display, &clock_text(state));
                        // PICO-8's own screen, for showing a change of look
                        // under the menu at once rather than on resuming.
                        o.set_screen(shared.and_then(Shared::screen), state.pico8.shader);
                        o.set_shader(state.pico8.shader);
                        let ready = asked.elapsed();
                        if let Some(row) = menu.row() {
                            o.show(row, &hidden);
                        }
                        eprintln!(
                            "slot: pico8: menu: first frame at {ready:?}, open at {:?}",
                            asked.elapsed()
                        );
                    }
                    Step::Moved => {
                        if let (Some(o), Some(row)) = (overlay.as_mut(), menu.row()) {
                            o.draw(row, &hidden);
                        }
                    }
                    Step::Shader(right) => {
                        state.pico8.shader =
                            crate::pico8_menu::next_shader(state.pico8.shader, right);
                        eprintln!("slot: pico8: menu: shader {}", state.pico8.shader.name());
                        // The shim draws the new look as soon as PICO-8 carries on.
                        if let Some(s) = shared {
                            s.set_shader(state.pico8.shader);
                        }
                        unsaved = Some(now);
                        if let (Some(o), Some(row)) = (overlay.as_mut(), menu.row()) {
                            o.set_shader(state.pico8.shader);
                            o.draw(row, &hidden);
                        }
                    }
                    Step::Resume => {
                        eprintln!("slot: pico8: menu: resume");
                        if let Some(o) = overlay.as_mut() {
                            o.hide();
                            o.settle();
                        }
                        if let Some(s) = saved.take() {
                            s.put_back();
                        }
                        if let Some(o) = overlay.as_mut() {
                            o.restore();
                        }
                        for f in &files {
                            grab(f, false);
                        }
                        gestures.set_context(Context::Game);
                        sleep.held = false;
                        signal(sleep.pid, libc::SIGCONT);
                    }
                    Step::Quit => {
                        eprintln!("slot: pico8: back to slot, asked at {}", at());
                        // The frame to power off: the one under the menu, or,
                        // leaving straight from the game, the one on screen,
                        // with PICO-8 stopped so it stays put meanwhile.
                        let game = match saved.as_ref() {
                            Some(s) => s.still(),
                            None => {
                                stop(sleep.pid);
                                Still::take()
                            }
                        };
                        for f in &files {
                            grab(f, false);
                        }
                        // No putting PICO-8's buffer back on screen: it holds
                        // an older menu frame by now, and the power off shows
                        // its own frames and leaves the seated cart in every
                        // buffer.
                        match (&game, &seated) {
                            (Some(g), Some(s)) => power_off(g, s),
                            (None, Some(s)) => s.show(),
                            (_, None) => blank_screen(),
                        }
                        ask_to_quit(sleep.pid);
                        quitting = Some(Instant::now());
                        break;
                    }
                }
            }
            if let Some(s) = shared {
                update_hud(&mut hud, &mut hud_drawn, overlay, s, now);
            }
        }
    }

    /// The time for the menu's corner, in the zone and format slot shows it.
    fn clock_text(state: &slot_store::SlotState) -> String {
        let utc = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        slot_ui::time_text(state.zone.local(utc), state.clock_24h)
    }

    const HUD_FILE: &str = "/dev/shm/slot-pico8-hud";
    /// Where the shim finds `HUD_FILE`.
    const HUD_ENV: &str = "SLOT_PICO8_HUD";
    const SAVE_AFTER_MS: Millis = 1000;
    /// How long a screenshot waits for the shim to take the HUD's strip off
    /// the game: PICO-8 draws a frame every 16 or 33 ms, and the shim puts
    /// back what it had under the strip on the first.
    const STRIP_OFF_MS: Millis = 80;

    /// Keeps the frame on screen, without slot's tint, with the cart's
    /// screenshots, and says how that went.
    fn take_shot(
        root: &Path,
        launch: &Launch,
        state: &slot_store::SlotState,
        shared: Option<&Shared>,
        shots: &ShotWriter,
        last: &mut Option<i64>,
    ) -> Toast {
        // Only the shim tints the game; without it PICO-8's frames are its own.
        let gain = match shared {
            Some(_) => crate::pico8_hud::screen_gain(state),
            None => [1.0; 3],
        };
        let Some((rgba, w, h)) = crate::pico8_menu::screenshot(gain) else {
            eprintln!("slot: pico8: screenshot: could not read the screen");
            return Toast::ShotFailed;
        };
        let wall = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let mut ms = state.zone.local(wall.as_secs() as i64) * 1000
            + i64::from(wall.subsec_millis());
        if let Some(prev) = last.filter(|&prev| ms <= prev) {
            ms = prev + 1;
        }
        let Some(path) = shot_path(root, launch, ms) else {
            eprintln!("slot: pico8: screenshot: no name for {launch:?}");
            return Toast::ShotFailed;
        };
        eprintln!("slot: pico8: screenshot: {}", path.display());
        shots.write(Shot { path, w, h, rgba });
        *last = Some(ms);
        Toast::ShotCaptured
    }

    /// Keeps the shim's strip in step with `hud`: drawn again whenever its
    /// opacity changes, hidden once it has faded.
    fn update_hud(
        hud: &mut Hud,
        drawn: &mut Option<f32>,
        overlay: &mut Option<Overlay>,
        shared: &Shared,
        now: Millis,
    ) {
        let alpha = hud
            .shown_at
            .map_or(0.0, |at| crate::pico8_hud::hud_alpha(at, now))
            .max(hud.toast_alpha(now));
        if *drawn == Some(alpha) {
            return;
        }
        *drawn = Some(alpha);
        if alpha <= 0.0 {
            shared.hide();
            return;
        }
        if overlay.is_none() {
            match Overlay::open() {
                Ok(o) => *overlay = Some(o),
                Err(e) => {
                    eprintln!("slot: pico8: hud: {e}");
                    return;
                }
            }
        }
        let Some(o) = overlay.as_mut() else {
            return;
        };
        hud.set_icons(o.hud_icons());
        if let Some(said) = hud.said(now) {
            hud.set_toasts(o.hud_toasts(said));
        }
        if let Some((rgba, w, h)) = o.hud_strip(hud, now) {
            shared.show(&rgba, w, h);
        }
    }

    fn save_state(root: &Path, state: &slot_store::SlotState) {
        if let Err(e) = slot_store::write_slot_state(root, state) {
            eprintln!("slot: pico8: could not save volume and brightness: {e}");
        }
    }

    /// Paints all of fb0 black, every buffer. Leaving PICO-8 goes to black
    /// at once, instead of holding its last frame or the menu for the
    /// seconds it takes PICO-8 to quit and slot to start, and slot fades in
    /// from black. Called again once PICO-8 is gone, in case it drew while
    /// quitting.
    fn blank_screen() {
        crate::pico8_menu::blank();
    }

    /// Stops PICO-8 and waits, briefly, until it has: its last frame must be
    /// on the screen before the framebuffer is copied.
    fn stop(pid: libc::pid_t) {
        signal(pid, libc::SIGSTOP);
        let stat = format!("/proc/{pid}/stat");
        for _ in 0..40 {
            let stopped = std::fs::read_to_string(&stat)
                .ok()
                .and_then(|s| {
                    s.rsplit(')')
                        .next()
                        .map(|r| r.trim_start().starts_with('T'))
                })
                .unwrap_or(true);
            if stopped {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    const PSY: &str = "/sys/class/power_supply";

    /// The SP-style hall sensor: 0 is shut, 1 is open.
    fn read_hall(path: &Path) -> Option<bool> {
        match std::fs::read_to_string(path).ok()?.trim() {
            "0" => Some(true),
            "1" => Some(false),
            _ => None,
        }
    }

    #[derive(Default)]
    struct Lid {
        shut: Option<bool>,
    }

    impl Lid {
        /// The new state when the lid has moved since it was last seen.
        fn moved(&mut self, shut: bool) -> Option<bool> {
            let was = self.shut.replace(shut);
            (was.is_some_and(|w| w != shut) || (was.is_none() && shut)).then_some(shut)
        }
    }

    struct Sleep {
        pid: libc::pid_t,
        /// The backlight step to wake to, slot's brightness plus one.
        backlight: u8,
        asleep: bool,
        /// The menu has PICO-8 stopped: waking leaves it stopped.
        held: bool,
    }

    impl Sleep {
        fn set(&mut self, asleep: bool, platform: &mut slot_power::DevicePlatform) {
            if asleep == self.asleep {
                return;
            }
            self.asleep = asleep;
            eprintln!("slot: pico8: {}", if asleep { "sleep" } else { "wake" });
            match asleep {
                true => {
                    signal(self.pid, libc::SIGSTOP);
                    platform.set_backlight(0);
                }
                false => {
                    platform.set_backlight(self.backlight);
                    if !self.held {
                        signal(self.pid, libc::SIGCONT);
                    }
                }
            }
        }
    }

    fn set_nonblocking(file: &File) {
        let fd = file.as_raw_fd();
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
}
